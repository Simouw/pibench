//! The bundled examples must stay valid, complete and compilable.

use pibench_core::circuit::Circuit;
use pibench_core::engine::EngineHandle;
use pibench_core::library::Library;
use pibench_core::model::Project;
use pibench_core::netlist::Netlist;
use pibench_core::runtime::Runtime;
use std::sync::Arc;

#[test]
fn every_example_is_valid_and_compiles() {
    let dir = pibench_server::examples_dir().expect("examples directory");
    let base_lib = Arc::new(Library::builtin().expect("component library"));
    let mut checked = 0;

    let (bus, _keep) = tokio::sync::broadcast::channel(64);
    let mut runtime: Option<Runtime> = None;

    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("read examples")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("project.json").exists())
        .collect();
    entries.sort();
    assert!(entries.len() >= 5, "expected at least five examples");
    let expected = entries.len();

    for path in entries {
        let p: Project = serde_json::from_slice(&std::fs::read(path.join("project.json")).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(p.format, "pibench-project");
        assert!(
            !p.source.files.is_empty(),
            "{} has no source",
            path.display()
        );
        if p.source.build.mode != "commands" {
            assert!(
                p.source.files.contains_key("main.c"),
                "{} has no main.c",
                path.display()
            );
        }
        let mut manifests = base_lib.manifests.clone();
        pibench_core::block::install_manifests(&p, &mut manifests);
        let nl = Netlist::build(&p, &manifests);
        let c = Circuit::build(&p, &manifests, nl);
        let errors: Vec<_> = c
            .diagnostics
            .iter()
            .filter(|d| d.severity == pibench_core::Severity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "{}: electrical errors: {errors:?}",
            path.display()
        );
        // every wire must point at a real terminal
        for w in &p.wires {
            for ep in [&w.a, &w.b] {
                let inst = p
                    .components
                    .iter()
                    .find(|c| c.id == ep.component)
                    .unwrap_or_else(|| {
                        panic!("{}: missing component {}", path.display(), ep.component)
                    });
                let man = manifests.get(&inst.part).unwrap_or_else(|| {
                    panic!(
                        "{}: unknown part {} on {}",
                        path.display(),
                        inst.part,
                        ep.component
                    )
                });
                assert!(
                    man.terminals.iter().any(|t| t.id == ep.terminal),
                    "{}: missing terminal {}.{}",
                    path.display(),
                    ep.component,
                    ep.terminal
                );
            }
        }

        if runtime.is_none() {
            let engine = EngineHandle::spawn(base_lib.clone(), p.clone(), bus.clone());
            runtime = Some(Runtime::new(engine, bus.clone()));
        }
        let out = runtime.as_ref().unwrap().build_only(&p);
        assert!(
            out.ok,
            "{} failed to compile:\n{}",
            path.display(),
            out.stderr
        );
        println!(
            "  {:<32} {} components, {} wires, compiled in {} ms",
            path.file_name().unwrap().to_string_lossy(),
            p.components.len(),
            p.wires.len(),
            out.duration_ms
        );
        checked += 1;
    }
    assert_eq!(checked, expected);
}
