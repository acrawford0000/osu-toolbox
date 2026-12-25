//! Prepare a modern stable score list without reserialising unrelated records.
use crate::{Error, MAX_SCORES_BYTES, scores};
use osu_replay::wire::Input;

/// Construct a replacement database for an exact stable-compatible replay.
/// Returns None for a play already present. Leaves input and disk untouched.
///
/// # Errors
/// Rejects old layouts, conflicting records, modern lazer extensions and invalid input.
pub fn append_replay(database: &[u8], recording: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let sections = crate::replay_sections(recording)?;
    let h = sections.header;
    if h.version >= 30_000_000
        || h.target_practice()
        || sections.frames.is_empty()
        || h.player.is_none_or(str::is_empty)
    {
        return Err(Error::Invalid);
    }
    let hash = h
        .hash
        .filter(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(Error::Invalid)?;
    let mut source = Input::new(recording, crate::MAX_REPLAY_BYTES)?;
    source.header(None)?;
    let before = recording.len() - source.left();
    let mut row = recording[..before].to_vec();
    row.extend_from_slice(&u32::MAX.to_le_bytes());
    row.extend_from_slice(&sections.legacy_id.to_le_bytes());
    let mut input = Input::new(database, MAX_SCORES_BYTES)?;
    let version = input.word()?;
    if !(20140721..30_000_000).contains(&version) {
        return Err(Error::Invalid);
    }
    let groups = input.count::<u8>(500_000, 5)?;
    let mut remaining = 1_000_000;
    let mut point = None;
    let mut duplicate = false;
    for _ in 0..groups {
        let key = input.hash()?;
        let count_at = database.len() - input.left();
        let count = input.count::<u8>(remaining, 52)?;
        remaining -= count;
        let same = key.is_some_and(|k| k.eq_ignore_ascii_case(hash));
        for _ in 0..count {
            let start = database.len() - input.left();
            let record = input.header(key)?;
            if input.word()? != u32::MAX {
                return Err(Error::Invalid);
            }
            let id = i64::from_le_bytes(input.online_id(8)?);
            if same
                && ((record.mode == h.mode && id > 0 && id == sections.legacy_id)
                    || record.ticks == h.ticks)
            {
                // The replay filename uses only map and timestamp. Even a different
                // mode collides there. Never attach frames to a merely similar score.
                if database[start..database.len() - input.left()] != row[..] {
                    return Err(Error::Invalid);
                }
                duplicate = true;
            }
        }
        if same
            && point
                .replace((count_at, count, database.len() - input.left()))
                .is_some()
        {
            return Err(Error::Invalid);
        }
    }
    input.finish()?;
    if duplicate {
        return Ok(None);
    }
    if remaining == 0 {
        return Err(Error::Limit);
    }
    let growth = row.len() + if point.is_some() { 0 } else { 38 };
    let size = database
        .len()
        .checked_add(growth)
        .filter(|n| *n <= MAX_SCORES_BYTES)
        .ok_or(Error::Limit)?;
    if point.is_none() && groups == 500_000 {
        return Err(Error::Limit);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(size).map_err(|_| Error::Limit)?;
    out.extend_from_slice(database);
    if let Some((at, count, end)) = point {
        out[at..at + 4].copy_from_slice(
            &u32::try_from(count + 1)
                .map_err(|_| Error::Limit)?
                .to_le_bytes(),
        );
        out.splice(end..end, row);
    } else {
        out[4..8].copy_from_slice(
            &u32::try_from(groups + 1)
                .map_err(|_| Error::Limit)?
                .to_le_bytes(),
        );
        out.extend_from_slice(&[11, 32]);
        out.extend_from_slice(hash.as_bytes());
        out.extend_from_slice(&1_u32.to_le_bytes());
        out.extend_from_slice(&row);
    }
    let parsed = scores(&out)?;
    if parsed
        .beatmaps
        .iter()
        .map(|m| m.scores.len())
        .sum::<usize>()
        != 1_000_001 - remaining
    {
        return Err(Error::Invalid);
    }
    Ok(Some(out))
}
