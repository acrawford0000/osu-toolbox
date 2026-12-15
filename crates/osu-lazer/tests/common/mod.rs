//! Shared generator for synthetic Realm JS fixtures in opt-in tests.
use std::{path::Path, process::Command};
use tempfile::TempDir;

pub fn fixture(scenario: &str) -> TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/lazer");
    let runtime = source.join("dist");
    let root = tempfile::Builder::new()
        .prefix("synthetic 曲 ")
        .tempdir()
        .expect("fixture directory");
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    let status = Command::new(runtime.join(node))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env("REALM_DISABLE_ANALYTICS", "1")
        .arg(source.join("fixture.cjs"))
        .arg(runtime)
        .arg(scenario)
        .current_dir(root.path())
        .status()
        .expect("prepare the lazer runtime first");
    assert!(status.success());
    root
}
