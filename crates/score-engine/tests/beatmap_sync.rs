//! Synthetic two-client acceptance and coverage checks.
use score_engine::{Installation, Profile, catalog::sync::Query};
use serde_json::{json, to_value};
use std::{error::Error, fs, path::Path, process::Command};
type Test = Result<(), Box<dyn Error>>;

#[test]
fn missing_or_unsupported_client_is_never_an_empty_target() -> Test {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let p = Profile::open_shared(&root.join("app"), &root.join("shared"))?;
    let stable = root.join("stable");
    fs::create_dir_all(stable.join("Songs"))?;
    p.add(Installation::Stable(&stable, None))?;
    assert!(p.sync_inventory()?.token.is_empty());
    p.refresh_beatmaps()?;
    let inventory = p.sync_inventory()?;
    assert_eq!(to_value(&inventory)?["sources"][0]["status"], "ready");
    let id = p.sources()?[0].id();
    assert!(
        p.compare_beatmaps(&inventory.token, &id, &id, |_, _| true)
            .is_err()
    );
    let lazer = root.join("lazer");
    fs::create_dir_all(lazer.join("files"))?;
    fs::write(lazer.join("client.realm"), b"invalid")?;
    p.add(Installation::Lazer(&lazer))?;
    let updated = to_value(p.sync_inventory()?)?;
    assert_eq!(updated["sources"][1]["status"], "unavailable");
    assert!(!updated.to_string().contains("client.realm"));
    assert!(
        p.compare_beatmaps(&inventory.token, &id, &p.sources()?[1].id(), |_, _| true)
            .is_err()
    );
    Ok(())
}

#[test]
#[ignore = "requires pnpm prepare:lazer for synthetic Realm generation"]
fn dual_client_plan_file_checks_and_revocation() -> Test {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let stable = root.join("stable");
    let set = stable.join("Songs/Example");
    fs::create_dir_all(&set)?;
    let write = |name: &str, id: u32| {
        fs::write(
            set.join(format!("{name}.osu")),
            format!(
                "osu file format v14\n[General]\nAudioFilename:a.wav\n[Metadata]\nArtist:Kite Atlas\nTitle:Low Tide\nVersion:{name}\nBeatmapID:{id}\n"
            ),
        )
    };
    write("Hard", 8102)?;
    write("Expert", 8103)?;
    fs::write(set.join("a.wav"), b"shared synthetic file")?;
    let lazer = root.join("lazer");
    fs::create_dir(&lazer)?;
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runtime = project.join("../../runtime/lazer/dist");
    let success = Command::new(runtime.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env("REALM_DISABLE_ANALYTICS", "1")
        .arg(project.join("tests/mapsets.cjs"))
        .arg(&runtime)
        .arg("sync")
        .current_dir(&lazer)
        .status()?;
    assert!(success.success());
    let p = Profile::open_shared(&root.join("app"), &root.join("shared"))?;
    p.add(Installation::Stable(&stable, None))?;
    p.add(Installation::Lazer(&lazer))?;
    p.refresh_beatmaps()?;
    let token = p.sync_inventory()?.token;
    let pair = p.sources()?;
    let (a, b) = (pair[0].id(), pair[1].id());
    assert!(p.compare_beatmaps(&token, &a, &b, |_, _| false).is_err());
    let plan = p.compare_beatmaps(&token, &a, &b, |_, _| true)?;
    let query: Query = serde_json::from_value(
        json!({"run":1,"finding":"all","direction":"both","offset":0,"limit":4,"search":""}),
    )?;
    let page = to_value(plan.page(&query)?)?;
    let summary = to_value(plan.summary(1))?;
    assert_eq!(summary["toStable"]["sets"], 1, "{page}");
    assert_eq!(summary["toLazer"]["sets"], 1, "{page}");
    assert!(summary["toStable"]["bytes"].is_null());
    assert!(p.check_sync_files(&plan, false, |_, _| false).is_err());
    fs::write(set.join("Hard.osu"), b"changed")?;
    let first = p.check_sync_files(&plan, false, |_, _| true)?;
    let summary = to_value(first.summary(2))?;
    assert_eq!(summary["toLazer"]["failed"], 1);
    assert_eq!(summary["toStable"]["files"], 3, "{summary}");
    write("Hard", 8102)?;
    let retried = p.check_sync_files(&first, true, |_, _| true)?;
    let summary = to_value(retried.summary(3))?;
    assert_eq!(summary["toLazer"]["files"], 3);
    assert_eq!(summary["toStable"]["files"], 3);
    let expected = fs::metadata(set.join("Hard.osu"))?.len()
        + fs::metadata(set.join("Expert.osu"))?.len()
        + fs::metadata(set.join("a.wav"))?.len();
    assert_eq!(summary["toLazer"]["bytes"], expected);
    fs::rename(lazer.join("files"), lazer.join("offline"))?;
    assert!(p.validate_sync(&retried).is_err());
    fs::rename(lazer.join("offline"), lazer.join("files"))?;
    write("Extra", 8104)?;
    let chart = set.join("Extra.osu");
    fs::write(
        &chart,
        fs::read_to_string(&chart)?.replace("AudioFilename:a.wav", ""),
    )?;
    p.refresh_beatmaps()?;
    assert!(p.validate_sync(&retried).is_err());
    let changed = p.compare_beatmaps(&p.sync_inventory()?.token, &a, &b, |_, _| true)?;
    let checked = p.check_sync_files(&changed, false, |_, _| true)?;
    let summary = to_value(checked.summary(4))?;
    assert_eq!(summary["toLazer"]["failed"], 1);
    assert!(summary["toLazer"]["bytes"].is_null());
    Ok(())
}

#[test]
fn empty_reconnected_source_requires_a_new_coverage_publication() -> Test {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let p = Profile::open_shared(&root.join("app"), &root.join("shared"))?;
    for name in ["one", "two"] {
        fs::create_dir_all(root.join(name).join("Songs"))?;
        p.add(Installation::Stable(&root.join(name), None))?;
    }
    fs::rename(root.join("two"), root.join("away"))?;
    p.refresh_beatmaps()?;
    fs::rename(root.join("away"), root.join("two"))?;
    let before = p.sync_inventory()?;
    assert_eq!(to_value(&before)?["sources"][1]["status"], "partial");
    p.refresh_beatmaps()?;
    let after = p.sync_inventory()?;
    assert_ne!(before.token, after.token);
    assert_eq!(to_value(after)?["sources"][1]["status"], "ready");
    Ok(())
}
