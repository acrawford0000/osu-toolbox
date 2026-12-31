use super::*;
use std::fs;
fn sample() -> Result<Entry> {
    let mut entry = lookup(Provider::Tosu, "tosu-e38be45a-8b49-4316-8554-68eb116d5348")?;
    entry.count = 2;
    entry.bytes = 6;
    Ok(entry)
}
#[test]
fn only_known_entries_and_web_assets() -> Result<()> {
    let mut keys = HashSet::new();
    for provider in [Provider::Tosu, Provider::Stream] {
        for e in entries(provider)? {
            assert!(keys.insert(e.id.clone()) && component(&e.folder) && component(&e.folder()));
            assert!(e.bytes <= MAX_PACK && e.count <= 400);
            assert!(e.tree.len() == 40 && e.tree.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(e.preview.is_empty() || e.preview.starts_with(".github/images/"));
        }
    }
    assert_eq!(keys.len(), 74);
    assert!(lookup(Provider::Stream, "../counter").is_err());
    for bad in [
        "", "..", "CON.txt", "nul", "a:stream", "..\\file", "a.", "Lpt1", "COM2.jpg", "/sub",
        "AUX ", ".env",
    ] {
        assert!(!component(bad));
    }
    assert!(!asset("download.exe"));
    assert!(
        raw(Provider::Stream, "overlays/SC_PP Counter/index.html")?
            .as_str()
            .ends_with("/overlays/SC_PP%20Counter/index.html")
    );
    Ok(())
}
#[test]
fn validate_git_tree_and_content() -> Result<()> {
    let e = sample()?;
    let blob = |path| serde_json::json!({"path":path,"type":"blob","mode":"100644","size":3,"sha":"f2ba8f84ab5c1bce84a7b441cb1959cfc7093b7f"});
    let good = serde_json::json!({"sha":e.tree,"truncated":false,"tree":[blob("index.html"),blob("metadata.txt")]});
    let files = manifest(&e, good.to_string().as_bytes())?;
    assert!(verify(&files[0], b"abc").is_ok());
    assert!(verify(&files[0], b"abd").is_err());
    for (pointer, value) in [
        ("/truncated", serde_json::json!(true)),
        ("/sha", "wrong".into()),
        ("/tree/0/mode", "120000".into()),
        ("/tree/0/path", "../index.html".into()),
        ("/tree/0/size", (MAX_FILE + 1).into()),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(pointer).ok_or(INVALID)? = value;
        assert!(manifest(&e, bad.to_string().as_bytes()).is_err());
    }
    assert!(manifest(&e, b"{").is_err());
    Ok(())
}
#[test]
fn archive_preserves_edits_and_never_adopts_existing_files()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("static");
    fs::create_dir(&path)?;
    let root = Destination::new(path.clone())?;
    let entry = sample()?;
    let package = || -> Result<Package> {
        Ok(Package {
            entry: sample()?,
            files: vec![
                ("index.html".into(), b"example".to_vec()),
                ("sub/file.css".into(), vec![]),
            ],
        })
    };
    package()?.publish(&root)?;
    let dir = root.inspect(&entry)?;
    assert_eq!(root.scan(Provider::Tosu)?[&entry.id], Status::Downloaded);
    fs::write(dir.join("index.html"), "my edits")?;
    assert!(package()?.publish(&root).is_err());
    let confirmed = Destination::new(dir.clone())?;
    assert!(root.archive(&entry, &confirmed, &root).is_err());
    let elsewhere = Destination::new(temp.path().to_owned())?;
    let moved = path.join("before");
    fs::rename(&dir, &moved)?;
    package()?.publish(&root)?;
    assert!(root.archive(&entry, &confirmed, &elsewhere).is_err());
    assert_eq!(fs::read_to_string(dir.join("index.html"))?, "example");
    fs::rename(&dir, path.join("other"))?;
    fs::rename(&moved, &dir)?;
    root.archive(&entry, &confirmed, &elsewhere)?;
    assert!(!dir.exists());
    let archived = fs::read_dir(temp.path())?
        .flatten()
        .find(|f| f.path() != path)
        .ok_or(INVALID)?
        .path();
    assert_eq!(
        fs::read_to_string(archived.join(entry.folder()).join("index.html"))?,
        "my edits"
    );
    fs::create_dir(&dir)?;
    assert!(root.archive(&entry, &confirmed, &elsewhere).is_err());
    assert!(package()?.publish(&root).is_err());
    Ok(())
}
