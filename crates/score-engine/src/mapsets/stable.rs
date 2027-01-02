//! Cache one level of Songs, including folders we haven't opened yet. A
//! non-null child timestamp means there was a saved difficulty at that time.
//! The database never supplies a map filename or an absolute path to read.

use super::{
    Error, GameSource, MAX_ENTRIES, catalog::Lookup, checkpoint, songs, stable_folders, stamp,
    title,
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

type Folder = (String, Option<i64>);
type StablePage = (Vec<(String, PathBuf)>, usize);

#[derive(Default)]
struct Folders {
    current: bool,
    known: HashMap<String, Option<i64>>,
}

fn revision(root: &Path) -> Result<Vec<u8>, Error> {
    let (size, modified) = stamp(root)?;
    // The same stable grant can switch between custom Songs directories.
    let mut bytes = Sha256::digest(root.as_os_str().as_encoded_bytes()).to_vec();
    bytes.extend(size.to_le_bytes());
    bytes.extend(
        modified
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Changed)?
            .as_nanos()
            .to_le_bytes(),
    );
    Ok(bytes)
}

fn first_map(
    path: &Path,
    entries: &mut usize,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Option<OsString>, Error> {
    if !osu_media::pinned_directory(path) {
        return Ok(None);
    }
    let Ok(contents) = fs::read_dir(path) else {
        return Ok(None);
    };
    for item in contents {
        checkpoint(cancel)?;
        *entries += 1;
        if *entries > 2_000_000 {
            return Err(Error::Limit);
        }
        let Ok(file) = item else { continue };
        let name = file.file_name();
        if Path::new(&name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("osu"))
            && file.file_type().is_ok_and(|t| t.is_file())
        {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

impl Lookup<'_> {
    fn read_stable(
        &self,
        db: &mut Connection,
        revision: &[u8],
        cancel: &mut impl FnMut() -> bool,
    ) -> rusqlite::Result<Option<Folders>> {
        let tx = db.transaction()?;
        let previous: Option<Vec<u8>> = tx
            .query_row(
                "SELECT revision FROM catalog_sets_sources WHERE installation=?1
             AND length(revision)=?2 AND total BETWEEN 0 AND ?3
             AND total=(SELECT count(*) FROM catalog_sets_stable WHERE installation=?1)",
                params![self.installation, revision.len() as i64, MAX_ENTRIES as i64],
                |row| row.get(0),
            )
            .optional()?;
        let Some(previous) = previous.filter(|old| old.get(..32) == revision.get(..32)) else {
            return Ok(Some(Folders::default()));
        };
        // After a rename, addition or removal reuse unaffected child stamps.
        let current = previous == revision;
        let query = if current { self.query.as_str() } else { "" };
        let mut stmt = tx.prepare(
            "SELECT folder,modified,instr(folded,?2) FROM catalog_sets_stable
             WHERE installation=?1",
        )?;
        let mut rows = stmt.query(params![self.installation, query])?;
        let mut known = HashMap::new();
        let mut remaining = 64_usize << 20;
        let mut scanned = 0_usize;
        while let Some(row) = rows.next()? {
            if scanned.is_multiple_of(64) && cancel() {
                return Ok(None);
            }
            scanned += 1;
            let name = row.get_ref(0)?.as_str()?;
            if !query.is_empty()
                && !row.get::<_, bool>(2)?
                && !super::catalog::alias_matches(name, query)
            {
                continue;
            }
            if name.len() > 1024
                || name.contains('\0')
                || Path::new(name).file_name() != Some(OsStr::new(name))
                || (cfg!(windows) && name.contains(':'))
                || remaining < name.len() + 64
            {
                return Ok(Some(Folders::default()));
            }
            remaining -= name.len() + 64;
            known.insert(name.to_owned(), row.get(1)?);
        }
        Ok(Some(Folders { current, known }))
    }

    fn store_stable(
        &self,
        db: &mut Connection,
        revision: &[u8],
        reset: bool,
        changes: &[Folder],
        cancel: &mut impl FnMut() -> bool,
    ) -> rusqlite::Result<bool> {
        let tx = db.transaction()?;
        if reset {
            tx.execute("DELETE FROM catalog_sets_stable WHERE installation=?1", [self.installation])?;
            self.record(&tx, revision, changes.len())?;
        } else if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM catalog_sets_sources WHERE installation=?1 AND revision=?2)",
            params![self.installation, revision], |row| row.get::<_, bool>(0),
        )? {
            // Another app published a different generation since the read.
            return Ok(true);
        }
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO catalog_sets_stable(installation,folder,folded,modified)
                 VALUES(?1,?2,?3,?4)",
            )?;
            for (folder, modified) in changes {
                if cancel() {
                    return Ok(false);
                }
                stmt.execute(params![
                    self.installation,
                    folder,
                    folder.to_lowercase(),
                    modified
                ])?;
            }
        }
        if cancel() {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }

    pub(super) fn stable(
        &self,
        grant: &GameSource,
        mut db: Option<&mut Connection>,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<StablePage, Error> {
        let root = songs(grant)?;
        let before = revision(&root)?;
        let folders = match db
            .as_deref_mut()
            .map(|db| self.read_stable(db, &before, cancel))
        {
            Some(Ok(Some(rows))) => rows,
            Some(Ok(None)) => return Err(Error::Cancelled),
            Some(Err(_)) | None => Folders::default(),
        };
        let mut entries = 0;
        let mut matches = Vec::new();
        let mut changes = Vec::new();
        let mut budget = 64_usize << 20;
        let mut publication_budget = db.is_some().then_some(64_usize << 20);
        if folders.current && !self.query.is_empty() && folders.known.len() <= 100 {
            // Narrow searches need no walk of Songs. Recheck every matched
            // folder, including previously empty or unpublished sets.
            for name in folders.known.keys() {
                checkpoint(cancel)?;
                let path = root.join(name);
                if self.matches(name)
                    && let Some(map) = first_map(&path, &mut entries, cancel)?
                {
                    matches.push((title(name), path, Some(map)));
                }
            }
        } else {
            // Windows returns each child's mtime with the directory listing.
            // Only new or changed matches require a walk inside the folder.
            stable_folders(&root, cancel, |entry, name, cancel| {
                let previous = folders.known.get(name).copied().flatten();
                let mut modified = previous;
                if self.matches(name) {
                    let current = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .and_then(|d| i64::try_from(d.as_nanos()).ok());
                    let path = entry.path();
                    let unchanged = current.is_some() && previous == current;
                    let map = if unchanged {
                        None
                    } else {
                        first_map(&path, &mut entries, cancel)?
                    };
                    if unchanged || map.is_some() {
                        modified = current;
                        let label = title(name);
                        let size = path.as_os_str().len() + map.as_deref().map_or(0, OsStr::len);
                        budget = budget
                            .checked_sub(label.len() + size + 64)
                            .ok_or(Error::Limit)?;
                        matches.push((label, path, map));
                    } else {
                        modified = None;
                    }
                }
                if let Some(remaining) = publication_budget
                    && (!folders.current || previous != modified)
                {
                    // A very large name index can still serve a narrow direct
                    // search. Never publish a truncated folder list.
                    publication_budget = remaining.checked_sub(name.len() + 64);
                    if publication_budget.is_some() {
                        changes.push((name.to_owned(), modified));
                    }
                }
                Ok(false)
            })?;
        }
        matches.sort_unstable();
        let mut total = matches.len();
        let mut page = Vec::with_capacity(self.limit);
        for (label, path, map) in matches.into_iter().skip(self.offset) {
            checkpoint(cancel)?;
            let map = match map {
                Some(map) => Some(map),
                None => first_map(&path, &mut entries, cancel)?,
            };
            if let Some(map) = map {
                page.push((label, path.join(map)));
                if page.len() == self.limit {
                    break;
                }
            } else {
                total -= 1;
            }
        }
        if !osu_media::pinned_directory(&root) || revision(&root)? != before {
            return Err(Error::Changed);
        }
        // Keep the live page on storage failure. Cancellation rolls back the
        // whole projection and must still reach the caller.
        if let Some(db) = db
            && publication_budget.is_some()
            && (!folders.current || !changes.is_empty())
            && matches!(
                self.store_stable(db, &before, !folders.current, &changes, cancel),
                Ok(false)
            )
        {
            return Err(Error::Cancelled);
        }
        Ok((page, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_the_songs_root_invalidates_even_an_empty_catalog()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut db = Connection::open_in_memory()?;
        crate::mapsets::catalog::schema(&db)?;
        let first = tempfile::tempdir()?;
        let second = tempfile::tempdir()?;
        let before = revision(first.path())?;
        let after = revision(second.path())?;
        let lookup = Lookup {
            installation: "same-root",
            query: String::new(),
            offset: 0,
            limit: 40,
        };
        assert!(lookup.store_stable(&mut db, &before, true, &[], &mut || false)?);
        assert!(!lookup.store_stable(&mut db, &after, true, &[], &mut || true)?);
        assert!(
            lookup
                .read_stable(&mut db, &before, &mut || false)?
                .is_some_and(|s| s.current)
        );
        assert!(
            !lookup
                .read_stable(&mut db, &after, &mut || false)?
                .is_some_and(|s| s.current)
        );
        crate::mapsets::forget(&db, lookup.installation)?;
        assert!(
            !lookup
                .read_stable(&mut db, &before, &mut || false)?
                .is_some_and(|s| s.current)
        );
        Ok(())
    }
}
