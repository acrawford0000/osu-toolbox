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
