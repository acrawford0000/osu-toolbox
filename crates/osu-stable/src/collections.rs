//! Checked, single-pass projection of collection.db. The wire format has no
//! collection IDs. Preserve file order, repeated names and repeated members.
use crate::{Error, input::Input};
use std::path::Path;

const MAX_FILE: usize = 128 << 20;
const MAX_COLLECTIONS: usize = 50_000;
const MAX_MEMBERS: usize = 2_000_000;
const MAX_NAME: usize = 16 << 10;
const MAX_NAMES: usize = 16 << 20;

/// An installation's complete collection snapshot.
#[derive(Debug, PartialEq, Eq)]
pub struct CollectionFile {
    /// Database build number as stored by the game.
    pub version: u32,
    /// Entries in original file order, including empty collections.
    pub collections: Vec<Collection>,
}

/// Ordered references to exact difficulties, including uninstalled revisions.
#[derive(Debug, PartialEq, Eq)]
pub struct Collection {
    /// Unmodified display name. A null name is represented as empty.
    pub name: String,
    /// MD5 digests in original order. Repeats remain distinct.
    pub hashes: Vec<[u8; 16]>,
    /// Explicit null entries omitted from the ordered hashes.
    pub empty_slots: usize,
}

/// Read a bounded regular file from an authorized installation.
///
/// # Errors
/// Fails on linked, changing, unreadable, oversized or malformed files.
/// See [`collections_bytes`] for the supported data shape.
pub fn collections(path: &Path) -> Result<CollectionFile, Error> {
    let bytes = osu_media::read_file(path, MAX_FILE).map_err(|e| match e.kind() {
        std::io::ErrorKind::FileTooLarge | std::io::ErrorKind::OutOfMemory => Error::Limit,
        _ => Error::File,
    })?;
    collections_bytes(&bytes)
}

