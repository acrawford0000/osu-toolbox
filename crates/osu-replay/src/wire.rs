//! Shared binary fields in .osr and stable databases.

use crate::Error;
use osu_scores::{Hits, Ruleset};
use std::borrow::Cow;

/// Total file size including both compressed sections.
pub const MAX_REPLAY_BYTES: usize = 64 << 20;
const TARGET_PRACTICE: u32 = 1 << 23;
const LAZER_EXTENSION: u32 = 30_000_001;

const MAX_STRING_BYTES: usize = 1 << 20;
const MAX_DATETIME_TICKS: u64 = 3_155_378_975_999_999_999; // .NET DateTime.MaxValue

/// Borrow the wire input; account for the parser's decoded strings and collection elements.
pub struct Input<'a> {
    remaining: &'a [u8],
    budget: usize,
}

impl<'a> Input<'a> {
    /// Borrow a file with a fixed size limit.
    ///
    /// # Errors
    /// Rejects an oversized input.
    pub fn new(bytes: &'a [u8], max: usize) -> Result<Self, Error> {
        if bytes.len() > max {
            return Err(Error::Limit);
        }
        Ok(Self {
            remaining: bytes,
            budget: 768 << 20,
        })
    }

    /// Unconsumed bytes.
    pub fn left(&self) -> usize {
        self.remaining.len()
    }

    /// Check that the entire input was consumed.
    ///
    /// # Errors
    /// Rejects trailing bytes.
    pub fn finish(self) -> Result<(), Error> {
        if self.remaining.is_empty() {
            Ok(())
        } else {
            Err(Error::Invalid)
        }
    }

    /// Advance by n bytes and return the borrowed input.
    ///
    /// # Errors
    /// Rejects truncation.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (head, tail) = self.remaining.split_at_checked(n).ok_or(Error::Invalid)?;
        self.remaining = tail;
        Ok(head)
    }

    /// Read a fixed number of bytes.
    ///
    /// # Errors
    /// Rejects truncation.
    pub fn read<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Invalid)
    }

    /// Read one byte.
    ///
    /// # Errors
    /// Rejects truncation.
    pub fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.read::<1>()?[0])
    }

    /// Read a little-endian 32-bit word.
    ///
    /// # Errors
    /// Rejects truncation.
    pub fn word(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.read()?))
    }

    /// Read a length prefix.
    ///
    /// # Errors
    /// Rejects truncation or overflow.
    pub fn length(&mut self) -> Result<usize, Error> {
        usize::try_from(self.word()?).map_err(|_| Error::Limit)
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.budget = self.budget.checked_sub(bytes).ok_or(Error::Limit)?;
        Ok(())
    }

    /// Charge the allocation for a collection of decoded elements.
    ///
    /// # Errors
    /// Rejects truncation, excess counts or allocation, and zero wire width.
    pub fn count<T>(&mut self, max: usize, min_wire_bytes: usize) -> Result<usize, Error> {
        let count = self.length()?;
        if count > max {
            return Err(Error::Limit);
        }
        if count
            > self
                .left()
                .checked_div(min_wire_bytes)
                .ok_or(Error::Invalid)?
        {
            return Err(Error::Invalid);
        }
        self.charge(count.checked_mul(size_of::<T>()).ok_or(Error::Limit)?)?;
        Ok(count)
    }

    /// Read the ruleset.
    ///
    /// # Errors
    /// Rejects truncation and unknown rulesets.
    pub fn mode(&mut self) -> Result<Ruleset, Error> {
        Ruleset::try_from(self.byte()?).map_err(|_| Error::Invalid)
    }

    /// Check a single boolean.
    ///
    /// # Errors
    /// Rejects truncation and values other than zero or one.
    pub fn flag(&mut self) -> Result<(), Error> {
        if self.byte()? > 1 {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    /// Read a .NET timestamp as 100 ns ticks.
    ///
    /// # Errors
    /// Rejects truncation and out-of-range dates.
    pub fn date(&mut self) -> Result<u64, Error> {
        let ticks = u64::from_le_bytes(self.read()?);
        if ticks > MAX_DATETIME_TICKS {
            return Err(Error::Invalid);
        }
        Ok(ticks)
    }

    /// Check and skip a string.
    ///
    /// # Errors
    /// Rejects malformed and oversized strings.
    pub fn string(&mut self) -> Result<(), Error> {
        self.text().map(|_| ())
    }

    /// Read a short identifier, possibly absent.
    ///
    /// # Errors
    /// Rejects malformed strings and identifiers over 128 bytes.
    pub fn hash(&mut self) -> Result<Option<&'a str>, Error> {
        // A group hash can be reused by every score in that group.
        let hash = self.text()?;
        if hash.is_some_and(|s| s.len() > 128) {
            return Err(Error::Limit);
        }
        Ok(hash)
    }

    /// Borrow a BinaryWriter string, preserving the null marker.
    ///
    /// # Errors
    /// Rejects malformed ULEB lengths, invalid UTF-8, truncation and excess allocation.
    pub fn text(&mut self) -> Result<Option<&'a str>, Error> {
        match self.byte()? {
            0 => return Ok(None),
            0x0b => (),
            _ => return Err(Error::Invalid),
        }

        // BinaryWriter uses a nonnegative Int32 byte length. Reject overflow and overlong
        // encodings here: the dependency shifts by seven for every continuation byte.
        let mut len = 0_u32;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.byte()?;
            if (shift == 28 && byte > 7) || (shift > 0 && byte == 0) {
                return Err(Error::Invalid);
            }
            len |= u32::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                let len = usize::try_from(len).map_err(|_| Error::Limit)?;
                if len > MAX_STRING_BYTES {
                    return Err(Error::Limit);
                }
                self.charge(len)?;
                let value = std::str::from_utf8(self.take(len)?).map_err(|_| Error::Invalid)?;
                return Ok(Some(value));
            }
        }
        Err(Error::Invalid)
    }
}

