//! Checked, read-only input for osu!stable. See the crate README for accepted versions and limits.
//!
//! `osu-db` constructs the returned domain values. A complete pass over the borrowed wire format
//! checks every allocation-driving field before the dependency sees a single record.
//!
//! ```
//! let mut bytes = 20250107_u32.to_le_bytes().to_vec();
//! bytes.extend_from_slice(&0_u32.to_le_bytes());
//! assert!(osu_stable::scores(&bytes)?.beatmaps.is_empty());
//! # Ok::<(), osu_stable::Error>(())
//! ```

mod append;
pub use append::append_replay;
mod catalog;
mod collections;
pub use collections::{Collection, CollectionFile, collections, collections_bytes};
use osu_replay::wire as input;
mod score;

pub use osu_db::{Listing, Replay, ScoreList};
use std::path::Path;

/// Maximum size of a complete `scores.db` input, in bytes.
pub const MAX_SCORES_BYTES: usize = 256 << 20;
/// Maximum size of a complete `osu!.db` input, in bytes.
pub const MAX_CATALOG_BYTES: usize = 512 << 20;
/// Maximum size of a complete standalone replay, in bytes.
pub use osu_replay::MAX_REPLAY_BYTES;

/// A failure that does not disclose a local filename or score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Unsupported or malformed record.
    #[error("Invalid or unsupported osu!stable file.")]
    Invalid,
    /// Input or declared allocation is too large.
    #[error("This file exceeds the osu!stable import limits.")]
    Limit,
    /// An inaccessible, linked or changing file.
    #[error("Close osu!stable and select a readable, regular file.")]
    File,
}

/// Decode a complete `scores.db` file, including embedded results without frame data.
///
/// # Errors
/// Rejects malformed, incomplete or oversized inputs.
pub fn scores(bytes: &[u8]) -> Result<ScoreList, Error> {
    let checked = score::database(bytes)?;
    ScoreList::from_bytes(&checked).map_err(|_| Error::Invalid)
}

/// Read `osu!.db` from a selected local file.
///
/// # Errors
/// Rejects files that cannot be read safely, or fail [`catalog_bytes`].
pub fn catalog(path: &Path) -> Result<Listing, Error> {
    let bytes = osu_media::read_file(path, MAX_CATALOG_BYTES).map_err(|err| match err.kind() {
        std::io::ErrorKind::FileTooLarge | std::io::ErrorKind::OutOfMemory => Error::Limit,
        _ => Error::File,
    })?;
    catalog_bytes(&bytes)
}

/// Decode a complete `osu!.db` from memory. Paths in the returned metadata remain untrusted.
///
/// # Errors
/// Rejects malformed, incomplete or oversized inputs.
pub fn catalog_bytes(bytes: &[u8]) -> Result<Listing, Error> {
    catalog::check(bytes)?;
    Listing::from_bytes(bytes).map_err(|_| Error::Invalid)
}

/// Decode a standalone `.osr` header and opaque frame data without LZMA decompression.
/// Retain the original bytes for export. Model serialization omits extension fields.
///
/// # Errors
/// Rejects malformed, incomplete or oversized envelopes. Does not verify frame contents.
pub fn replay(bytes: &[u8]) -> Result<Replay, Error> {
    let checked = osu_replay::wire::normalized_legacy(bytes)?;
    Replay::from_bytes(&checked).map_err(|_| Error::Invalid)
}

impl From<osu_replay::Error> for Error {
    fn from(error: osu_replay::Error) -> Self {
        match error {
            osu_replay::Error::Limit => Self::Limit,
            _ => Self::Invalid,
        }
    }
}

/// Borrow both compressed payloads before legacy normalization.
///
/// # Errors
/// Rejects oversized and malformed envelopes, including incomplete lazer trailers.
pub fn replay_sections(bytes: &[u8]) -> Result<osu_replay::Sections<'_>, Error> {
    osu_replay::sections(bytes).map_err(Into::into)
}
