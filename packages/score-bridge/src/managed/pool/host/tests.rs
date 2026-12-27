use super::*;
use zip::write::SimpleFileOptions;

type Test = Result<(), Box<dyn std::error::Error>>;

fn skin(root: &Path, members: &[(&str, &[u8])]) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = root.join("local.osk");
    let mut zip = zip::ZipWriter::new(File::create(&path)?);
    for &(name, bytes) in members {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(bytes)?;
    }
    drop(zip.finish()?);
    Ok(path)
}

#[test]
fn host_files_use_stable_settings_and_optional_empty_ipc_marker() -> Test {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    assert_eq!(prepare(root, " OWC ", 4, true, None)?, 0);
    assert_eq!(
        fs::read_to_string(root.join("tournament.cfg"))?,
        "TeamSize = 4\r\nacronym = OWC\r\n"
    );
    assert!(fs::read(root.join("ipc.txt"))?.is_empty());
    assert!(fs::read_to_string(root.join(GUIDE))?.contains("--tournament"));
    assert!(!root.join("Skins").exists());
    assert!(prepare(root, "NEW", 2, false, None).is_err());
    assert!(fs::read_to_string(root.join("tournament.cfg"))?.contains("OWC"));
    Ok(())
}

#[test]
fn rejects_config_injection_and_unsupported_teams_before_writing() -> Test {
    let temp = tempfile::tempdir()?;
    for &(acronym, size) in &[
        ("  ", 2),
        ("Cup\racronym=bad", 4),
        ("ABC\n", 4),
        ("A=B", 3),
        ("OWC", 0),
        ("OWC", 9),
    ] {
        assert!(prepare(temp.path(), acronym, size, false, None).is_err());
    }
    assert!(fs::read_dir(temp.path())?.next().is_none());
    Ok(())
}

#[test]
fn expands_only_flat_skin_assets_without_bundled_programs_or_other_configs() -> Test {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let source = skin(
        root,
        &[
            ("Wrapper/skin.ini", b"[General]\nName: Fixture"),
            ("Wrapper/hitcircle.png", b"fixture"),
            ("Wrapper/startup.EXE", b"MZ"),
            ("Wrapper/autorun.ini", b"ignored"),
            ("Wrapper/extra.png.cmd", b"ignored"),
            ("Wrapper/run.lnk", b"ignored"),
        ],
    )?;
    assert_eq!(prepare(root, "ABC", 1, false, Some(&source))?, 2);
    let assets = root.join("Skins/Tournament");
    assert_eq!(fs::read_dir(&assets)?.count(), 2);
    assert_eq!(fs::read(assets.join("hitcircle.png"))?, b"fixture");
    assert!(!root.join("ipc.txt").exists());
    assert!(!fs::read_to_string(root.join(GUIDE))?.contains("ipc.txt"));
    Ok(())
}

#[test]
fn rejects_unsafe_corrupt_ambiguous_or_oversized_skins() -> Test {
    for entries in [
        vec![("../unsafe.png", b"x".as_slice())],
        vec![("wall.png:stream.png", b"x")],
        vec![("CON.wav", b"x")],
        vec![("only.dll", b"x")],
        vec![("masked.png", b"MZpayload")],
        vec![("one/a.png", b"x"), ("two/b.png", b"y")],
        vec![("a.png", b"x"), ("A.PNG", b"y")],
        vec![("skin.ini", &vec![b' '; (256 << 10) + 1])],
    ] {
        let temp = tempfile::tempdir()?;
        let source = skin(temp.path(), &entries)?;
        assert!(unpack(temp.path(), &source).is_err());
    }
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("empty.osk");
    fs::write(&source, b"")?;
    assert!(unpack(temp.path(), &source).is_err());
    Ok(())
}

#[test]
fn accepts_only_separate_regular_client_and_detects_the_prepared_phase() -> Test {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let exe = root.join("osu!.exe");
    fs::write(&exe, b"MZ synthetic fixture")?;
    assert!(!launch::client(&exe, &[])?);
    assert!(launch::client(&exe, &[root.to_owned()]).is_err());
    let other = root.join("osu!install.exe");
    fs::write(&other, b"MZ synthetic fixture")?;
    assert!(launch::client(&other, &[]).is_err());
    assert!(launch::client(&exe, &[]).is_err());
    fs::write(root.join("scores.db"), [])?;
    assert!(launch::client(&exe, &[]).is_err());
    prepare(root, "CUP", 5, false, None)?;
    assert!(launch::client(&exe, &[])?);
    assert!(launch::client(&exe, &[root.to_owned()]).is_err());
    fs::write(&exe, b"fake")?;
    assert!(launch::client(&exe, &[]).is_err());
    Ok(())
}