/// Fields shared by standalone replays and scores.db records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Header<'a> {
    /// Recorded ruleset.
    pub mode: Ruleset,
    /// Recording build or score format version.
    pub version: u32,
    /// Unverified map revision identifier.
    pub hash: Option<&'a str>,
    /// Recorded name.
    pub player: Option<&'a str>,
    /// Legacy hit counts.
    pub hits: Hits,
    /// Recorded total.
    pub score: u32,
    /// Maximum achieved combo.
    pub combo: u16,
    /// Legacy mod flags.
    pub mods: u32,
    /// Optional life graph in the original wire representation.
    pub life_graph: Option<&'a str>,
    /// Timestamp measured in 100 ns ticks since year 1.
    pub ticks: u64,
}

impl Header<'_> {
    /// Whether the optional Target Practice field may be present.
    pub fn target_practice(&self) -> bool {
        self.mods & TARGET_PRACTICE != 0
    }
}

impl<'a> Input<'a> {
    fn short(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.read()?))
    }

    /// Read the fixed portion of a score record.
    ///
    /// # Errors
    /// Rejects malformed, truncated or oversized fields and conflicting group hashes.
    pub fn header(&mut self, group: Option<&str>) -> Result<Header<'a>, Error> {
        let mode = self.mode()?;
        let version = self.word()?;
        let hash = self.hash()?;
        if let (Some(group), Some(map)) = (group, hash)
            && !group.eq_ignore_ascii_case(map)
        {
            return Err(Error::Invalid);
        }
        let player = self.text()?;
        self.hash()?; // replay hash
        let hits = Hits {
            n300: self.short()?.into(),
            n100: self.short()?.into(),
            n50: self.short()?.into(),
            n_geki: self.short()?.into(),
            n_katu: self.short()?.into(),
            misses: self.short()?.into(),
        };
        let score = self.word()?;
        let combo = self.short()?;
        self.flag()?;
        let mods = self.word()?;
        let life_graph = self.text()?;
        let ticks = self.date()?;
        Ok(Header {
            mode,
            version,
            hash,
            player,
            hits,
            score,
            combo,
            mods,
            life_graph,
            ticks,
        })
    }

    /// Extend old signed online IDs to eight bytes for osu-db.
    ///
    /// # Errors
    /// Rejects invalid widths and truncation.
    pub fn online_id(&mut self, width: usize) -> Result<[u8; 8], Error> {
        match width {
            0 => Ok([0; 8]),
            4 => Ok(i64::from(i32::from_le_bytes(self.read()?)).to_le_bytes()),
            8 => self.read(),
            _ => Err(Error::Invalid),
        }
    }
}

