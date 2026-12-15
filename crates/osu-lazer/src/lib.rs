//! Read scores or replay references from a private copy of a selected client.realm.
//!
//! The native helper never receives the selected directory. Rust maps its file
//! hashes to the local store. Paths are references, so consumers must still
//! verify containment, file identity and size when opening an asset.
//!
//! ```
//! use osu_lazer::{Error, media, scores};
//! use std::path::Path;
//! let root = Path::new("unused");
//! assert!(matches!(scores(root, || true), Err(Error::Cancelled)));
//! assert!(matches!(media(root, || true), Err(Error::Cancelled)));
//! ```

mod export;
mod reader;
mod snapshot;

pub use export::{Audio, Map, Media, Replay, Score, Scores, store_file};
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
    /// The trusted helper cannot be located or started.
    #[error("the lazer reader is unavailable, install runtime/lazer beside the executable")]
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
/// Returns an [`Error`] for an unsafe or changing source, missing runtime,
/// invalid data, resource limits, temporary I/O failures or cancellation.
pub fn scores(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Scores, Error> {
    reader::read(root, cancelled)
}

/// Read replay and media references without doing performance calculations.
///
/// # Errors
/// Returns the same [`Error`] variants as [`scores`].
pub fn media(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Media, Error> {
    reader::read(root, cancelled)
}

fn checkpoint(cancelled: &mut impl FnMut() -> bool) -> Result<(), Error> {
    if cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
