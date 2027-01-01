//! .NET BinaryWriter / GZipStream golden fixtures, independent of the Toolbox encoder.
use score_engine::{FolderRegistry, Profile, collection_copies::exchange::preview};
use std::{fs, io::Read, sync::atomic::AtomicBool};

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn portable_versions_are_create_only_and_preserve_order() -> Test {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let shared = root.join("shared");
    let p = Profile::open_shared(&root.join("first"), &shared)?;
    let peer = Profile::open_shared(&root.join("second"), &shared)?;
    let registry = FolderRegistry::open(&shared)?;
    let stop = AtomicBool::new(false);
    let hashes = ["a".repeat(32), "f".repeat(32), "a".repeat(32)];
    for fixture in ["o!dm8.osdb", "o!dm8min.osdb"] {
        let rows = preview(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(fixture),
            &stop,
        )?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "夜の街");
        assert_eq!(rows[0].hashes, hashes);
        assert_eq!(rows[0].name, rows[1].name);
        assert!(rows[1].hashes.is_empty());
    }
    let saved = p.create_collection_from_hashes("夜の街", &hashes)?;
    let id = &saved.version.id;
    let other = peer.create_collection_from_hashes("夜の街", &[])?;
    assert_ne!(id, &other.version.id);
    assert!(
        p.create_collection_from_hashes("bad", &["x".repeat(32)])
            .is_err()
    );
    assert!(p.create_collection_from_hashes("bad\n", &[]).is_err());
    assert_eq!(peer.collection_copies()?.len(), 2);
    peer.save_collection_copy(id, 1, "Different", &hashes[..1])?;
    let folder = root.join("export");
    fs::create_dir(&folder)?;
    assert!(
        p.export_osdb(&registry, &folder, id, 1, &AtomicBool::new(true))
            .is_err()
    );
    assert_eq!(fs::read_dir(&folder)?.count(), 0);
    let filename = p.export_osdb(&registry, &folder, id, 1, &stop)?;
    let path = folder.join(filename);
    let bytes = fs::read(&path)?;
    assert_eq!(&bytes[..9], b"\x08o!dm8min");
    let mut body = Vec::new();
    flate2::read::GzDecoder::new(&bytes[9..]).read_to_end(&mut body)?;
    assert_eq!(
        &body[9..17],
        &(saved.version.saved_at as f64 / 86_400_000.0 + 25569.0).to_le_bytes()
    );
    body[9..17].copy_from_slice(&25569f64.to_le_bytes());
    assert_eq!(body, include_bytes!("export-v8.body"));
    let rows = preview(&path, &stop)?;
    assert_eq!(rows[0].hashes, hashes);
    let imported = peer.create_collection_from_hashes(&rows[0].name, &rows[0].hashes)?;
    assert_ne!(&imported.version.id, id);
    assert_eq!(p.collection_copy(&imported.version.id, 1)?.hashes, hashes);
    assert_eq!(p.collection_history(id)?.len(), 2);
    assert!(p.export_osdb(&registry, &folder, id, 1, &stop).is_err());
    assert_eq!(fs::read(path)?, bytes);
    fs::write(folder.join("client.realm"), [])?;
    assert!(p.export_osdb(&registry, &folder, id, 2, &stop).is_err());
    Ok(())
}

#[test]
fn rejects_corrupt_and_excessive_files() -> Test {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("sample.osdb");
    let golden = include_bytes!("o!dm8min.osdb");
    let stop = AtomicBool::new(false);
    for n in [0, 1, 9, 15, golden.len() - 1] {
        fs::write(&path, &golden[..n])?;
        assert!(preview(&path, &stop).is_err());
    }
    let mut corrupt = golden.to_vec();
    corrupt[golden.len() - 8] ^= 1;
    fs::write(&path, corrupt)?;
    assert!(preview(&path, &stop).is_err());
    fs::File::create(&path)?.set_len((16 << 20) + 1)?;
    assert!(preview(&path, &stop).is_err());
    Ok(())
}

