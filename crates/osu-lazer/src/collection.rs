//! Shared collection validation for direct reads and chunked Realm JS exports.

use crate::Error;
use std::collections::HashSet;
#[cfg(test)]
use {crate::export::Export, serde::Deserialize, std::path::Path};

pub(crate) const MAX_COLLECTIONS: usize = 50_000;
const MAX_MEMBERS: usize = 2_000_000;
const MAX_NAME: usize = 16 * 1024;
const MAX_NAMES: usize = 16 * 1024 * 1024;

/// A collection from one installation, including references to missing maps.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Collection {
    /// Lowercase UUID in Realm storage order, local to this source.
    pub id: String,
    /// Original display name, which may be empty or repeated.
    pub name: String,
    /// Ordered difficulty MD5s. Duplicates are significant.
    pub hashes: Vec<[u8; 16]>,
    /// Nulls in explicitly nullable lists. These slots are counted against the
    /// membership limit but have no beatmap identity and are omitted from hashes.
    pub empty_slots: usize,
    /// Milliseconds since the Unix epoch. Do not use this as a content revision.
    pub last_modified_ms: i64,
}

#[derive(Default)]
pub(crate) struct Rows {
    rows: Vec<Collection>,
    ids: HashSet<String>,
    names: usize,
    members: usize,
    remaining: usize,
}

impl Rows {
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    #[cfg(test)]
    fn offset(&self) -> Option<usize> {
        self.rows.last().map(|row| row.hashes.len())
    }

    pub(crate) fn begin(
        &mut self,
        id: String,
        name: &str,
        last_modified_ms: i64,
        count: usize,
    ) -> Result<(), Error> {
        if self.rows.len() >= MAX_COLLECTIONS
            || count > MAX_MEMBERS - self.members
            || name.len() > MAX_NAME
            || name.len() > MAX_NAMES - self.names
        {
            return Err(Error::Limit);
        }
        if self.remaining != 0
            || name.contains('\0')
            || id.len() != 36
            || !id.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
            })
            || !(-62_135_596_800_000..=253_402_300_799_999).contains(&last_modified_ms)
            || !self.ids.insert(id.clone())
        {
            return Err(Error::Invalid);
        }
        self.names += name.len();
        self.members += count;
        self.remaining = count;
        self.rows.push(Collection {
            id,
            name: name.to_owned(),
            hashes: Vec::with_capacity(count),
            empty_slots: 0,
            last_modified_ms,
        });
        Ok(())
    }

    pub(crate) fn empty_slot(&mut self) -> Result<(), Error> {
        self.remaining = self.remaining.checked_sub(1).ok_or(Error::Invalid)?;
        self.rows.last_mut().ok_or(Error::Invalid)?.empty_slots += 1;
        Ok(())
    }

    pub(crate) fn member(&mut self, value: &str) -> Result<(), Error> {
        self.remaining = self.remaining.checked_sub(1).ok_or(Error::Invalid)?;
        let digest = osu_source::revision_md5(value).ok_or(Error::Invalid)?;
        self.rows
            .last_mut()
            .ok_or(Error::Invalid)?
            .hashes
            .push(digest);
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<Vec<Collection>, Error> {
        if self.remaining != 0 {
            return Err(Error::Invalid);
        }
        Ok(self.rows)
    }
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct CollectionExport {
    rows: Rows,
    count: Option<usize>,
}

#[cfg(test)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Record<'a> {
    Count(usize),
    Collection {
        id: String,
        name: String,
        modified: i64,
        count: usize,
    },
    Members {
        offset: usize,
        hashes: &'a str,
    },
}

#[cfg(test)]
impl Export for CollectionExport {
    const ARG: &'static str = "--collections";
    const FILE: &'static str = "collections.ndjson";

    fn new(_: u64) -> Self {
        Self::default()
    }

    fn push(&mut self, _: &Path, line: &[u8]) -> Result<(), Error> {
        match serde_json::from_slice(line).map_err(|_| Error::Invalid)? {
            Record::Count(count) if self.count.is_none() => {
                if count > MAX_COLLECTIONS {
                    return Err(Error::Limit);
                }
                self.count = Some(count);
            }
            Record::Collection {
                id,
                name,
                modified,
                count,
            } if self.rows.len() < self.count.unwrap_or(0) => {
                self.rows.begin(id, &name, modified, count)?;
            }
            Record::Members { offset, hashes } => {
                let (values, remainder) = hashes.as_bytes().as_chunks::<32>();
                if self.rows.offset() != Some(offset)
                    || values.is_empty()
                    || values.len() > 4096
                    || !remainder.is_empty()
                {
                    return Err(Error::Invalid);
                }
                for value in values {
                    self.rows
                        .member(str::from_utf8(value).map_err(|_| Error::Invalid)?)?;
                }
            }
            _ => return Err(Error::Invalid),
        }
        Ok(())
    }
}

#[cfg(test)]
impl CollectionExport {
    pub(crate) fn finish(self) -> Result<Vec<Collection>, Error> {
        if self.count != Some(self.rows.len()) {
            return Err(Error::Invalid);
        }
        self.rows.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::decode;

    const ID: &str = "01234567-89ab-4def-89ab-000000000001";

    fn parse(message: &str) -> Result<Vec<Collection>, Error> {
        decode::<CollectionExport>(message.as_bytes(), Path::new(""), &mut || false)?.finish()
    }

    #[test]
    fn only_accepts_complete_ordered_chunks() {
        let row = serde_json::json!({"collection":{"id":ID,"name":"曲","modified":0,"count":2}});
        let first = serde_json::json!({"members":{"offset":0,"hashes":"Ab".repeat(16)}});
        let last = serde_json::json!({"members":{"offset":1,"hashes":"03".repeat(16)}});
        let valid = format!("42\n{{\"count\":1}}\n{row}\n{first}\n{last}\nnull\n");
        assert_eq!(
            parse(&valid).expect("two chunks")[0].hashes,
            [[0xab; 16], [3; 16]]
        );
        assert_eq!(parse("42\n{\"count\":0}\nnull\n"), Ok(vec![]));
        for invalid in [
            "42\nnull\n".into(),
            valid.replace("\"count\":1", "\"count\":2"),
            valid.replace("\"offset\":1", "\"offset\":0"),
            valid.replace(&format!("{last}\n"), ""),
            valid.replace("\"count\":2", "\"count\":1"),
            valid.replace("Ab", "z0"),
            valid.replace(ID, "not a UUID"),
            valid.replace("null\n", ""),
        ] {
            assert_eq!(parse(&invalid), Err(Error::Invalid));
        }
    }

    #[test]
    fn budgets_and_unique_ids_are_checked_before_reserving_a_list() {
        let mut rows = Rows::default();
        assert_eq!(rows.begin(ID.into(), "A\0B", 0, 0), Err(Error::Invalid));
        assert_eq!(rows.begin(ID.into(), "", 0, usize::MAX), Err(Error::Limit));
        assert_eq!(
            rows.begin(ID.into(), &"曲".repeat(MAX_NAME / 3 + 1), 0, 0),
            Err(Error::Limit)
        );
        assert_eq!(parse("42\n{\"count\":50001}\nnull\n"), Err(Error::Limit));
        assert_eq!(rows.begin(ID.into(), "", i64::MAX, 0), Err(Error::Invalid));
        assert_eq!(rows.begin(ID.into(), "", 0, 0), Ok(()));
        assert_eq!(rows.begin(ID.into(), "", 0, 0), Err(Error::Invalid));
    }
}
