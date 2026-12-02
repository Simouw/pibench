//! Component library loading.

use anyhow::{Context, Result};
use pibench_proto::{ComponentManifest, LibraryIndex};
use rustc_hash::FxHashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Library {
    pub manifests: FxHashMap<String, Arc<ComponentManifest>>,
    pub index: LibraryIndex,
    pub dir: PathBuf,
}

impl Library {
    pub fn load(dir: &Path) -> Result<Self> {
        let index_path = dir.join("library.json");
        let index: LibraryIndex = serde_json::from_slice(
            &std::fs::read(&index_path)
                .with_context(|| format!("reading {}", index_path.display()))?,
        )
        .with_context(|| format!("parsing {}", index_path.display()))?;
        let mut manifests = FxHashMap::default();
        for entry in &index.components {
            let path = dir.join(&entry.path);
            let man: ComponentManifest = serde_json::from_slice(
                &std::fs::read(&path)
                    .with_context(|| format!("reading component {}", path.display()))?,
            )
            .with_context(|| format!("parsing component {}", path.display()))?;
            let problems = crate::catalog::validate(&man);
            if !problems.is_empty() {
                anyhow::bail!(
                    "invalid component manifest {}: {}",
                    path.display(),
                    problems.join("; ")
                );
            }
            manifests.insert(man.id.clone(), Arc::new(man));
        }
        Ok(Self {
            manifests,
            index,
            dir: dir.to_path_buf(),
        })
    }

    pub fn get(&self, id: &str) -> Option<Arc<ComponentManifest>> {
        self.manifests.get(id).cloned()
    }

    /// Locate the bundled library.
    pub fn default_dir() -> PathBuf {
        if let Ok(p) = std::env::var("PIBENCH_LIBRARY") {
            return PathBuf::from(p);
        }
        if let Ok(exe) = std::env::current_exe() {
            let mut p = exe.clone();
            p.pop();
            for rel in [
                "../share/pibench/components",
                "../lib/pibench/components",
                "../lib/PiBench/assets/components",
                "assets/components",
                "../Resources/assets/components",
                "../Resources/components",
            ] {
                let cand = p.join(rel);
                if cand.join("library.json").exists() {
                    return cand;
                }
            }
        }
        let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/components");
        if dev.join("library.json").exists() {
            return dev;
        }
        PathBuf::from("/usr/share/pibench/components")
    }

    pub fn builtin() -> Result<Self> {
        Self::load(&Self::default_dir())
    }
}