#[test]
fn rejects_ambiguous_counts_hashes_and_trailing_records() -> Test {
    use std::io::Write;
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("sample.osdb");
    let stop = AtomicBool::new(false);
    let golden = include_bytes!("export-v8.body");
    let count = 9 + 8 + 13;
    let entries = count + 4 + 10 + 4 + 4;
    let check = |body: &[u8]| -> Test {
        let mut gzip =
            flate2::write::GzEncoder::new(golden[..9].to_vec(), flate2::Compression::fast());
        gzip.write_all(body)?;
        fs::write(&path, gzip.finish()?)?;
        assert!(preview(&path, &stop).is_err());
        Ok(())
    };
    for (pos, n) in [
        (count, -1i32),
        (count, 1001),
        (entries, -1),
        (entries, 100001),
    ] {
        let mut body = golden.to_vec();
        body[pos..pos + 4].copy_from_slice(&n.to_le_bytes());
        check(&body)?;
    }
    let mut bad = golden.to_vec();
    bad[entries + 5] = b'z';
    check(&bad)?;
    check(&[golden.as_slice(), &[0]].concat())?;
    check(&vec![0; (32 << 20) + 1])?;
    Ok(())
}

#[test]
fn maximum_copy_round_trips_and_canceled_preview_is_read_only() -> Test {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let shared = root.join("shared");
    let profile = Profile::open_shared(&root.join("profile"), &shared)?;
    let registry = FolderRegistry::open(&shared)?;
    let stop = AtomicBool::new(false);
    let mut hashes = vec!["0".repeat(32); 100000];
    hashes[99999] = "a".repeat(32);
    let name = "夜".repeat(85);
    let saved = profile.create_collection_from_hashes(&name, &hashes)?;
    let file = profile.export_osdb(&registry, root, &saved.version.id, 1, &stop)?;
    let path = root.join(file);
    assert!(preview(&path, &AtomicBool::new(true)).is_err());
    let rows = preview(&path, &stop)?;
    assert_eq!(rows[0].name, name);
    assert_eq!(rows[0].hashes, hashes);
    hashes.push("1".repeat(32));
    assert!(
        profile
            .create_collection_from_hashes(&name, &hashes)
            .is_err()
    );
    assert_eq!(profile.collection_copies()?.len(), 1);
    Ok(())
}

#[test]
fn stable_backups_keep_exact_occurrences_and_reject_partial_imports() -> Test {
    use osu_db::{CollectionList, collection::Collection};

    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("collection.DB");
    let stop = AtomicBool::new(false);
    let hash = "00112233445566778899AaBbCcDdEeFf".to_owned();
    let list = |beatmap_hashes| Collection {
        name: Some("練習".into()),
        beatmap_hashes,
    };
    let write = |collections| -> Test {
        CollectionList {
            version: 20250107,
            collections,
        }
        .to_file(&path)?;
        Ok(())
    };
    write(vec![
        list(vec![
            Some(hash.clone()),
            Some("f".repeat(32)),
            Some(hash.to_lowercase()),
        ]),
        list(vec![]),
    ])?;
    let original = fs::read(&path)?;
    let rows = preview(&path, &stop)?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "練習");
    assert_eq!(rows[1].name, rows[0].name);
    assert!(rows[1].hashes.is_empty());
    assert_eq!(
        rows[0].hashes,
        [hash.to_lowercase(), "f".repeat(32), hash.to_lowercase()]
    );
    assert!(preview(&path, &AtomicBool::new(true)).is_err());
    assert_eq!(fs::read(&path)?, original);
    fs::write(&path, &original[..original.len() - 1])?;
    assert!(preview(&path, &stop).is_err());
    write(vec![list(vec![Some(hash.clone())]), list(vec![None])])?;
    assert!(matches!(preview(&path, &stop), Err(reason) if reason.contains("without an MD5")));
    write(vec![
        list(vec![Some(hash.clone()); 50000]),
        list(vec![Some(hash); 50001]),
    ])?;
    assert!(matches!(preview(&path, &stop), Err(reason) if reason.contains("100,000")));
    write((0..1001).map(|_| list(vec![])).collect())?;
    assert!(matches!(preview(&path, &stop), Err(reason) if reason.contains("1,000")));
    Ok(())
}
