//! Offline tests using disposable folders and a synthetic signed payload.
use super::*;
use serde_json::{Value, json};
use std::fs;
use tauri::test::{mock_builder, mock_context, noop_assets};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const TOOLBOX: &str = include_str!("../../../../apps/desktop/toolbox/src-tauri/tauri.conf.json");
const SCORE: &str =
    include_str!("../../../../apps/desktop/score-explorer/src-tauri/tauri.conf.json");
const CHART: &str = include_str!("../../../../apps/desktop/chart/src-tauri/tauri.conf.json");

// Public verification vector only. The throwaway private key was never serialized.
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IFRFU1QKUldSN3ZhaFhtQnNUZWdxUnI3eEtmTFhuaG9KTU14Zy9BaEZwSVVWUnIraXZlaFJQVXM3T0JZRXQK";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHVwZGF0ZXIgdGVzdHMKUlVSN3ZhaFhtQnNUZWlRN3hJVG5CRFR6bHBteStMRDRFaGcydVZNZk9OalNUQTZLUk9mYWJVMU5sdGhneUpDK1pqL1VhS3Y1b3M2b3NDemY2RlhLSFhnVXNlOUl4NmduY2c4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NTAwMDAwCWZpbGU6b3N1LXRvb2xib3gtMS4yLjMtd2luZG93cy14NjQtc2V0dXAuZXhlCXZlcnNpb246MS4yLjMKU0FXNFNEeGFueVptR1NIaE56WU15ZzRXcHFvY05SSTh5K0JDa3Z4cndXeEJsUFVXOFVvZDVGUkZ1Tm0wY09DUk1QWWhrdldGZXl4eHRGcEhNbUxqQXc9PQo=";
const PAYLOAD: &[u8] = b"Synthetic installer bytes for updater tests";

fn manifest() -> Value {
    json!({
        "version": "1.2.3", "notes": "New release",
        "platforms": { "windows-x86_64": {
            "url": "https://github.com/acrawford0000/osu-toolbox/releases/download/v1.2.3/osu-toolbox-1.2.3-windows-x64-setup.exe",
            "signature": SIGNATURE
        }}
    })
}

#[test]
fn defaults_and_saved_choices_are_shared_but_portable_is_manual_by_default() -> TestResult {
    let home = tempfile::tempdir()?;
    let root = home.path();
    let initial = storage::preferences(root, true)?;
    assert_eq!(initial.mode, Mode::Automatic);
    assert!(!initial.configured);
    assert!(!initial.always);
    assert_eq!(storage::preferences(root, false)?.mode, Mode::Manual);
    storage::save(root, true, Mode::Automatic, true)?;
    assert_eq!(storage::preferences(root, false)?.mode, Mode::Notify);
    assert!(!storage::preferences(root, false)?.always);
    assert_eq!(storage::preferences(root, true)?.mode, Mode::Automatic);
    assert!(storage::save(root, false, Mode::Automatic, false).is_err());
    assert!(storage::save(root, false, Mode::Notify, true).is_err());
    storage::save(root, false, Mode::Notify, false)?;
    assert_eq!(storage::preferences(root, true)?.mode, Mode::Notify);
    assert!(storage::preferences(root, true)?.always);
    assert!(storage::preferences(root, false)?.configured);
    storage::save(root, false, Mode::Manual, false)?;
    assert_eq!(storage::preferences(root, true)?.mode, Mode::Manual);
    assert!(!storage::preferences(root, true)?.always);
    storage::save(root, true, Mode::Manual, true)?;
    assert!(storage::preferences(root, true)?.always);
    fs::write(root.join("preferences.json"), b"{}")?;
    assert!(storage::preferences(root, true).is_err());
    fs::write(root.join("preferences.json"), [0; 1025])?;
    assert!(storage::preferences(root, true).is_err());
    storage::save(root, true, Mode::Manual, false)?;
    assert_eq!(storage::preferences(root, true)?.mode, Mode::Manual);
    Ok(())
}

#[test]
fn release_identity_requires_each_hosts_exact_manifest_and_product() -> TestResult {
    for (data, binary) in [
        (TOOLBOX, "osu-toolbox"),
        (SCORE, "osu-toolbox-score-explorer"),
        (CHART, "osu-toolbox-chart"),
    ] {
        let mut config: tauri::Config = serde_json::from_str(data)?;
        let product = Product::identify(&config).ok_or(UNAVAILABLE)?;
        assert_eq!(product.binary, binary);
        assert!(!trusted_key(&config));
        let updater = config.plugins.0.get_mut("updater").ok_or(UNAVAILABLE)?;
        updater["endpoints"] = json!(["https://example.invalid/app.json"]);
        assert!(Product::identify(&config).is_none());
        config.identifier.push_str(".preview");
        assert!(Product::identify(&config).is_none());
    }
    Ok(())
}

