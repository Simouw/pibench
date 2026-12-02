//! API integration tests: the same HTTP/WebSocket surface used by the UI.

use pibench_server::{start_with, Options};
use std::io::Read;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread")]
async fn api_project_run_save_export() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let handle = start_with(Options {
        port: 0,
        auth: false,
        data_dir: Some(tmp.path().to_path_buf()),
        library_dir: None,
    })
    .await
    .expect("server");
    let base = format!("http://{}", handle.addr);
    let client = reqwest::Client::new();

    let health: serde_json::Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["ok"], true);
    assert!(health["library"].as_u64().unwrap() >= 20);

    let lib: serde_json::Value = client
        .get(format!("{base}/api/library"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let manifests = lib["manifests"].as_array().unwrap();
    assert!(manifests.len() >= 20);
    assert!(manifests
        .iter()
        .any(|m| m["id"] == "l293d" && m["sim"]["model"] == "l293d"));

    let mut project: serde_json::Value = client
        .get(format!("{base}/api/project"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(project["format"], "pibench-project");
    assert!(project["components"].as_array().unwrap().len() >= 4);

    // rename + save
    project["meta"]["name"] = "Acceptance test circuit".into();
    let saved: serde_json::Value = client
        .post(format!("{base}/api/projects/save"))
        .json(&serde_json::json!({
            "name": "Acceptance test circuit",
            "project": project,
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(saved["ok"], true);

    let list: serde_json::Value = client
        .get(format!("{base}/api/projects"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["name"] == "Acceptance test circuit"));

    let reopened: serde_json::Value = client
        .get(format!("{base}/api/projects/acceptance-test-circuit"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(reopened["meta"]["name"], "Acceptance test circuit");
    assert_eq!(
        reopened["source"]["files"]["main.c"],
        project["source"]["files"]["main.c"]
    );

    // export sources: byte-identical C file in the zip
    let bytes = client
        .get(format!("{base}/api/export/source"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut main = String::new();
    zip.by_name("main.c")
        .unwrap()
        .read_to_string(&mut main)
        .unwrap();
    assert_eq!(
        main,
        project["source"]["files"]["main.c"].as_str().unwrap(),
        "exported source must be unchanged"
    );
    assert!(zip.by_name("Makefile").is_ok());

    // practical-work report: notes, GPIO table, component list and unchanged sources
    let bytes = client
        .get(format!("{base}/api/export/report"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut report_main = String::new();
    zip.by_name("main.c")
        .unwrap()
        .read_to_string(&mut report_main)
        .unwrap();
    assert_eq!(
        report_main,
        project["source"]["files"]["main.c"].as_str().unwrap()
    );
    let mut gpio = String::new();
    zip.by_name("gpio.csv")
        .unwrap()
        .read_to_string(&mut gpio)
        .unwrap();
    assert!(gpio.contains("11,17,0,GPIO17"), "gpio table: {gpio}");
    let mut readme = String::new();
    zip.by_name("README.md")
        .unwrap()
        .read_to_string(&mut readme)
        .unwrap();
    assert!(readme.contains("Acceptance test circuit"));
    assert!(zip.by_name("components.csv").is_ok());

    // run the project through the API and observe the LED
    let _: serde_json::Value = client
        .post(format!("{base}/api/run"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut saw_led = false;
    for _ in 0..100 {
        let st: serde_json::Value = client
            .get(format!("{base}/api/status"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if st["phase"] == "running" || st["phase"] == "exited" {
            let state: serde_json::Value = client
                .get(format!("{base}/api/state"))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(led) = state["components"]["LED1"]["led"].as_object() {
                if led["brightness"].as_f64().unwrap_or(0.0) > 0.2 {
                    saw_led = true;
                    break;
                }
            }
        }
        if st["phase"] == "failed" {
            panic!("run failed: {st}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(saw_led, "LED did not light through the HTTP API");

    let _: serde_json::Value = client
        .post(format!("{base}/api/stop"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let st: serde_json::Value = client
        .get(format!("{base}/api/status"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st["phase"], "stopped");

    let _ = handle.shutdown.send(());
}

#[tokio::test(flavor = "multi_thread")]
async fn api_rejects_bad_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let handle = start_with(Options {
        port: 0,
        auth: false,
        data_dir: Some(tmp.path().to_path_buf()),
        library_dir: None,
    })
    .await
    .unwrap();
    let base = format!("http://{}", handle.addr);
    let client = reqwest::Client::new();
    let mut project: serde_json::Value = client
        .get(format!("{base}/api/project"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    project["components"][0]["part"] = "does-not-exist".into();
    let res = client
        .put(format!("{base}/api/project"))
        .json(&project)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json().await.unwrap();
    assert!(body["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "unknown-part"));
    let _ = handle.shutdown.send(());
}

#[tokio::test(flavor = "multi_thread")]
async fn api_requires_the_launch_token() {
    let tmp = tempfile::tempdir().unwrap();
    let handle = start_with(Options {
        port: 0,
        auth: true,
        data_dir: Some(tmp.path().to_path_buf()),
        library_dir: None,
    })
    .await
    .unwrap();
    let base = format!("http://{}", handle.addr);
    let client = reqwest::Client::new();

    let r = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), reqwest::StatusCode::UNAUTHORIZED);

    let r = client
        .get(format!("{base}/api/health?token={}", handle.token))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), reqwest::StatusCode::OK);

    let r = client
        .get(format!("{base}/api/health"))
        .bearer_auth(&handle.token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), reqwest::StatusCode::OK);

    // static assets are intentionally public (no secrets in the UI bundle)
    let r = client.get(format!("{base}/")).send().await.unwrap();
    assert!(r.status().is_success() || r.status() == reqwest::StatusCode::NOT_FOUND);

    let _ = handle.shutdown.send(());
}
