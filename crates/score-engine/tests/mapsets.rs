//! Saved-set workflows use disposable game folders and no score imports.
use score_engine::{
    Installation, Profile,
    mapsets::{Error, folder, load, search},
};
use std::{fs, path::Path, process::Command, sync::Arc};
use tempfile::tempdir;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;
const MAP: &[u8] = b"osu file format v14\n[Metadata]\nTitle:Song\nArtist:Artist\nBeatmapSetID:-1\n";

#[test]
fn mapset_alias_preserves_stable_labels_and_matches_before_paging() -> Result {
    let base = tempdir()?;
    let root = base.path().join("stable");
    for label in ["01 - 千本桜", "02 - 千本桜", "03 - Other"] {
        let dir = root.join("Songs").join(label);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("map.osu"),
            "osu file format v14\n[Metadata]\nTitle:Thousand blossoms\nTitleUnicode:千本桜\nArtist:Artist\nVersion:Test\n",
        )?;
    }
    let p = Profile::open(&base.path().join("profile"))?;
    p.add(Installation::Stable(&root, None))?;
    let id = p.sources()?[0].id();
    for term in ["senbonzakura", "千本桜", "千本 Senbonzakura"] {
        let page = search(&p, &id, term, 1, 1, || false)?;
        assert_eq!(page.total, 2);
        let row = &page.items[0];
        assert_eq!(row.title, "02 - 千本桜");
        let preview = &page.previews[&row.id];
        assert_eq!(preview.title, "Thousand blossoms");
        assert_eq!(preview.title_original.as_deref(), Some("千本桜"));
        assert_eq!(preview.title_reading.as_deref(), Some("senbonzakura"));
    }
    Ok(())
}

#[test]
fn unpublished_stable_sets_use_the_current_shared_grant_across_rechecks() -> Result {
    let tmp = tempdir()?;
    let base = tmp.path();
    let game = base.join("game");
    let songs = base.join("custom");
    fs::create_dir(&game)?;
    for label in ["Song B", "Song A", "Another"] {
        fs::create_dir_all(songs.join(label))?;
        fs::write(songs.join(label).join("Normal.OSU"), MAP)?;
    }
    fs::create_dir(songs.join("Song without files"))?;
    let shared = base.join("shared");
    let setup = Profile::open_shared(&base.join("setup"), &shared)?;
    let profile = Profile::open_shared(&base.join("verifier"), &shared)?;
    setup.add(Installation::Stable(&game, Some(&songs)))?;
    let grant = setup.sources()?[0].id();
    let page = search(&profile, &grant, "sOnG", 1, 1, || false)?;
    assert_eq!(page.total, 2);
    assert_eq!(page.items.len(), 1);
    let row = &page.items[0];
    assert_eq!(row.title, "Song B");
    assert!(!serde_json::to_string(&page)?.contains("custom"));
    let first = load(&profile, &grant, &row.id, || false)?;
    assert_eq!(first.summary, *row);
    assert_eq!(first.files[0].bytes.as_deref(), Some(MAP));
    fs::write(songs.join("Song B/Normal.OSU"), b"saved edit")?;
    let second = load(&profile, &grant, &row.id, || false)?;
    assert_eq!(second.summary.id, first.summary.id);
    assert_ne!(second.files[0].hash, first.files[0].hash);
    assert!(matches!(
        load(&profile, &grant, "../game", || false),
        Err(Error::Missing)
    ));
    setup.remove_source(&grant)?;
    assert!(matches!(
        load(&profile, &grant, &row.id, || false),
        Err(Error::Installation)
    ));
    Ok(())
}

