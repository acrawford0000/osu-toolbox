//! Table transitions and native file boundaries for synthetic osu!.db listings.
use osu_stable::{Error, MAX_CATALOG_BYTES, catalog, catalog_bytes};
use std::fs;

fn listing(version: u32) -> Vec<u8> {
    let mut bytes = version.to_le_bytes().to_vec();
    bytes.extend([0; 14]); // folders, account, date and player
    bytes.extend(1_u32.to_le_bytes());
    let mut map = vec![0; 9 + 1 + 6 + 8]; // strings, status, counts and date
    if version < 20140609 {
        map.extend([4; 4]);
        map.extend(1.4_f64.to_le_bytes());
    } else {
        for _ in 0..4 {
            map.extend(4_f32.to_le_bytes());
        }
        map.extend(1.4_f64.to_le_bytes());
        map.extend(1_u32.to_le_bytes());
        map.push(8); // integer mods
        map.extend(64_u32.to_le_bytes());
        if version < 20250107 {
            map.push(0x0d);
            map.extend(5.5_f64.to_le_bytes());
        } else {
            map.push(0x0c);
            map.extend(5.5_f32.to_le_bytes());
        }
        map.extend([0; 12]); // other rulesets
    }
    map.extend([0; 12]); // durations
    map.extend(1_u32.to_le_bytes());
    map.extend(120_f64.to_le_bytes());
    map.extend((-1_f64).to_le_bytes());
    map.push(1);
    map.extend([0; 12]); // IDs
    map.extend([9; 4]); // grades
    map.extend([0; 6]); // local offset and stack leniency
    map.push(2); // catch
    map.extend([0; 2 + 2 + 1 + 1 + 8 + 1]); // source, tags, offset, font, unplayed, date, osz2
    map.extend([11, 3]);
    map.extend("花".bytes());
    map.extend([0; 8 + 5]); // date and settings
    if version < 20140609 {
        map.extend([0; 2]);
    }
    map.extend([0; 5]);
    if version < 20191106 {
        bytes.extend(u32::try_from(map.len()).expect("small map").to_le_bytes());
    }
    bytes.extend(map);
    bytes.extend(1_u32.to_le_bytes());
    bytes
}

#[test]
fn supports_entry_sizes_difficulty_and_star_rating_transitions() -> Result<(), Error> {
    for version in [20140608, 20140609, 20191105, 20191106, 20250106, 20250107] {
        let bytes = listing(version);
        let data = catalog_bytes(&bytes)?;
        let map = &data.beatmaps[0];
        assert_eq!(map.folder_name.as_deref(), Some("花"));
        assert_eq!(map.mode.raw(), 2);
        assert_eq!(map.timing_points[0].offset, -1.0);
        assert_eq!(map.approach_rate, 4.0);
        if version < 20140609 {
            assert!(map.std_ratings.is_empty());
        } else {
            assert_eq!(map.std_ratings[0].1, 5.5);
        }
        let mut encoded = Vec::new();
        data.to_writer(&mut encoded).expect("round trip");
        assert_eq!(encoded, bytes, "version {version}");
    }
    Ok(())
}

#[test]
fn rejects_inconsistent_entry_lengths_and_malformed_lists() {
    let mut legacy = listing(20191105);
    legacy[22] -= 1;
    assert_eq!(catalog_bytes(&legacy), Err(Error::Invalid));
    let mut bytes = listing(20250107);
    for cut in 0..bytes.len() {
        assert!(catalog_bytes(&bytes[..cut]).is_err(), "cut {cut}");
    }
    for field in [18, 70, 108] {
        // map, star and timing counts
        let mut invalid = bytes.clone();
        invalid[field..field + 4].fill(0xff);
        assert_eq!(catalog_bytes(&invalid), Err(Error::Limit));
    }
    bytes.push(0);
    assert_eq!(catalog_bytes(&bytes), Err(Error::Invalid));
}

#[test]
fn selected_file_is_read_only_bounded_and_unlinked() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("osu!.db");
    let bytes = listing(20250107);
    fs::write(&path, &bytes)?;
    assert_eq!(catalog(&path)?, catalog_bytes(&bytes)?);
    assert_eq!(fs::read(&path)?, bytes);
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    assert_eq!(catalog(dir.path()), Err(Error::File));
    let alias = dir.path().join("copy");
    fs::hard_link(&path, &alias)?;
    assert_eq!(catalog(&alias), Err(Error::File));
    fs::remove_file(alias)?;
    fs::File::create(&path)?.set_len(u64::try_from(MAX_CATALOG_BYTES)? + 1)?;
    assert_eq!(catalog(&path), Err(Error::Limit));
    Ok(())
}
