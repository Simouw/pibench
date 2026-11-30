//! Importer coverage for FZP, FZPZ and SVG inputs.

use pibench_import::{import_fzp_package, import_svg, ImportOptions, PartPackage, TerminalSpec};
use pibench_proto::SourceInfo;
use std::collections::BTreeMap;
use std::io::Write;

fn parts_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/fritzing-parts")
}

fn rpi_options() -> ImportOptions {
    let mut opts = ImportOptions {
        slug: "rpi-test".into(),
        name: "Pi test".into(),
        category: "Boards".into(),
        auto_terminals: Some("physical".into()),
        ..Default::default()
    };
    opts.hide = (40..=46).map(|i| format!("connector{i}")).collect();
    opts
}

#[test]
fn imports_fzp_with_transforms_and_buses() {
    let root = parts_root();
    let pkg = PartPackage::from_fzp_file(&root.join("core/raspberry-pi-4B_1.fzp"), &root)
        .expect("package");
    let part = import_fzp_package(
        &pkg,
        &rpi_options(),
        SourceInfo {
            provider: "Fritzing parts library".into(),
            license: "CC BY-SA 3.0".into(),
            ..Default::default()
        },
    )
    .expect("import");
    let m = &part.manifest;
    assert_eq!(m.terminals.len(), 40, "40-pin header");
    assert_eq!(m.buses.len(), 3, "GND, 5V and 3V3 buses");
    assert!(m
        .terminals
        .iter()
        .any(|t| t.id == "phys6" && t.label == "GND"));
    assert!(m
        .terminals
        .iter()
        .any(|t| t.id == "phys11" && t.label == "GPIO17"));
    // positions come from the SVG, not from assumptions
    let p1 = m.terminals.iter().find(|t| t.id == "phys1").unwrap();
    let p2 = m.terminals.iter().find(|t| t.id == "phys3").unwrap();
    assert!((p2.x - p1.x - 9.6).abs() < 0.5, "0.1 inch pitch");
    assert!(m.width > 300.0 && m.height > 200.0);
    assert_eq!(part.svg.len() > 100_000, true);
    assert!(m.source.as_ref().unwrap().license.contains("CC BY-SA"));
}

#[test]
fn imports_fzpz_archive() {
    let root = parts_root();
    let tmp = tempfile::tempdir().unwrap();
    let fzpz = tmp.path().join("pi.fzpz");
    let fzp = std::fs::read(root.join("core/raspberry-pi-4B_1.fzp")).unwrap();
    let svg =
        std::fs::read(root.join("svg/core/breadboard/raspberry-pi-4B_1_breadboard.svg")).unwrap();
    {
        let file = std::fs::File::create(&fzpz).unwrap();
        let mut z = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        z.start_file("part.fzp", opts).unwrap();
        z.write_all(&fzp).unwrap();
        z.start_file("svg.breadboard.raspberry-pi-4B_1_breadboard.svg", opts)
            .unwrap();
        z.write_all(&svg).unwrap();
        z.finish().unwrap();
    }
    let pkg = PartPackage::from_fzpz(&fzpz).expect("fzpz");
    let part = import_fzp_package(
        &pkg,
        &rpi_options(),
        SourceInfo {
            provider: "Fritzing parts library".into(),
            license: "CC BY-SA 3.0".into(),
            ..Default::default()
        },
    )
    .expect("import");
    assert_eq!(part.manifest.terminals.len(), 40);
    assert_eq!(part.manifest.buses.len(), 3);
}

#[test]
fn imports_bare_svg_and_finds_connectors() {
    let svg =
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50">
      <rect x="20" y="10" width="60" height="30" fill="#888"/>
      <circle id="connector0pin" cx="10" cy="25" r="3" fill="none"/>
      <circle id="connector1pin" cx="90" cy="25" r="3" fill="none"/>
      <path id="connector2pad" d="M 45 5 h 10 v 10 h -10 z"/>
    </svg>"##;
    let mut opts = ImportOptions {
        slug: "svg-test".into(),
        name: "SVG test".into(),
        category: "Imported".into(),
        ..Default::default()
    };
    opts.terminals.insert(
        "connector2pad".into(),
        TerminalSpec {
            id: "pad".into(),
            label: "PAD".into(),
            kind: Some("pin".into()),
        },
    );
    let part = import_svg(svg, &opts, Default::default()).expect("svg import");
    assert_eq!(part.manifest.terminals.len(), 3);
    assert_eq!(part.manifest.width, 100.0);
    assert_eq!(part.manifest.height, 50.0);
    let t0 = part
        .manifest
        .terminals
        .iter()
        .find(|t| t.id == "connector0pin")
        .unwrap();
    assert!((t0.x - 10.0).abs() < 0.01 && (t0.y - 25.0).abs() < 0.01);
    assert!(
        part.manifest.sim.is_none(),
        "SVG import must be visual-only"
    );
}

#[test]
fn library_metadata_uses_options() {
    let root = parts_root();
    let pkg = PartPackage::from_fzp_file(&root.join("core/L293D.fzp"), &root).unwrap();
    let mut map = BTreeMap::new();
    map.insert(
        "connector0".to_string(),
        TerminalSpec {
            id: "en1".into(),
            label: "EN1".into(),
            kind: None,
        },
    );
    let opts = ImportOptions {
        slug: "l293d-test".into(),
        name: "L293D test".into(),
        category: "Motor drivers".into(),
        terminals: map,
        sim: Some(pibench_proto::SimSpec {
            model: "l293d".into(),
            params: serde_json::json!({"vdrop": 1.4}),
        }),
        ..Default::default()
    };
    let part = import_fzp_package(&pkg, &opts, Default::default()).unwrap();
    assert!(part.manifest.terminals.iter().any(|t| t.id == "en1"));
    assert_eq!(part.manifest.sim.unwrap().model, "l293d");
    assert!(
        part.manifest.buses.iter().any(|b| b.len() == 4),
        "ground bus"
    );
}
