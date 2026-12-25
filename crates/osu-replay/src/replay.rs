//! Playback projection, retaining original mod settings and unknown lazer fields.

use crate::{Error, frames, sections};
use chrono::{DateTime, SecondsFormat};
use osu_scores::{Hits, Ruleset};
use serde::Serialize;
use serde_json::Value;

/// Recorded totals and inputs on the unscaled chart clock.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Replay {
    /// Lowercase MD5 of the exact beatmap revision.
    pub hash: String,
    /// Recorded player name.
    pub player: String,
    /// Effective ruleset, including conversions.
    pub mode: u8,
    /// Raw legacy mod flags.
    pub mods: u32,
    /// Constant speed multiplier. Variable-rate settings remain in the extension.
    pub rate: f64,
    /// Percentage if recorded or computable from the stable hit counts.
    pub accuracy: Option<f64>,
    /// Legacy counts preserved independently of the lazer statistics.
    pub hits: Hits,
    /// Miss count from the score summary.
    pub misses: u32,
    /// Highest achieved combo.
    pub combo: u32,
    /// Recorded total score.
    pub score: u64,
    /// UTC timestamp in RFC 3339.
    pub date: String,
    /// Recording build or score format version.
    pub version: u32,
    /// Positive online ID as lossless decimal text, preferring lazer.
    pub online_id: Option<String>,
    /// Optional positive legacy online ID.
    pub legacy_id: Option<String>,
    /// Terminal random seed, never interpreted as a frame.
    pub seed: Option<i64>,
    /// Validated, bounded JSON including original mods, statistics and pauses.
    pub lazer: Option<Value>,
    /// Original life graph as (chart milliseconds, health in 0..=1) pairs.
    /// Older exports and malformed graphs may omit these optional samples.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_graph: Option<Vec<(f64, f32)>>,
    /// Estimated time corrections in microseconds for lazer catch scoring only.
    /// Aligned with frames. Zero preserves the exported millisecond.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catch_offsets: Option<Vec<i16>>,
    /// Estimated lazer input rounding errors in microseconds by frame index.
    /// For grading only. Frame order and inspection times remain exact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_offsets: Option<Vec<i16>>,
    /// Ordered tuples of chart milliseconds, x, y and raw button bits.
    /// Mania encodes lane bits in x. Equal timestamps retain their source order.
    pub frames: Vec<(f64, f32, f32, u32)>,
}

impl Replay {
    /// Numeric account recorded in lazer's replay details, when present.
    /// Legacy replays and guest accounts may not identify an account.
    pub fn recorded_player_id(&self) -> Option<u64> {
        self.lazer.as_ref().and_then(recorded_player_id)
    }
}

fn recorded_player_id(details: &Value) -> Option<u64> {
    // LegacyReplaySoloScoreInfo stores a signed 32-bit user_id. Its online_id
    // identifies the score and must never be substituted for the player.
    let id = details.get("user_id")?.as_u64()?;
    (2..=i32::MAX as u64).contains(&id).then_some(id)
}

#[cfg(test)]
#[test]
fn only_a_valid_lazer_user_id_identifies_the_player() {
    use serde_json::json;
    assert_eq!(
        recorded_player_id(&json!({"user_id": 42, "online_id": 99})),
        Some(42)
    );
    assert_eq!(recorded_player_id(&json!({"online_id": 99})), None);
    for invalid in [
        json!(-1),
        json!(0),
        json!(1),
        json!("42"),
        json!(42.5),
        json!(2_147_483_648_u64),
    ] {
        assert_eq!(recorded_player_id(&json!({"user_id": invalid})), None);
    }
}

/// Decode the score and both compressed sections of one replay.
///
/// # Examples
/// ```
/// # fn first_input(bytes: &[u8]) -> Result<(), osu_replay::Error> {
/// let play = osu_replay::decode(bytes)?;
/// assert!(play.frames.windows(2).all(|pair| pair[0].0 <= pair[1].0));
/// # Ok(())
/// # }
/// ```
///
/// # Errors
/// Rejects unidentifiable revisions, invalid envelopes, empty or malformed
/// frame streams, corrupt extensions and excessive input or decompression.
pub fn decode(bytes: &[u8]) -> Result<Replay, Error> {
    decode_with_cancel(bytes, || false)
}

