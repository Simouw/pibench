//! Importer for Fritzing component definitions (`.fzp`, `.fzpz`) and bare SVG
//! parts.
//!
//! Fritzing part packages separate a machine-readable component description
//! (`.fzp` XML: connectors, buses, views) from the artwork (SVG).  Connector
//! anchors live inside the SVG as elements whose `id` matches the connector's
//! `svgId`.  This importer resolves those anchors, including nested SVG
//! transforms, via `usvg`, and emits an PiBench component manifest plus the
//! original artwork.
//!
//! Nothing is redrawn: the artwork shipped with the part is used verbatim.

use anyhow::{anyhow, bail, Context, Result};
use pibench_proto::{ComponentManifest, SimSpec, SourceInfo, TerminalKind, TerminalManifest};
use roxmltree::Document;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use usvg::Tree;

/// Raw material for one part, independent of whether it came from a directory
/// or a zip package.
pub struct PartPackage {
    /// file name -> bytes
    pub files: HashMap<String, Vec<u8>>,
    /// the .fzp XML
    pub fzp_name: String,
    pub fzp: Vec<u8>,
}

impl PartPackage {
    pub fn from_fzp_file(path: &Path, parts_root: &Path) -> Result<Self> {
        let fzp = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let mut files = HashMap::new();
        // Fritzing's canonical layout: <root>/svg/<dir>/<image>
        let dir = path.parent().unwrap_or(Path::new("."));
        let rel = dir
            .strip_prefix(parts_root)
            .unwrap_or(dir)
            .to_string_lossy()
            .to_string();
        let svg_root = parts_root.join("svg").join(&rel);
        collect_dir(&svg_root, &mut files)?;
        Ok(Self {
            files,
            fzp_name: path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            fzp,
        })
    }

    pub fn from_fzpz(path: &Path) -> Result<Self> {
        let file =
            std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut zip = zip::ZipArchive::new(file).context("reading .fzpz zip")?;
        let mut files = HashMap::new();
        let mut fzp_name = None;
        let mut fzp = None;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let mut data = Vec::new();
            entry.read_to_end(&mut data)?;
            if name.to_ascii_lowercase().ends_with(".fzp") {
                fzp_name = Some(name.clone());
                fzp = Some(data.clone());
            }
            files.insert(name, data);
        }
        Ok(Self {
            files,
            fzp_name: fzp_name.ok_or_else(|| anyhow!("no .fzp inside package"))?,
            fzp: fzp.unwrap(),
        })
    }

    /// Resolve an FZP `image="breadboard/foo.svg"` reference.  Canonical
    /// Fritzing trees put it at `svg/core/breadboard/foo.svg`; `.fzpz`
    /// packages call it `svg.breadboard.foo.svg`.
    fn resolve_asset(&self, image: &str) -> Option<Vec<u8>> {
        let base = image.rsplit('/').next().unwrap_or(image);
        let direct = self.files.get(image).cloned();
        if direct.is_some() {
            return direct;
        }
        let view = image.split('/').next().unwrap_or("");
        for candidate in [
            format!("svg.{view}.{base}"),
            format!("{base}"),
            format!("svg/{image}"),
        ] {
            if let Some(v) = self.files.get(&candidate) {
                return Some(v.clone());
            }
        }
        // last resort: any file whose name ends with the basename
        self.files
            .iter()
            .find(|(k, _)| k.ends_with(base))
            .map(|(_, v)| v.clone())
    }
}

fn collect_dir(root: &Path, out: &mut HashMap<String, Vec<u8>>) -> Result<()> {
    if !root.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_dir(&path, out)?;
        } else {
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            out.insert(name, std::fs::read(&path)?);
        }
    }
    Ok(())
}

/// Options supplied by a bundled overlay or by the user at import time.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ImportOptions {
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub description: String,
    /// "physical": connectorN -> physN+1 (Raspberry Pi header)
    /// "identity": keep Fritzing connector ids
    #[serde(default)]
    pub auto_terminals: Option<String>,
    /// explicit mapping from Fritzing connector id
    #[serde(default)]
    pub terminals: BTreeMap<String, TerminalSpec>,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default = "default_true")]
    pub import_buses: bool,
    #[serde(default)]
    pub sim: Option<SimSpec>,
    #[serde(default)]
    pub body: Option<[f64; 2]>,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// Default kind for terminals without an explicit spec ("pin", "hole").
    #[serde(default)]
    pub default_terminal_kind: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            slug: String::new(),
            name: String::new(),
            category: String::new(),
            keywords: Vec::new(),
            description: String::new(),
            auto_terminals: None,
            terminals: BTreeMap::new(),
            hide: Vec::new(),
            import_buses: true,
            sim: None,
            body: None,
            properties: BTreeMap::new(),
            default_terminal_kind: None,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct TerminalSpec {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: Option<String>,
}

