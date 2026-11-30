//! Command line importer and component-library builder for PiBench.
//!
//! `build` turns the bundled Fritzing part overlays into the component library
//! shipped with the application.  `fzp`, `fzpz` and `svg` import a single part
//! and are used by the in-app "Import component" action.

use anyhow::{bail, Context};
use pibench_import::{import_fzp_package, import_svg, write_part, ImportOptions, PartPackage};
use pibench_proto::{LibraryEntry, LibraryIndex, SourceInfo};
use serde::Deserialize;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(e) = run() {
        eprintln!("pibench-import: {e:#}");
        std::process::exit(1);
    }
}

fn usage() {
    eprintln!(
        "pibench-import - Fritzing component importer for PiBench\n\
         \n\
         Usage:\n\
           pibench-import build <fritzing-parts-root> <overlays-dir> <out-dir>\n\
           pibench-import fzp <part.fzp> <fritzing-parts-root> <out-dir> [options.json]\n\
           pibench-import fzpz <part.fzpz> <out-dir> [options.json]\n\
           pibench-import svg <part.svg> <out-dir> [options.json]\n\
         \n\
         options.json accepts the ImportOptions fields (slug, name, category,\n\
         terminals, hide, sim, ...)."
    );
}

fn read_opts(path: Option<&String>) -> anyhow::Result<ImportOptions> {
    match path {
        Some(p) => Ok(serde_json::from_str(&std::fs::read_to_string(p)?)?),
        None => Ok(ImportOptions::default()),
    }
}

#[derive(Debug, Deserialize)]
struct Overlay {
    part: String,
    #[serde(default = "default_source_dir")]
    source_dir: String,
    #[serde(default)]
    source: SourceInfo,
    #[serde(flatten)]
    opts: ImportOptions,
}

fn default_source_dir() -> String {
    "core".to_string()
}

fn build_library(parts_root: &Path, overlays: &Path, out: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(out)?;
    let mut entries = Vec::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(overlays)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
        .collect();
    files.sort();
    for overlay_path in files {
        let text = std::fs::read_to_string(&overlay_path)?;
        let ov: Overlay = serde_json::from_str(&text)
            .with_context(|| format!("parsing overlay {}", overlay_path.display()))?;
        let fzp_path = parts_root.join(&ov.source_dir).join(&ov.part);
        let pkg = PartPackage::from_fzp_file(&fzp_path, parts_root)
            .with_context(|| format!("loading {}", fzp_path.display()))?;
        let part = import_fzp_package(&pkg, &ov.opts, ov.source.clone())
            .with_context(|| format!("importing {}", ov.part))?;
        let man = &part.manifest;
        if man.terminals.is_empty() {
            bail!("{}: no terminals resolved", ov.part);
        }
        let dir = write_part(out, &part)?;
        println!(
            "  {:<28} {:>3} terminals  {}",
            man.id,
            man.terminals.len(),
            if man.is_simulatable() {
                format!(
                    "sim:{}",
                    man.sim
                        .as_ref()
                        .map(|s| s.model.clone())
                        .unwrap_or_default()
                )
            } else {
                "visual only".to_string()
            }
        );
        let _ = dir;
        entries.push(LibraryEntry {
            id: man.id.clone(),
            name: man.name.clone(),
            category: man.category.clone(),
            keywords: man.keywords.clone(),
            image: man.image.clone(),
            simulatable: man.is_simulatable(),
            path: format!("{}/component.json", man.id),
        });
    }
    entries.sort_by(|a, b| a.category.cmp(&b.category).then(a.name.cmp(&b.name)));
    let index = LibraryIndex {
        format: "pibench-component-library".to_string(),
        version: 1,
        generated_by: format!("pibench-import {}", env!("CARGO_PKG_VERSION")),
        components: entries,
    };
    std::fs::write(out.join("library.json"), serde_json::to_vec_pretty(&index)?)?;
    println!("library written to {}", out.display());
    Ok(())
}

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        usage();
        bail!("missing command");
    }
    match args[1].as_str() {
        "build" => {
            if args.len() != 5 {
                usage();
                bail!("build needs <parts-root> <overlays-dir> <out-dir>");
            }
            build_library(
                Path::new(&args[2]),
                Path::new(&args[3]),
                Path::new(&args[4]),
            )
        }
        "fzp" => {
            if args.len() < 5 {
                usage();
                bail!("fzp needs <part.fzp> <parts-root> <out-dir> [options]");
            }
            let out = Path::new(&args[4]);
            std::fs::create_dir_all(out)?;
            let opts = read_opts(args.get(5))?;
            let pkg = PartPackage::from_fzp_file(Path::new(&args[2]), Path::new(&args[3]))?;
            let part = import_fzp_package(&pkg, &opts, SourceInfo::default())?;
            println!("{}", write_part(out, &part)?.display());
            Ok(())
        }
        "fzpz" => {
            if args.len() < 4 {
                usage();
                bail!("fzpz needs <part.fzpz> <out-dir> [options]");
            }
            let out = Path::new(&args[3]);
            std::fs::create_dir_all(out)?;
            let opts = read_opts(args.get(4))?;
            let pkg = PartPackage::from_fzpz(Path::new(&args[2]))?;
            let part = import_fzp_package(&pkg, &opts, SourceInfo::default())?;
            println!("{}", write_part(out, &part)?.display());
            Ok(())
        }
        "svg" => {
            if args.len() < 4 {
                usage();
                bail!("svg needs <part.svg> <out-dir> [options]");
            }
            let out = Path::new(&args[3]);
            std::fs::create_dir_all(out)?;
            let opts = read_opts(args.get(4))?;
            let data = std::fs::read(&args[2])?;
            let part = import_svg(&data, &opts, SourceInfo::default())?;
            println!("{}", write_part(out, &part)?.display());
            Ok(())
        }
        other => {
            usage();
            bail!("unknown command {other}");
        }
    }
}