/// Decode with a cancellation check between decompressed chunks.
///
/// # Errors
/// Fails like [`decode`] and returns [`Error::Cancelled`] for superseded work.
pub fn decode_with_cancel(bytes: &[u8], cancelled: impl Fn() -> bool) -> Result<Replay, Error> {
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let parts = sections(bytes)?;
    let header = parts.header;
    if header.version == 0 || header.version > i32::MAX as u32 {
        return Err(Error::Invalid);
    }
    let hash = header
        .hash
        .filter(|s| osu_source::revision_md5(s).is_some())
        .ok_or(Error::Checksum)?;
    let player = header.player.unwrap_or_default();
    if player.len() > 1024 || player.contains('\0') {
        return Err(Error::Invalid);
    }
    let lazer = parts
        .lazer
        .map(|data| {
            let bytes = frames::details(data, &cancelled)?;
            extension(&bytes)
        })
        .transpose()?;
    let rate = fixed_rate(
        header.mods,
        lazer.as_ref().and_then(|json| json.get("mods")),
    )?;
    let legacy_id = (parts.legacy_id > 0).then(|| parts.legacy_id.to_string());
    let online_id = lazer
        .as_ref()
        .and_then(|json| json.get("online_id")?.as_i64())
        .filter(|id| *id > 0)
        .map(|id| id.to_string())
        .or_else(|| legacy_id.clone());
    let accuracy = if header.version < 30_000_000 {
        header.hits.stable_accuracy(header.mode)
    } else {
        lazer
            .as_ref()
            .and_then(|json| json.get("accuracy")?.as_f64())
            .filter(|a| (0.0..=1.0).contains(a))
            .map(|a| a * 100.0)
    };
    // DateTime.MaxValue fits i64 ticks. Split before scaling to avoid overflowing nanoseconds.
    let seconds =
        i64::try_from(header.ticks / 10_000_000).map_err(|_| Error::Invalid)? - 62_135_596_800;
    let nanos = (header.ticks % 10_000_000) as u32 * 100;
    let date = DateTime::from_timestamp(seconds, nanos)
        .ok_or(Error::Invalid)?
        .to_rfc3339_opts(SecondsFormat::AutoSi, true);
    let recording = frames::read(parts.frames, header.mode == Ruleset::Mania, &cancelled)?;
    Ok(Replay {
        hash: hash.to_ascii_lowercase(),
        player: player.to_owned(),
        mode: header.mode.into(),
        mods: header.mods,
        rate: rate.unwrap_or(1.0),
        accuracy,
        hits: header.hits,
        misses: header.hits.misses,
        combo: header.combo.into(),
        score: header.score.into(),
        date,
        version: header.version,
        online_id,
        legacy_id,
        seed: recording.seed,
        lazer,
        life_graph: header.life_graph.and_then(life_graph),
        catch_offsets: if header.mode == Ruleset::Catch
            && header.version >= 30_000_000
            && rate.is_some()
        {
            frames::catch_offsets(&recording.frames, &cancelled)?
        } else {
            None
        },
        input_offsets: match rate {
            Some(speed) if header.version >= 30_000_000 && header.mode != Ruleset::Catch => {
                frames::input_offsets(&recording.frames, header.mode, speed, &cancelled)?
            }
            _ => None,
        },
        frames: recording.frames,
    })
}

fn life_graph(graph: &str) -> Option<Vec<(f64, f32)>> {
    const MAX_POINTS: usize = 20_000;
    let mut points: Vec<(f64, f32)> = Vec::new();
    for point in graph
        .split(',')
        .map(str::trim)
        .filter(|point| !point.is_empty())
    {
        if points.len() == MAX_POINTS {
            return None;
        }
        let (time, health) = point.split_once('|')?;
        let time = time.trim().parse::<f64>().ok()?;
        let health = health.trim().parse::<f32>().ok()?;
        if !(-21_600_000.0..=21_600_000.0).contains(&time)
            || !(0.0..=1.0).contains(&health)
            || points.last().is_some_and(|previous| previous.0 > time)
        {
            return None;
        }
        points.push((time, health));
    }
    (!points.is_empty()).then_some(points)
}