/// Decode a complete collection list without a second owned string per hash.
/// A null member is an empty slot. Every present string must be a valid MD5.
///
/// ```
/// let mut data=20250107_u32.to_le_bytes().to_vec();
/// data.extend_from_slice(&0_u32.to_le_bytes());
/// assert!(osu_stable::collections_bytes(&data)?.collections.is_empty());
/// # Ok::<(),osu_stable::Error>(())
/// ```
///
/// # Errors
/// Fails closed on malformed strings or checksums, incomplete or trailing data
/// and excessive counts. No partial list is returned to overwrite a good index.
pub fn collections_bytes(bytes: &[u8]) -> Result<CollectionFile, Error> {
    let mut input = Input::new(bytes, MAX_FILE)?;
    let version = input.word()?;
    if !(1..=i32::MAX as u32).contains(&version) {
        return Err(Error::Invalid);
    }
    let count = input.count::<Collection>(MAX_COLLECTIONS, 5)?;
    let mut collections = Vec::with_capacity(count);
    let mut names_left = MAX_NAMES;
    let mut members_left = MAX_MEMBERS;
    for _ in 0..count {
        let name = input.text()?.unwrap_or_default();
        if name.len() > MAX_NAME || name.contains('\0') {
            return Err(Error::Invalid);
        }
        names_left = names_left.checked_sub(name.len()).ok_or(Error::Limit)?;
        // A null slot costs one byte. Charge the full declared count, but
        // only reserve space for hashes that could fit in the remaining input.
        let n = input.count::<[u8; 16]>(members_left, 1)?;
        members_left -= n;
        let mut hashes = Vec::with_capacity(n.min(input.left() / 34));
        for _ in 0..n {
            if let Some(hash) = input.hash()? {
                hashes.push(osu_source::revision_md5(hash).ok_or(Error::Invalid)?);
            }
        }
        collections.push(Collection {
            name: name.to_owned(),
            empty_slots: n - hashes.len(),
            hashes,
        });
    }
    input.finish()?;
    Ok(CollectionFile {
        version,
        collections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use osu_db::{CollectionList, collection::Collection as Raw};

    #[test]
    fn round_trips_exact_difficulties_without_requiring_installed_maps()
    -> Result<(), Box<dyn std::error::Error>> {
        let name = Some("練習 🎵".repeat(20));
        let expected = CollectionList {
            version: 20191106,
            collections: vec![
                Raw {
                    name: name.clone(),
                    beatmap_hashes: vec![
                        Some("aB".repeat(16)),
                        Some("AB".repeat(16)),
                        Some("C0".repeat(16)),
                    ],
                },
                Raw {
                    name,
                    beatmap_hashes: vec![],
                },
                Raw {
                    name: None,
                    beatmap_hashes: vec![],
                },
            ],
        };
        let mut buf = Vec::new();
        expected.to_writer(&mut buf)?;
        let parsed = collections_bytes(&buf)?;
        assert_eq!(parsed.version, expected.version);
        assert_eq!(parsed.collections.len(), 3);
        assert_eq!(
            parsed.collections[0].hashes,
            [[0xab; 16], [0xab; 16], [0xc0; 16]]
        );
        assert_eq!(parsed.collections[0].name, parsed.collections[1].name);
        assert!(parsed.collections[1].hashes.is_empty());
        assert!(parsed.collections[2].name.is_empty());
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("collection.db");
        assert!(collections(&file).is_err());
        std::fs::write(&file, &buf)?;
        assert_eq!(collections(&file)?, parsed);
        for len in 0..buf.len() {
            assert!(collections_bytes(&buf[..len]).is_err())
        }
        buf.push(1);
        assert!(collections_bytes(&buf).is_err());
        Ok(())
    }

    #[test]
    fn null_members_keep_order_duplicates_and_empty_lists() -> Result<(), Box<dyn std::error::Error>>
    {
        let hashes = vec![
            None,
            Some("ab".repeat(16)),
            None,
            Some("cd".repeat(16)),
            Some("AB".repeat(16)),
            None,
        ];
        let mut buf = Vec::new();
        CollectionList {
            version: 20250107,
            collections: [hashes, vec![None, None]]
                .map(|beatmap_hashes| Raw {
                    name: Some("Practice".into()),
                    beatmap_hashes,
                })
                .into(),
        }
        .to_writer(&mut buf)?;
        let lists = collections_bytes(&buf)?.collections;
        assert_eq!(lists.len(), 2);
        assert_eq!(lists[0].hashes, [[0xab; 16], [0xcd; 16], [0xab; 16]]);
        assert_eq!(lists[0].empty_slots, 3);
        assert_eq!(lists[1].name, "Practice");
        assert_eq!(lists[1].empty_slots, 2);
        assert!(lists[1].hashes.is_empty());
        assert!(collections_bytes(&buf[..buf.len() - 1]).is_err());
        buf.push(0);
        assert!(collections_bytes(&buf).is_err());
        Ok(())
    }

    #[test]
    fn null_slots_consume_the_total_member_budget() {
        let mut buf = [20250107_u32.to_le_bytes(), 2_u32.to_le_bytes()].concat();
        buf.extend([0, 1, 0, 0, 0, 0]); // First collection has one null.
        buf.push(0);
        buf.extend((MAX_MEMBERS as u32).to_le_bytes());
        // The limit must trigger before checking the truncated second list.
        assert_eq!(collections_bytes(&buf), Err(Error::Limit));
    }

    #[test]
    fn rejects_bad_lengths_hashes_and_counts() {
        let prefix = [20250107_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat();
        for suffix in [
            &[11, 128, 128, 128, 128, 128, 1][..],
            &[11, 1, 255],
            &[0, 255, 255, 255, 255],
            &[3, 0, 0, 0, 0],
            &[0, 1, 0, 0, 0, 11, 0], // present but empty
            &[0, 1, 0, 0, 0, 11, 1, b'a'],
            &[0, 1, 0, 0, 0, 3],
        ] {
            assert!(collections_bytes(&[&prefix[..], suffix].concat()).is_err());
        }
        for bad in [b'z', b'+', 0xff] {
            let mut b = prefix.clone();
            b.extend([0, 1, 0, 0, 0, 11, 32, bad]);
            b.extend([b'0'; 31]);
            assert!(collections_bytes(&b).is_err());
        }
        let mut b = prefix;
        b[4..].fill(255);
        assert_eq!(collections_bytes(&b), Err(Error::Limit));
    }
}