#[test]
fn real_updater_verifies_staged_bytes_signed_version_and_product_offline() -> TestResult {
    let mut context = mock_context(noop_assets());
    let mut config: tauri::Config = serde_json::from_str(TOOLBOX)?;
    config.plugins.0.get_mut("updater").ok_or(UNAVAILABLE)?["pubkey"] = json!(KEY);
    assert!(trusted_key(&config));
    let product = Product::identify(&config).ok_or(UNAVAILABLE)?;
    context.config_mut().plugins = config.plugins;
    let app = mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)?;
    let updater = product.updater(app.handle())?;
    let folder = tempfile::tempdir()?;
    let instance = Instance::join(folder.path())?;
    let stage = instance.staging()?;
    let data = serde_json::to_vec(&manifest())?;
    stage.save(&data, PAYLOAD)?;
    let restored = restore(&stage, product, &updater)?.ok_or(INVALID)?;
    assert!(restored.summary().ready);
    assert_eq!(restored.summary().version, "1.2.3");
    assert!(stage.discard(&json!({"version":"1.2.2"})).is_err());
    assert_eq!(stage.payload()?, PAYLOAD);
    assert!(stage.save(&data, b"overwriting a ready update").is_err());
    fs::write(folder.path().join("update.exe"), b"tampered")?;
    assert!(restore(&stage, product, &updater).is_err());
    stage.clear()?;
    fs::write(folder.path().join("update.exe"), b"partial")?;
    assert!(restore(&stage, product, &updater)?.is_none());
    assert!(!folder.path().join("update.exe").exists());

    let original = manifest().to_string();
    for tampered in [
        original.replace("github.com", "example.org"),
        original.replace("setup.exe", "portable.zip"),
        original.replace("1.2.3", "1.2.4"),
        original.replace("windows-x86_64", "windows-aarch64"),
        original.replace(SIGNATURE, "corrupt"),
        "{}".into(),
        String::new(),
    ] {
        assert!(product.parse(&updater, tampered.as_bytes()).is_err());
    }
    let chart = Product::identify(&serde_json::from_str(CHART)?).ok_or(UNAVAILABLE)?;
    assert!(
        chart
            .parse(
                &updater,
                original
                    .replace("/osu-toolbox-1.", "/osu-toolbox-chart-1.")
                    .as_bytes()
            )
            .is_err()
    );
    for ignored in ["0.1.0", "0.0.9", "1.2.3-beta.1", "1.2.3+test"] {
        assert!(
            product
                .parse(&updater, original.replace("1.2.3", ignored).as_bytes())?
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn instances_and_transfers_exclude_conflicts_and_recover_after_failure() -> TestResult {
    let folder = tempfile::tempdir()?;
    let first = Instance::join(folder.path())?;
    let second = Instance::join(folder.path())?;
    let stage = first.staging()?;
    assert!(second.staging().is_err());
    assert!(first.alone(|| panic!("another window is open")).is_err());
    drop(stage);
    assert!(second.staging().is_ok());
    drop(second);
    assert_eq!(first.alone(|| Err("launch failed")), Err("launch failed"));
    first.alone(|| Ok(()))?;
    Ok(())
}

#[test]
fn installation_excludes_adoption_and_background_jobs_without_creating_a_profile() -> TestResult {
    let home = tempfile::tempdir()?;
    let root = home.path();
    let profile = root.join("score-explorer-v1");
    let lease = storage::idle_library(root)?;
    assert!(storage::idle_library(root).is_err());
    drop(lease);
    assert!(!profile.exists());
    fs::create_dir(&profile)?;
    assert!(storage::idle_library(root).is_err());
    assert!(!profile.join("jobs.lock").exists());
    fs::write(
        profile.join(".toolbox-profile"),
        b"osu-toolbox/shared-history/v1\n",
    )?;
    let (bootstrap, job) = storage::idle_library(root)?;
    drop(bootstrap);
    assert!(storage::idle_library(root).is_err());
    drop(job);
    assert!(storage::idle_library(root).is_ok());
    let outside = root.join("untouched");
    fs::write(&outside, b"")?;
    fs::remove_file(profile.join("jobs.lock"))?;
    fs::hard_link(&outside, profile.join("jobs.lock"))?;
    assert!(storage::idle_library(root).is_err());
    assert_eq!(fs::read(outside)?, b"");
    Ok(())
}

#[test]
fn installer_excludes_in_process_work_through_launch() -> TestResult {
    let job = work()?;
    assert!(ACTIVITY.try_write().is_err());
    drop(job);
    let launch = ACTIVITY.try_write()?;
    assert!(work().is_err());
    drop(launch);
    assert!(work().is_ok());
    Ok(())
}

#[test]
fn username_and_update_preferences_can_change_concurrently() -> TestResult {
    let home = tempfile::tempdir()?;
    let root = home.path();
    let updates = storage::directory(&root.join("updates-v1"))?;
    storage::save(&updates, true, Mode::Automatic, true)?;
    std::thread::scope(|scope| {
        let policy = scope.spawn(|| storage::save(&updates, false, Mode::Notify, false));
        let name = scope.spawn(|| crate::username::save(root, "", "Test-Player"));
        assert_eq!(policy.join().expect("policy thread"), Ok(()));
        assert_eq!(name.join().expect("username thread"), Ok(None));
    });
    assert_eq!(crate::username::read(root)?, "Test-Player");
    let saved = storage::preferences(&updates, true)?;
    assert_eq!(saved.mode, Mode::Notify);
    assert!(saved.always);
    Ok(())
}