fn extension(bytes: &[u8]) -> Result<Value, Error> {
    // Bound the number of variable-sized JSON allocations before deserializing.
    // The default serde_json recursion limit also applies.
    let mut tokens = 0;
    let mut depth = 0_usize;
    let mut quoted = false;
    let mut escaped = false;
    for &byte in bytes {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            _ if quoted => (),
            b'[' | b'{' => {
                depth += 1;
                tokens += 1;
            }
            b']' | b'}' => depth = depth.checked_sub(1).ok_or(Error::Extension)?,
            b',' | b':' => tokens += 1,
            _ => (),
        }
        if depth > 16 || tokens > 16384 {
            return Err(Error::Limit);
        }
    }
    let json: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| Error::Extension)?;
    if !json.is_object() {
        return Err(Error::Extension);
    }
    for key in ["statistics", "maximum_statistics"] {
        if let Some(value) = json.get(key) {
            let stats = value.as_object().ok_or(Error::Extension)?;
            if stats.len() > 256
                || stats
                    .values()
                    .any(|n| n.as_u64().is_none_or(|v| v > i32::MAX as u64))
            {
                return Err(Error::Extension);
            }
        }
    }
    if let Some(value) = json.get("pauses") {
        let pauses = value.as_array().ok_or(Error::Extension)?;
        if pauses.len() > 4096
            || pauses
                .iter()
                .any(|n| n.as_i64().is_none_or(|v| v.unsigned_abs() > 21_600_000))
        {
            return Err(Error::Extension);
        }
    }
    Ok(json)
}

/// Resolve a recording's fixed clock multiplier without decoding frames.
///
/// Pass the lazer mod array when known. Variable-speed mods return `None`.
///
/// # Examples
/// ```
/// # fn main() -> Result<(), osu_replay::Error> {
/// let mods = serde_json::json!([{"acronym":"DT","settings":{"speed_change":1.2}}]);
/// assert_eq!(osu_replay::fixed_rate(64, Some(&mods))?, Some(1.2));
/// assert_eq!(osu_replay::fixed_rate(64, None)?, Some(1.5));
/// # Ok(()) }
/// ```
///
/// # Errors
/// Returns [`Error::Extension`] for malformed settings or duplicate fixed rates,
/// and [`Error::Limit`] for an oversized mod list.
pub fn fixed_rate(bits: u32, mods: Option<&Value>) -> Result<Option<f64>, Error> {
    // A recorded lazer list replaces all legacy mods, including when empty.
    let Some(mods) = mods else {
        return Ok(Some(if bits & ((1 << 6) | (1 << 9)) != 0 {
            1.5
        } else if bits & (1 << 8) != 0 {
            0.75
        } else {
            1.0
        }));
    };
    let mods = mods.as_array().ok_or(Error::Extension)?;
    if mods.len() > 64 {
        return Err(Error::Limit);
    }
    let mut rate = None;
    let mut variable = false;
    for item in mods {
        let acronym = item
            .get("acronym")
            .and_then(Value::as_str)
            .ok_or(Error::Extension)?;
        if acronym.is_empty()
            || acronym.len() > 32
            || item
                .get("settings")
                .is_some_and(|v| !v.is_object() && !v.is_null())
        {
            return Err(Error::Extension);
        }
        let default = match acronym {
            "DT" | "NC" => 1.5,
            "HT" | "DC" => 0.75,
            "WU" | "WD" | "AS" => {
                variable = true;
                continue;
            }
            _ => continue,
        };
        let speed = match item.get("settings").and_then(|s| s.get("speed_change")) {
            None | Some(Value::Null) => default,
            Some(value) => value.as_f64().ok_or(Error::Extension)?,
        };
        if !(0.1..=4.0).contains(&speed) || rate.replace(speed).is_some() {
            return Err(Error::Extension);
        }
    }
    Ok((!variable).then_some(rate.unwrap_or(1.0)))
}
