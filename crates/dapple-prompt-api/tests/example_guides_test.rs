//! Every guide under `examples/guides/` must pass a dry-run ingest with no
//! warnings, so the examples the README points newcomers at can't rot.
//!
//! A dry run parses and plans the guide exactly as a real ingest would, through
//! `POST /api/guides/ingest?dry_run=true`, without writing anything. New
//! examples are picked up automatically: any directory with a `guide.toml`.

mod consumer;
use consumer::{spawn_app, test_auth_header};

use std::path::{Path, PathBuf};

fn example_guides() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/guides");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("read {}: {e}", root.display()))
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.join("guide.toml").is_file())
        .collect();
    dirs.sort();
    dirs
}

fn tarball(dir: &Path) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let enc = flate2::write::GzEncoder::new(&mut buf, flate2::Compression::default());
        let mut archive = tar::Builder::new(enc);
        archive
            .append_dir_all(dir.file_name().expect("guide dir name"), dir)
            .expect("tar the guide dir");
        archive.finish().expect("finish tarball");
    }
    buf
}

#[tokio::test]
async fn every_example_guide_passes_a_dry_run_ingest() {
    let guides = example_guides();
    assert!(
        guides.len() >= 3,
        "expected at least 3 example guides, found {guides:?}"
    );

    let (base_url, _handle) = spawn_app().await;
    let client = reqwest::Client::new();
    let mut failures = Vec::new();

    for dir in &guides {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let form = reqwest::multipart::Form::new().part(
            "file",
            reqwest::multipart::Part::bytes(tarball(dir))
                .file_name(format!("{name}.tar.gz"))
                .mime_str("application/gzip")
                .unwrap(),
        );
        let response = client
            .post(format!("{base_url}/api/guides/ingest?dry_run=true"))
            .header("Authorization", test_auth_header())
            .multipart(form)
            .send()
            .await
            .expect("request failed");
        let status = response.status();
        let json: serde_json::Value = response.json().await.expect("invalid json");

        let warnings = json["warnings"].as_array().cloned().unwrap_or_default();
        if status != 200 || json["valid"] != true || !warnings.is_empty() {
            failures.push(format!("{name}: HTTP {status}: {json}"));
        }
    }

    assert!(
        failures.is_empty(),
        "example guides failed a dry-run ingest:\n{}",
        failures.join("\n")
    );
}