#[test]
fn picker_keeps_readable_files_when_other_assets_are_unsafe_or_oversized() -> Result {
    let tmp = tempdir()?;
    let root = osu_media::selected_directory(tmp.path())?;
    assert!(matches!(folder(&root, || false), Err(Error::Empty)));
    fs::write(root.join("Hard.osu"), MAP)?;
    fs::create_dir(root.join("素材"))?;
    fs::write(root.join("素材/movie.png"), b"synthetic")?;
    fs::write(root.join("story.osb"), b"[Events]")?;
    fs::File::create(root.join("huge.osu"))?.set_len(9 << 20)?;
    fs::write(root.join("linked.osu"), b"never read")?;
    fs::hard_link(root.join("linked.osu"), root.join("alias.osu"))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, root.join("loop"))?;
    let set = folder(&root, || false)?;
    assert_eq!(set.summary.installation, "folder");
    assert!(set.warnings.len() >= 3);
    let asset = |name: &str| {
        set.files
            .iter()
            .find(|file| file.name == name)
            .expect("manifest")
    };
    assert_eq!(asset("Hard.osu").bytes.as_deref(), Some(MAP));
    assert_eq!(asset("素材/movie.png").size, 9);
    assert_eq!(asset("story.osb").bytes.as_deref(), Some(&b"[Events]"[..]));
    for file in ["huge.osu", "linked.osu", "alias.osu"] {
        assert!(asset(file).bytes.is_none());
    }
    let mut count = 0;
    assert!(matches!(
        folder(&root, || {
            count += 1;
            count == 4
        }),
        Err(Error::Cancelled)
    ));
    Ok(())
}

#[test]
fn invalid_realm_is_never_treated_as_stable_and_cancellation_is_path_free() -> Result {
    let tmp = tempdir()?;
    let root = tmp.path();
    fs::create_dir_all(root.join("Songs/Set"))?;
    fs::write(root.join("Songs/Set/Normal.osu"), MAP)?;
    fs::write(root.join("client.realm"), b"bad")?;
    let profile = Profile::open(&root.join("profile"))?;
    profile.add(Installation::Lazer(root))?;
    let grant = profile.sources()?[0].id();
    assert!(matches!(
        search(&profile, &grant, "", 0, 1, || false),
        Err(Error::Lazer(osu_lazer::Error::Invalid))
    ));
    assert!(matches!(
        search(&profile, &grant, "", 0, 1, || true),
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        search(&profile, &grant, "", 0, 101, || false),
        Err(Error::Limit)
    ));
    Ok(())
}

#[test]
#[ignore = "requires the prepared development Realm JS fixture runtime"]
fn score_free_lazer_manifest_shares_blobs_and_reports_bad_or_missing_assets() -> Result {
    let tmp = tempdir()?;
    let root = tmp.path();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runtime = project.join("../../runtime/lazer/dist");
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    let mut command = Command::new(runtime.join(node));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env("REALM_DISABLE_ANALYTICS", "1")
        .arg(project.join("tests/mapsets.cjs"))
        .arg(&runtime)
        .current_dir(root)
        .status()?;
    assert!(status.success());
    let original = fs::read(root.join("client.realm"))?;
    let profile = Profile::open(&root.join("profile"))?;
    profile.add(Installation::Lazer(root))?;
    let grant = profile.sources()?[0].id();
    let page = search(&profile, &grant, "曲", 0, 10, || false)?;
    assert_eq!(page.total, 1);
    let row = &page.items[0];
    assert_eq!(row.client, "lazer");
    let set = load(&profile, &grant, &row.id, || false)?;
    assert_eq!(set.summary.id, row.id);
    assert_eq!(set.files.len(), 6);
    assert_eq!(set.files[0].bytes.as_deref(), Some(MAP));
    let asset = |name: &str| set.files.iter().find(|f| f.name == name).expect("manifest");
    assert!(Arc::ptr_eq(
        asset("a.wav").bytes.as_ref().expect("audio"),
        asset("sub/B.WAV").bytes.as_ref().expect("duplicate")
    ));
    assert!(asset("missing.png").bytes.is_none());
    assert!(asset("bad.png").bytes.is_none());
    assert_eq!(set.warnings.len(), 2);
    assert_eq!(fs::read(root.join("client.realm"))?, original);
    Ok(())
}
