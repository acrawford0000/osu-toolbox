//! Decode the osu!track history wire format into portable chart observations.

use super::Error;
use chart_data::Snapshot;
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{borrow::Cow, fmt};
use time::{
    Date, OffsetDateTime, PrimitiveDateTime, format_description::well_known::Rfc3339,
    macros::format_description,
};

const MAX_ROWS: usize = 100_000;

pub(super) fn decode(bytes: &[u8]) -> Result<Vec<Snapshot>, Error> {
    super::check_depth(bytes)?;
    let mut input = serde_json::Deserializer::from_slice(bytes);
    let mut rows = input
        .deserialize_any(History)
        .map_err(|_| Error::Response)?;
    input.end().map_err(|_| Error::Response)?;
    rows.sort_by_key(|row| row.timestamp);
    Ok(rows)
}

struct History;

impl<'de> Visitor<'de> for History {
    type Value = Vec<Snapshot>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an array of osu!track observations or null")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Vec::new())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut rows = Vec::new();
        let mut count = 0;
        while let Some(raw) = seq.next_element::<&RawValue>()? {
            count += 1;
            if count > MAX_ROWS {
                return Err(A::Error::custom("too many observations"));
            }
            // Count even null or undated entries before discarding them.
            if raw.get() == "null" {
                continue;
            }
            if !raw.get().starts_with('{') {
                return Err(A::Error::custom("expected an observation"));
            }
            let row: Row<'_> = serde_json::from_str(raw.get()).map_err(A::Error::custom)?;
            if let Some(snapshot) = row.into_snapshot() {
                rows.push(snapshot);
            }
        }
        if count != 0 && rows.is_empty() {
            return Err(A::Error::custom("no dated observations"));
        }
        Ok(rows)
    }
}

// Borrow each JSON token from the bounded response so a bad field cannot
// invalidate its neighbors or force the entire history into a JSON tree.
#[derive(Deserialize)]
struct Row<'a> {
    #[serde(borrow)]
    timestamp: Option<&'a RawValue>,
    pp_raw: Option<&'a RawValue>,
    pp_rank: Option<&'a RawValue>,
    accuracy: Option<&'a RawValue>,
    level: Option<&'a RawValue>,
    playcount: Option<&'a RawValue>,
    ranked_score: Option<&'a RawValue>,
    total_score: Option<&'a RawValue>,
    count_rank_ss: Option<&'a RawValue>,
    count_rank_s: Option<&'a RawValue>,
    count_rank_a: Option<&'a RawValue>,
    count300: Option<&'a RawValue>,
    count100: Option<&'a RawValue>,
    count50: Option<&'a RawValue>,
}

impl Row<'_> {
    fn into_snapshot(self) -> Option<Snapshot> {
        let date = text(self.timestamp?)?;
        let timestamp = timestamp_millis(&date)?;
        Some(Snapshot {
            timestamp,
            pp_raw: decimal(self.pp_raw),
            pp_rank: integer(self.pp_rank),
            accuracy: decimal(self.accuracy).filter(|&v| v <= 100.0),
            level: decimal(self.level),
            playcount: integer(self.playcount),
            ranked_score: integer(self.ranked_score),
            total_score: integer(self.total_score),
            count_rank_ss: integer(self.count_rank_ss),
            count_rank_s: integer(self.count_rank_s),
            count_rank_a: integer(self.count_rank_a),
            count300: integer(self.count300),
            count100: integer(self.count100),
            count50: integer(self.count50),
        })
    }
}

fn text(token: &RawValue) -> Option<Cow<'_, str>> {
    // A 35-character RFC 3339 timestamp or a 20-digit score fits even when
    // every character is a JSON Unicode escape. Bound any unescaping allocation.
    #[derive(Deserialize)]
    struct Text<'a>(#[serde(borrow)] Cow<'a, str>);
    if token.get().len() > 256 {
        return None;
    }
    serde_json::from_str::<Text>(token.get()).ok().map(|t| t.0)
}

fn timestamp_millis(text: &str) -> Option<i64> {
    let date = match text.as_bytes().get(10) {
        Some(b'T' | b't') => OffsetDateTime::parse(text, &Rfc3339).ok()?,
        Some(b' ') => PrimitiveDateTime::parse(
            text,
            format_description!(
                "[year]-[month]-[day] [hour]:[minute]:[second][optional [.[subsecond]]]"
            ),
        )
        .ok()?
        .assume_utc(),
        None => Date::parse(text, format_description!("[year]-[month]-[day]"))
            .ok()?
            .midnight()
            .assume_utc(),
        _ => return None,
    };
    i64::try_from(date.unix_timestamp_nanos().div_euclid(1_000_000)).ok()
}

fn integer(token: Option<&RawValue>) -> Option<u64> {
    // Scores arrive as decimal strings. Never round through a float.
    let token = token?;
    let digits = if token.get().starts_with('"') {
        text(token)?
    } else {
        Cow::Borrowed(token.get())
    };
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn decimal(token: Option<&RawValue>) -> Option<f64> {
    let token = token?;
    // The original chart accepts nonnegative decimal strings as well as
    // numbers. Never coerce blank strings or booleans into zero.
    let value = if token.get().starts_with('"') {
        let raw = text(token)?;
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !raw
            .split_once('.')
            .map_or_else(|| digits(&raw), |(a, b)| digits(a) && digits(b))
        {
            return None;
        }
        raw.parse::<f64>().ok()?
    } else {
        token.get().parse::<f64>().ok()?
    };
    (value.is_finite() && value >= 0.0).then_some(value)
}