/// Width of the legacy online ID for a given file version.
pub fn id_width(version: u32) -> usize {
    match version {
        ..20121008 => 0,
        20121008..20140721 => 4,
        _ => 8,
    }
}

/// Both compressed blocks borrowed from the original replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Sections<'a> {
    /// Score information readable without decompression.
    pub header: Header<'a>,
    /// Signed legacy online ID, zero for files without an ID.
    pub legacy_id: i64,
    /// LZMA frame stream.
    pub frames: &'a [u8],
    /// LZMA score details when present.
    pub lazer: Option<&'a [u8]>,
}

struct Envelope<'a> {
    parts: Sections<'a>,
    id_at: usize,
    id_width: usize,
    trailer: &'a [u8],
}

fn envelope(bytes: &[u8]) -> Result<Envelope<'_>, Error> {
    let mut input = Input::new(bytes, MAX_REPLAY_BYTES)?;
    let header = input.header(None)?;
    let payload = input.count::<u8>(MAX_REPLAY_BYTES, 1)?;
    let frames = input.take(payload)?;
    let id_at = bytes.len() - input.left();

    // Current writers can re-export an older score with the full ID field.
    let width = if input.left() == 8 || (header.target_practice() && input.left() == 16) {
        8
    } else {
        id_width(header.version)
    };
    let legacy_id = i64::from_le_bytes(input.online_id(width)?);
    if header.version < LAZER_EXTENSION && header.target_practice() && input.left() == 8 {
        input.take(8)?; // optional Target Practice accuracy
    }
    let trailer = if header.version >= LAZER_EXTENSION {
        input.take(input.left())?
    } else {
        &[]
    };
    input.finish()?;
    Ok(Envelope {
        parts: Sections {
            header,
            legacy_id,
            frames,
            lazer: None,
        },
        id_at,
        id_width: width,
        trailer,
    })
}

/// Validate both length prefixes before passing borrowed compressed data to playback.
///
/// # Errors
/// Rejects invalid, incomplete and oversized envelopes, including malformed extensions.
/// Compressed data is opaque here.
pub fn sections(bytes: &[u8]) -> Result<Sections<'_>, Error> {
    let Envelope {
        mut parts, trailer, ..
    } = envelope(bytes)?;
    if parts.header.version >= LAZER_EXTENSION {
        let mut input = Input::new(trailer, MAX_REPLAY_BYTES)?;
        let length = input
            .count::<u8>(MAX_REPLAY_BYTES, 1)
            .map_err(|_| Error::Extension)?;
        if length > 0 {
            parts.lazer = Some(input.take(length)?);
        }
        input.finish().map_err(|_| Error::Extension)?;
    }
    Ok(parts)
}

/// Normalize only the portion used by the legacy import adapter.
///
/// # Errors
/// Rejects malformed, incomplete and oversized legacy envelopes. Lazer trailers
/// stay opaque so a new extension cannot break a legacy export.
pub fn normalized_legacy(bytes: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    let Envelope {
        parts,
        id_at,
        id_width,
        ..
    } = envelope(bytes)?;
    if id_width == 8 {
        return Ok(Cow::Borrowed(&bytes[..id_at + 8]));
    }

    let mut normalized = Vec::new();
    normalized
        .try_reserve_exact(id_at + 8)
        .map_err(|_| Error::Limit)?;
    normalized.extend_from_slice(&bytes[..id_at]);
    normalized.extend_from_slice(&parts.legacy_id.to_le_bytes());
    Ok(Cow::Owned(normalized))
}
