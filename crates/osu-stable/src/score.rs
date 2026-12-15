use crate::{Error, MAX_REPLAY_BYTES, MAX_SCORES_BYTES, input::Input};
use osu_db::{Replay, score::BeatmapScores};
use std::borrow::Cow;

const MAX_SCORES: usize = 1_000_000;
const TARGET_PRACTICE: u32 = 1 << 23;
const LAZER_EXTENSION: u32 = 30_000_001;

fn header(input: &mut Input<'_>, group: Option<&str>) -> Result<(u32, bool), Error> {
    input.mode()?;
    let version = input.word()?;
    if let (Some(group), Some(map)) = (group, input.hash()?)
        && !group.eq_ignore_ascii_case(map)
    {
        return Err(Error::Invalid);
    }
    input.string()?; // player name
    input.hash()?; // replay hash
    input.take(18)?; // six hit counts, total score, maximum combo
    input.flag()?;
    let mods = input.word()?;
    input.string()?; // life graph
    input.date()?;
    Ok((version, mods & TARGET_PRACTICE != 0))
}

// LegacyScoreDecoder reads an optional signed online ID. osu-db always wants eight bytes.
fn id_width(version: u32) -> usize {
    match version {
        ..20121008 => 0,
        20121008..20140721 => 4,
        _ => 8,
    }
}

fn online_id(input: &mut Input<'_>, width: usize) -> Result<[u8; 8], Error> {
    match width {
        0 => Ok([0; 8]),
        4 => Ok(i64::from(i32::from_le_bytes(input.read()?)).to_le_bytes()),
        _ => input.read(),
    }
}

pub(super) fn standalone(bytes: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    let mut input = Input::new(bytes, MAX_REPLAY_BYTES)?;
    let (version, target) = header(&mut input, None)?;
    let payload = input.count::<u8>(MAX_REPLAY_BYTES, 1)?;
    input.take(payload)?;
    let id_at = bytes.len() - input.left();

    // Current writers can re-export an older score with the full ID field.
    let width = if input.left() == 8 || (target && input.left() == 16) {
        8
    } else {
        id_width(version)
    };
    let id = online_id(&mut input, width)?;
    if target && input.left() == 8 {
        input.take(8)?; // optional Target Practice accuracy
    }
    if version < LAZER_EXTENSION {
        input.finish()?;
    }
    if width == 8 {
        // Lazer appends a versioned extension after the legacy fields. Leave it opaque.
        return Ok(Cow::Borrowed(&bytes[..id_at + 8]));
    }

    let mut normalized = Vec::new();
    normalized
        .try_reserve_exact(id_at + 8)
        .map_err(|_| Error::Limit)?;
    normalized.extend_from_slice(&bytes[..id_at]);
    normalized.extend_from_slice(&id);
    Ok(Cow::Owned(normalized))
}

pub(super) fn database(bytes: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    let mut input = Input::new(bytes, MAX_SCORES_BYTES)?;
    let version = input.word()?;
    // The container determines ID width, not the build recorded for each play. A current
    // scores.db can contain old plays. Prefer the layout written by osu-db itself.
    let canonical = groups(bytes, 8, false);
    if canonical.is_ok() {
        return canonical;
    }
    let width = id_width(version);
    if width != 8
        && let Ok(legacy) = groups(bytes, width, false)
    {
        return Ok(legacy);
    }
    // Some writers include a trailing double for Target Practice. Try that layout only if
    // ordinary framing didn't fit. Any fallback must independently validate the entire file.
    groups(bytes, width, true).or(canonical)
}

fn groups(bytes: &[u8], width: usize, target_field: bool) -> Result<Cow<'_, [u8]>, Error> {
    let mut input = Input::new(bytes, MAX_SCORES_BYTES)?;
    input.word()?;
    let mut available = MAX_SCORES;
    let mut copied = 0;
    let mut normalized = Vec::new();
    for _ in 0..input.count::<BeatmapScores>(500_000, 5)? {
        let group = input.hash()?;
        let count = input.count::<Replay>(available, 44 + width)?;
        available -= count;
        for _ in 0..count {
            let (_, target) = header(&mut input, group)?;
            if input.word()? != u32::MAX {
                return Err(Error::Invalid); // embedded records have no compressed frames
            }
            let id_at = bytes.len() - input.left();
            let id = online_id(&mut input, width)?;
            let extra = target && target_field;
            if extra {
                input.take(8)?;
            }
            if width != 8 || extra {
                if normalized.is_empty() {
                    // Maximum expansion is one ID per score; never allocate from a wire count.
                    let possible = MAX_SCORES.min(bytes.len() / (44 + width));
                    normalized
                        .try_reserve_exact(bytes.len() + possible * (8 - width))
                        .map_err(|_| Error::Limit)?;
                }
                normalized.extend_from_slice(&bytes[copied..id_at]);
                normalized.extend_from_slice(&id);
                copied = bytes.len() - input.left();
            }
        }
    }
    input.finish()?;
    if normalized.is_empty() {
        Ok(Cow::Borrowed(bytes))
    } else {
        normalized.extend_from_slice(&bytes[copied..]);
        Ok(Cow::Owned(normalized))
    }
}
