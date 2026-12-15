//! Client identity at the boundary between a tool and its data sources.
//!
//! Platform adapters supply their own handles. This crate never opens an installation.

/// A choice of client, retaining each adapter's distinct input type.
///
/// # Examples
///
/// ```
/// use osu_source::Source;
///
/// // A tool can handle each input without assuming a shared storage format.
/// fn size(data: Source<&[u8], &str>) -> usize {
///     match data {
///         Source::Stable(bytes) => bytes.len(),
///         Source::Lazer(text) => text.len(),
///     }
/// }
/// assert_eq!(size(Source::Stable(&[0, 1])), 2);
/// assert_eq!(size(Source::Lazer("abc")), 3);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source<S, L> {
    /// An input from osu!stable.
    Stable(S),
    /// An input from osu!lazer.
    Lazer(L),
}

/// Decode the exact difficulty revision used by both collection formats.
/// The checksum identifies a revision. It does not authenticate file contents.
///
/// ```
/// use osu_source::revision_md5;
/// assert_eq!(revision_md5(&"aB".repeat(16)), Some([0xab; 16]));
/// assert_eq!(revision_md5(&"0".repeat(64)), None);
/// assert_eq!(revision_md5(&format!("+{}", "0".repeat(31))), None);
/// ```
#[must_use]
pub fn revision_md5(text: &str) -> Option<[u8; 16]> {
    if text.len() != 32 || text.starts_with('+') {
        return None;
    }
    u128::from_str_radix(text, 16).ok().map(u128::to_be_bytes)
}
