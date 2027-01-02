//! Read scores, media references or collections from a private copy of a selected client.realm.
//!
//! The native reader supports unencrypted Realm file format 24. It maps file
//! hashes to the local store. Verify containment, file identity and size before
//! opening any referenced asset.
//!
//! ```
//! use osu_lazer::{Error, collections, media, media_and_collections, scores};
//! use std::path::Path;
//! let root = Path::new("unused");
//! assert!(matches!(scores(root, || true), Err(Error::Cancelled)));
//! assert!(matches!(media(root, || true), Err(Error::Cancelled)));
//! assert!(matches!(collections(root, || true), Err(Error::Cancelled)));
//! assert!(matches!(media_and_collections(root, || true), Err(Error::Cancelled)));
//! ```

mod collection;
mod export;
#[cfg(test)]
mod oracle;
mod reader;
mod realm;
mod snapshot;

pub use collection::Collection;
pub use export::{Audio, Map, Media, Replay, Score, Scores, store_file};
pub use realm::mapsets::{
    Difficulty, ImportMap, Manifest, Mapset, MapsetPreview, NamedFile, import_map, manifest,
    manifests, mapset_catalog, mapset_page, mapset_page_matching, mapsets,
};
pub use realm::skins::{SkinInfo, skin_manifest, skin_manifests, skins};
pub use snapshot::revision;
use std::path::Path;

/// Import failures safe for display without revealing source data or paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The source cannot be safely opened.
    #[error("close osu!lazer and select a regular, readable client.realm")]
    Source,
    /// File identity, size or timestamp changed.
    #[error("client.realm changed during import, retry after saving finishes")]
    Changed,
    /// Temporary files could not be created, read or written.
    #[error("cannot use the temporary lazer workspace")]
    Workspace,
    /// The development reference reader cannot be located or started.
    #[error("the reference lazer reader is unavailable")]
    Runtime,
    /// The schema does not contain the required tables or fields.
    #[error("this osu!lazer schema is unsupported")]
    Schema,
    /// The file or reader output is invalid.
    #[error("invalid or unsupported osu!lazer data")]
    Invalid,
    /// A byte, record or work budget was exceeded.
    #[error("the lazer import exceeds the supported size limits")]
    Limit,
    /// The reader exceeded its time budget.
    #[error("the lazer reader timed out")]
    Timeout,
    /// The caller cancelled this import.
    #[error("import cancelled")]
    Cancelled,
}

/// Read non-deleted plays and calculation inputs. Return true to cancel.
///
/// # Errors
/// Returns an [`Error`] for an unsafe or changing source, unsupported schema,
/// invalid data, resource limits, temporary I/O failures or cancellation.
pub fn scores(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Scores, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        realm::game::scores(root, reader::file(scratch)?, cancel)
    })
}

/// Read replay and media references without doing performance calculations.
///
/// # Errors
/// Returns the same [`Error`] variants as [`scores`].
pub fn media(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Media, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        realm::game::media(root, reader::file(scratch)?, cancel)
    })
}

/// Check for a linked replay during a game-managed import. Only call once
/// the corresponding file in the selected store has been verified.
/// # Errors
/// Rejects unstable snapshots and unreadable Realm data.
pub fn import_replay(root: &Path, digest: &str) -> Result<bool, Error> {
    snapshot::observe(root, |file| {
        let media = realm::game::media(root, file, &mut || false)?;
        Ok(media.rows.iter().any(|r| {
            r.path.as_deref().and_then(|s| Path::new(s).file_name())
                == Some(std::ffi::OsStr::new(digest))
        }))
    })
}

/// Read collection memberships without loading score or media tables.
///
/// Returns an empty vector for an empty table.
///
/// # Errors
/// Returns the same [`Error`] variants as [`scores`]. A missing table is a
/// schema error. Malformed hashes reject the whole collection snapshot.
/// Nulls in nullable lists are counted separately in [`Collection::empty_slots`].
pub fn collections(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Vec<Collection>, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        realm::read(reader::file(scratch)?, cancel)
    })
}

/// Media and an independently validated collection result from the same copy.
pub type MediaAndCollections = (Media, Result<Vec<Collection>, Error>);

/// Read media and collections together without copying the source twice.
///
/// # Errors
/// Returns [`media`]'s errors for the whole operation, including cancellation.
/// A collection-specific error is returned alongside the media so that callers
/// can preserve a previous collection index while refreshing media.
pub fn media_and_collections(
    root: &Path,
    cancelled: impl FnMut() -> bool,
) -> Result<MediaAndCollections, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        let media = realm::game::media(root, reader::file(scratch)?, cancel)?;
        let rows = realm::read(reader::file(scratch)?, cancel);
        if matches!(rows, Err(Error::Cancelled)) {
            return Err(Error::Cancelled);
        }
        Ok((media, rows))
    })
}

fn checkpoint(cancelled: &mut impl FnMut() -> bool) -> Result<(), Error> {
    if cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