impl TerminalSpec {
    fn kind(&self) -> TerminalKind {
        match self.kind.as_deref() {
            Some("hole") => TerminalKind::Hole,
            Some("hidden") => TerminalKind::Hidden,
            _ => TerminalKind::Pin,
        }
    }
}

pub struct ImportedPart {
    pub manifest: ComponentManifest,
    pub svg: Vec<u8>,
}

struct FzpInfo {
    title: String,
    description: String,
    properties: BTreeMap<String, String>,
    tags: Vec<String>,
    author: String,
    url: String,
    breadboard_svg: Option<String>,
    connectors: Vec<FzpConnector>,
    buses: Vec<Vec<String>>,
}

struct FzpConnector {
    id: String,
    name: String,
    description: String,
    svg_id: Option<String>,
}

fn parse_fzp(xml: &str) -> Result<FzpInfo> {
    let doc = Document::parse(xml).context("parsing .fzp XML")?;
    let root = doc.root_element();
    let text_of = |name: &str| -> String {
        root.children()
            .find(|n| n.is_element() && n.tag_name().name() == name)
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let title = text_of("title");
    let description = text_of("description");
    let mut properties = BTreeMap::new();
    if let Some(props) = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "properties")
    {
        for p in props.children().filter(|n| n.is_element()) {
            if p.tag_name().name() == "property" {
                let name = p.attribute("name").unwrap_or("").to_string();
                let value = p.text().unwrap_or("").trim().to_string();
                if !name.is_empty() {
                    properties.insert(name, value);
                }
            }
        }
    }
    let mut tags = Vec::new();
    if let Some(t) = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "tags")
    {
        for tag in t.children().filter(|n| n.is_element()) {
            if let Some(v) = tag.text() {
                tags.push(v.trim().to_string());
            }
        }
    }
    let author = text_of("author");
    let url = text_of("url");

    let breadboard_svg = root
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "breadboardView")
        .and_then(|v| {
            v.descendants()
                .find(|n| n.is_element() && n.tag_name().name() == "layers")
        })
        .and_then(|l| l.attribute("image"))
        .map(|s| s.to_string());

    let mut connectors = Vec::new();
    if let Some(cs) = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "connectors")
    {
        for c in cs.children().filter(|n| n.is_element()) {
            if c.tag_name().name() != "connector" {
                continue;
            }
            let id = c.attribute("id").unwrap_or("").to_string();
            let name = c.attribute("name").unwrap_or("").to_string();
            let mut desc = String::new();
            for child in c.children().filter(|n| n.is_element()) {
                if child.tag_name().name() == "description" {
                    desc = child.text().unwrap_or("").trim().to_string();
                }
            }
            let svg_id = c
                .descendants()
                .find(|n| n.is_element() && n.tag_name().name() == "p")
                .and_then(|n| n.attribute("svgId"))
                .map(|s| s.to_string());
            connectors.push(FzpConnector {
                id,
                name,
                description: desc,
                svg_id,
            });
        }
    }

    let mut buses = Vec::new();
    if let Some(bs) = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "buses")
    {
        for b in bs.children().filter(|n| n.is_element()) {
            if b.tag_name().name() != "bus" {
                continue;
            }
            let ids = b
                .children()
                .filter(|n| n.is_element() && n.tag_name().name() == "nodeMember")
                .filter_map(|n| n.attribute("connectorId"))
                .map(|s| s.to_string())
                .collect::<Vec<_>>();
            if ids.len() > 1 {
                buses.push(ids);
            }
        }
    }

    Ok(FzpInfo {
        title,
        description,
        properties,
        tags,
        author,
        url,
        breadboard_svg,
        connectors,
        buses,
    })
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn import_fzp_package(
    pkg: &PartPackage,
    opts: &ImportOptions,
    source: SourceInfo,
) -> Result<ImportedPart> {
    let xml = std::str::from_utf8(&pkg.fzp).context(".fzp is not UTF-8")?;
    let info = parse_fzp(xml)?;
    if info.connectors.is_empty() {
        bail!("part has no connectors");
    }
    let image_ref = info
        .breadboard_svg
        .clone()
        .ok_or_else(|| anyhow!("part has no breadboard view"))?;
    let svg = pkg
        .resolve_asset(&image_ref)
        .ok_or_else(|| anyhow!("breadboard artwork {image_ref} not found in package"))?;
    let svg_text = std::str::from_utf8(&svg).context("SVG is not UTF-8")?;

    let opt = usvg::Options::default();
    let tree = Tree::from_str(svg_text, &opt).context("parsing breadboard SVG")?;
    let size = tree.size();

    // Resolve every connector anchor.
    let mut positions: HashMap<String, (f64, f64)> = HashMap::new();
    for c in &info.connectors {
        if opts.hide.iter().any(|h| h == &c.id) {
            continue;
        }
        if let Some(svg_id) = &c.svg_id {
            if let Some(bb) = tree.node_by_id(svg_id).and_then(|n| n.abs_bounding_box()) {
                positions.insert(
                    c.id.clone(),
                    (
                        ((bb.left() + bb.right()) / 2.0) as f64,
                        ((bb.top() + bb.bottom()) / 2.0) as f64,
                    ),
                );
            }
        }
    }
    if positions.is_empty() {
        bail!("no connector anchors resolved from the breadboard artwork");
    }

    let slug = if opts.slug.is_empty() {
        slugify(&info.title)
    } else {
        opts.slug.clone()
    };
    let category = if opts.category.is_empty() {
        info.tags
            .first()
            .cloned()
            .unwrap_or_else(|| "Imported".to_string())
    } else {
        opts.category.clone()
    };

    let mut terminals = Vec::new();
    // Map fritzing connector id -> pibench terminal id
    let mut id_map: HashMap<String, String> = HashMap::new();
    for (idx, c) in info.connectors.iter().enumerate() {
        if opts.hide.iter().any(|h| h == &c.id) {
            continue;
        }
        let Some((x, y)) = positions.get(&c.id).copied() else {
            continue;
        };
        let spec = opts.terminals.get(&c.id);
        let (id, label, kind) = if let Some(spec) = spec {
            (
                spec.id.clone(),
                if spec.label.is_empty() {
                    c.name.clone()
                } else {
                    spec.label.clone()
                },
                spec.kind(),
            )
        } else if opts.auto_terminals.as_deref() == Some("physical") {
            (
                format!("phys{}", idx + 1),
                c.name.clone(),
                TerminalKind::Pin,
            )
        } else if opts.auto_terminals.as_deref() == Some("identity") {
            (c.id.clone(), c.name.clone(), TerminalKind::Pin)
        } else {
            (c.id.clone(), c.name.clone(), TerminalKind::Pin)
        };
        let kind = if spec.is_none() {
            match opts.default_terminal_kind.as_deref() {
                Some("hole") => TerminalKind::Hole,
                Some("hidden") => TerminalKind::Hidden,
                _ => kind,
            }
        } else {
            kind
        };
        id_map.insert(c.id.clone(), id.clone());
        terminals.push(TerminalManifest {
            id,
            label,
            name: if c.description.is_empty() {
                c.name.clone()
            } else {
                c.description.clone()
            },
            x,
            y,
            kind,
        });
    }

    let buses = if opts.import_buses {
        info.buses
            .iter()
            .filter_map(|bus| {
                let mapped: Vec<String> =
                    bus.iter().filter_map(|c| id_map.get(c).cloned()).collect();
                if mapped.len() > 1 {
                    Some(mapped)
                } else {
                    None
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    let name = if opts.name.is_empty() {
        if info.title.is_empty() {
            slug.clone()
        } else {
            info.title.clone()
        }
    } else {
        opts.name.clone()
    };

    let mut properties = info.properties.clone();
    for (k, v) in &opts.properties {
        properties.insert(k.clone(), v.clone());
    }

    let manifest = ComponentManifest {
        id: slug.clone(),
        name,
        category,
        keywords: if opts.keywords.is_empty() {
            info.tags.clone()
        } else {
            opts.keywords.clone()
        },
        description: if opts.description.is_empty() {
            strip_html(&info.description)
        } else {
            opts.description.clone()
        },
        image: format!("{slug}/part.svg"),
        width: size.width() as f64,
        height: size.height() as f64,
        body: opts.body.or(Some([
            size.width() as f64 / 2.0,
            size.height() as f64 / 2.0,
        ])),
        terminals,
        buses,
        sim: opts.sim.clone(),
        properties,
        pin_types: Default::default(),
        limits: None,
        capability: if opts.sim.is_some() {
            pibench_proto::Capability::Validated
        } else {
            pibench_proto::Capability::VisualOnly
        },
        parameters: Vec::new(),
        schematic: None,
        source: Some(SourceInfo {
            provider: if source.provider.is_empty() {
                "Fritzing".to_string()
            } else {
                source.provider.clone()
            },
            part_file: if source.part_file.is_empty() {
                pkg.fzp_name.clone()
            } else {
                source.part_file.clone()
            },
            author: if source.author.is_empty() {
                info.author.clone()
            } else {
                source.author.clone()
            },
            license: source.license.clone(),
            url: if source.url.is_empty() {
                info.url.clone()
            } else {
                source.url.clone()
            },
        }),
    };

    Ok(ImportedPart { manifest, svg })
}

fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Import a bare SVG as a visual-only component.  Elements whose id looks like
/// `connectorNpin` become terminals.
pub fn import_svg(svg: &[u8], opts: &ImportOptions, source: SourceInfo) -> Result<ImportedPart> {
    let text = std::str::from_utf8(svg).context("SVG is not UTF-8")?;
    let opt = usvg::Options::default();
    let tree = Tree::from_str(text, &opt).context("parsing SVG")?;
    let size = tree.size();

    let mut terminals = Vec::new();
    collect_svg_terminals_usvg(tree.root(), &mut terminals);

    let slug = if opts.slug.is_empty() {
        "imported-svg".to_string()
    } else {
        opts.slug.clone()
    };
    let manifest = ComponentManifest {
        id: slug.clone(),
        name: if opts.name.is_empty() {
            slug.clone()
        } else {
            opts.name.clone()
        },
        category: if opts.category.is_empty() {
            "Imported".to_string()
        } else {
            opts.category.clone()
        },
        keywords: opts.keywords.clone(),
        description: opts.description.clone(),
        image: format!("{slug}/part.svg"),
        width: size.width() as f64,
        height: size.height() as f64,
        body: opts.body.or(Some([
            size.width() as f64 / 2.0,
            size.height() as f64 / 2.0,
        ])),
        terminals,
        buses: Vec::new(),
        sim: None,
        properties: opts.properties.clone(),
        pin_types: Default::default(),
        limits: None,
        capability: pibench_proto::Capability::VisualOnly,
        parameters: Vec::new(),
        schematic: None,
        source: Some(source),
    };
    Ok(ImportedPart {
        manifest,
        svg: svg.to_vec(),
    })
}

/// Write an imported part into a component library directory.
pub fn write_part(out_root: &Path, part: &ImportedPart) -> Result<PathBuf> {
    let dir = out_root.join(&part.manifest.id);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("part.svg"), &part.svg)?;
    std::fs::write(
        dir.join("component.json"),
        serde_json::to_vec_pretty(&part.manifest)?,
    )?;
    Ok(dir)
}

fn collect_svg_terminals_usvg(group: &usvg::Group, out: &mut Vec<TerminalManifest>) {
    for node in group.children() {
        if let usvg::Node::Group(g) = node {
            collect_svg_terminals_usvg(g, out);
            continue;
        }
        let id = node.id();
        if id.is_empty() {
            continue;
        }
        let lower = id.to_ascii_lowercase();
        let is_connector =
            lower.starts_with("connector") || lower.starts_with("pin") || lower.starts_with("pad");
        if !is_connector {
            continue;
        }
        let Some(bb) = node.abs_bounding_box() else {
            continue;
        };
        out.push(TerminalManifest {
            id: id.to_string(),
            label: id.to_string(),
            name: id.to_string(),
            x: ((bb.left() + bb.right()) / 2.0) as f64,
            y: ((bb.top() + bb.bottom()) / 2.0) as f64,
            kind: TerminalKind::Pin,
        });
    }
}
