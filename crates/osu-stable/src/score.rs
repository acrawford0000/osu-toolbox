use crate::{Error, MAX_SCORES_BYTES, input::Input};
use osu_db::{Replay, score::BeatmapScores};
use osu_replay::wire::id_width;
use std::borrow::Cow;

const MAX_SCORES: usize = 1_000_000;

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
            let target = input.header(group)?.target_practice();
            if input.word()? != u32::MAX {
                return Err(Error::Invalid); // embedded records have no compressed frames
            }
            let id_at = bytes.len() - input.left();
            let id = input.online_id(width)?;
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
