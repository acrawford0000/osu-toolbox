//! Translate the gameplay columns into the same calculation inputs as the
//! original importer. Invalid rows reject the snapshot, including broken links.

use super::{
    Error,
    game::{Game, Index},
    gameplay_budget::GameplayBudget,
    uuid,
};
use crate::{
    Score, Scores,
    export::{Budget, MAX_MAPS, MAX_SCORES, hash},
};
use chrono::{DateTime, SecondsFormat};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Default)]
struct User {
    name: Box<str>,
    online: Option<u64>,
}

#[derive(Default)]
struct Metadata {
    title: Box<str>,
    title_unicode: Box<str>,
    artist: Box<str>,
    artist_unicode: Box<str>,
    background: Box<str>,
    author: Option<u64>,
}

#[derive(Default)]
struct Beatmap {
    sha: Box<str>,
    md5: Box<str>,
    difficulty: Box<str>,
    metadata: Option<u64>,
    set: Option<u64>,
}

fn trimmed(text: Option<&str>) -> &str {
    // ECMAScript trim includes BOM and excludes the C1 next-line control.
    text.unwrap_or_default()
        .trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}

fn nonempty(text: &str) -> Option<&str> {
    (!text.is_empty()).then_some(text)
}

fn integer(n: i64) -> Result<u64, Error> {
    if !(0..=9_007_199_254_740_991).contains(&n) {
        return Err(Error::Invalid);
    }
    Ok(n as u64)
}

fn online(n: i64) -> Option<String> {
    // Legacy online IDs can exceed 2^53. Keep every digit in the string.
    (n > 0).then(|| n.to_string())
}

impl<F: FnMut() -> bool> Game<F> {
    fn users(&mut self) -> Result<Index<User>, Error> {
        let users = self
            .catalog
            .linked(&mut self.reader, &self.scores, "User", false)?;
        self.metadata.check_target("Author", false, &users)?;
        let mut index = Index::new();
        users.scan(&mut self.reader, 2_000_000, |p| {
            let names = p.text("Username")?;
            let ids = p.numbers("OnlineID")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let name = names.optional(i)?.unwrap_or_default();
                let online = ids
                    .optional(i)?
                    .filter(|v| *v > 1)
                    .map(integer)
                    .transpose()?;
                index.push(
                    &mut self.remaining,
                    key,
                    User {
                        name: name.into(),
                        online,
                    },
                    name.len(),
                )?;
            }
            Ok(())
        })?;
        Ok(index)
    }

    fn modes(&mut self) -> Result<Index<i64>, Error> {
        let rulesets = self
            .catalog
            .linked(&mut self.reader, &self.scores, "Ruleset", false)?;
        let mut index = Index::new();
        rulesets.scan(&mut self.reader, 65_536, |p| {
            let ids = p.numbers("OnlineID")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                index.push(&mut self.remaining, key, ids.get(i)?, 0)?;
            }
            Ok(())
        })?;
        Ok(index)
    }

    fn metadata(&mut self) -> Result<Index<Metadata>, Error> {
        let mut index = Index::new();
        self.metadata.scan(&mut self.reader, MAX_MAPS, |p| {
            let title = p.text("Title")?;
            let title_unicode = p.text("TitleUnicode")?;
            let artist = p.text("Artist")?;
            let artist_unicode = p.text("ArtistUnicode")?;
            let backgrounds = p.text("BackgroundFile")?;
            let authors = p.link("Author")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let data = Metadata {
                    title: trimmed(title.optional(i)?).into(),
                    title_unicode: trimmed(title_unicode.optional(i)?).into(),
                    artist: trimmed(artist.optional(i)?).into(),
                    artist_unicode: trimmed(artist_unicode.optional(i)?).into(),
                    background: backgrounds.optional(i)?.unwrap_or_default().into(),
                    author: authors.link(i)?,
                };
                let size = data.title.len()
                    + data.title_unicode.len()
                    + data.artist.len()
                    + data.artist_unicode.len()
                    + data.background.len();
                index.push(&mut self.remaining, key, data, size)?;
            }
            Ok(())
        })?;
        Ok(index)
    }

    fn beatmaps(&mut self) -> Result<Index<Beatmap>, Error> {
        let mut index = Index::new();
        self.maps.scan(&mut self.reader, MAX_MAPS, |p| {
            let hashes = p.text("Hash")?;
            let md5s = p.text("MD5Hash")?;
            let difficulty = p.text("DifficultyName")?;
            let metadata = p.link("Metadata")?;
            let sets = p.link("BeatmapSet")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let map = Beatmap {
                    sha: hashes.optional(i)?.unwrap_or_default().into(),
                    md5: md5s.optional(i)?.unwrap_or_default().into(),
                    difficulty: difficulty.optional(i)?.unwrap_or_default().into(),
                    metadata: metadata.link(i)?,
                    set: sets.link(i)?,
                };
                let size = map.sha.len() + map.md5.len() + map.difficulty.len();
                index.push(&mut self.remaining, key, map, size)?;
            }
            Ok(())
        })?;
        Ok(index)
    }
}

fn json<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, Error> {
    if input.encode_utf16().take(65_537).count() > 65_536 {
        return Err(Error::Limit);
    }
    serde_json::from_str(input).map_err(|_| Error::Invalid)
}

fn statistics(input: Option<&str>, mode: u8) -> Result<HashMap<String, u32>, Error> {
    let Some(raw) = input.and_then(nonempty) else {
        return Ok(HashMap::new());
    };
    let values: HashMap<String, u32> = json(raw)?;
    if values.len() > 256 {
        return Err(Error::Invalid);
    }
    let legacy = if mode == 0 && !values.contains_key("Ok") {
        values.get("Good").copied()
    } else {
        None
    };
    let mut result = HashMap::with_capacity(values.len());
    for (name, value) in values {
        let mut normalized = String::with_capacity(name.len());
        for word in name.split('_') {
            let mut chars = word.chars();
            normalized.extend(chars.next().ok_or(Error::Invalid)?.to_uppercase());
            normalized.push_str(chars.as_str());
        }
        if result.insert(normalized, value).is_some() {
            return Err(Error::Invalid);
        }
    }
    if let Some(good) = legacy {
        result.insert("Ok".to_owned(), good);
    }
    Ok(result)
}

pub(super) fn read<F: FnMut() -> bool>(root: &Path, mut game: Game<F>) -> Result<Scores, Error> {
    let users = game.users()?;
    let modes = game.modes()?;
    let metadata = game.metadata()?;
    let maps = game.beatmaps()?;
    // Detached links are recoverable only if the SHA identifies one map.
    let mut unique = HashMap::with_capacity(maps.0.len());
    for (i, (_, map)) in maps.0.iter().enumerate() {
        if i.is_multiple_of(1024) {
            game.reader.poll()?;
        }
        if hash(&map.sha, 64) {
            unique
                .entry(map.sha.as_ref())
                .and_modify(|m| *m = None)
                .or_insert(Some(map));
        }
    }
    let mut result = Scores {
        schema: game.schema,
        rows: Vec::new(),
    };
    let mut budget = Budget::new(root, game.schema);
    let mut gameplay = GameplayBudget::new();
    let mut ids = HashSet::new();
    let missing = Beatmap::default();
    let unnamed = Metadata::default();
    let anonymous = User::default();
    game.scores.scan(&mut game.reader, MAX_SCORES, |p| {
        let deleted = p.flag("DeletePending")?;
        let keys = p.ids()?;
        let rulesets = p.link("Ruleset")?;
        let linked = p.link("BeatmapInfo")?;
        let hashes = p.text("BeatmapHash")?;
        let players = p.link("User")?;
        let dates = p.dates("Date")?;
        let legacy = p.flag("IsLegacyScore")?;
        let legacy_ids = p.numbers("LegacyOnlineID")?;
        let online_ids = p.numbers("OnlineID")?;
        let stats = p.text("Statistics")?;
        let maximum = p.text("MaximumStatistics")?;
        let mods = p.text("Mods")?;
        let combos = p.numbers("MaxCombo")?;
        let totals = p.numbers("TotalScore")?;
        let legacy_scores = p.numbers("LegacyTotalScore")?;
        let accuracy = p.double("Accuracy")?;
        for i in 0..p.leaf.len() {
            if i.is_multiple_of(64) {
                p.r.poll()?;
            }
            if deleted.flag(i)? {
                continue;
            }
            let id = uuid(&keys.data, i)?;
            if !ids.insert(id.clone()) {
                return Err(Error::Invalid);
            }
            let mode = *modes.linked(rulesets.link(i)?)?.ok_or(Error::Invalid)?;
            if mode > 3 {
                continue;
            }
            let mode = u8::try_from(mode).map_err(|_| Error::Invalid)?;
            let sha = hashes.optional(i)?.unwrap_or_default();
            let map = maps
                .linked(linked.link(i)?)?
                .filter(|m| m.sha.as_ref() == sha)
                .or_else(|| unique.get(sha).copied().flatten())
                .unwrap_or(&missing);
            let data = metadata.linked(map.metadata)?.unwrap_or(&unnamed);
            let author = users.linked(data.author)?.unwrap_or(&anonymous);
            let user = users.linked(players.link(i)?)?.unwrap_or(&anonymous);
            let date = DateTime::from_timestamp_millis(dates.millis(i)?).ok_or(Error::Invalid)?;
            let row = Score {
                id,
                legacy: legacy.flag(i)?,
                legacy_id: online(legacy_ids.get(i)?),
                online_id: online(online_ids.get(i)?),
                player_id: user.online,
                player: nonempty(&user.name).unwrap_or("Unknown player").to_owned(),
                date: date.to_rfc3339_opts(SecondsFormat::Millis, true),
                mode,
                map_hash: map.md5.to_string(),
                map_sha: sha.to_owned(),
                map_path: hash(&map.sha, 64).then(|| map.sha.to_string()),
                artwork: game.assets.asset(p.r, map.set, &data.background)?,
                title: nonempty(&data.title_unicode)
                    .or_else(|| nonempty(&data.title))
                    .unwrap_or("Unmatched beatmap")
                    .to_owned(),
                artist: nonempty(&data.artist_unicode)
                    .unwrap_or(&data.artist)
                    .to_owned(),
                title_romanized: nonempty(&data.title).map(str::to_owned),
                artist_romanized: nonempty(&data.artist).map(str::to_owned),
                difficulty: map.difficulty.to_string(),
                mapper: author.name.to_string(),
                stats: statistics(stats.optional(i)?, mode)?,
                maximum: statistics(maximum.optional(i)?, mode)?,
                mods: json(mods.optional(i)?.and_then(nonempty).unwrap_or("[]"))?,
                combo: u32::try_from(combos.get(i)?).map_err(|_| Error::Invalid)?,
                raw_score: integer(totals.get(i)?)?,
                legacy_score: legacy_scores.optional(i)?.map(integer).transpose()?,
                accuracy: accuracy.double(i)? * 100.0,
            };
            gameplay.record(&row.mods, &row.stats, &row.maximum)?;
            budget.charge(&row)?;
            result.accept(root, row)?;
        }
        Ok(())
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_exact_even_beyond_javascript_integer_precision() {
        assert_eq!(online(-1), None);
        assert_eq!(online(0), None);
        assert_eq!(
            online(9_007_199_254_740_993).as_deref(),
            Some("9007199254740993")
        );
        assert_eq!(online(i64::MAX).as_deref(), Some("9223372036854775807"));
    }

    #[test]
    fn retains_distinct_ruleset_judgements_and_rejects_invalid_counts() {
        let input = Some(r#"{"Great":97,"Good":3,"slider_tail_hit":2}"#);
        let classic = statistics(input, 0).expect("standard");
        assert_eq!(classic["Ok"], 3);
        assert_eq!(classic["Good"], 3);
        assert_eq!(classic["SliderTailHit"], 2);
        assert!(!statistics(input, 1).expect("taiko").contains_key("Ok"));
        let explicit = statistics(Some(r#"{"Good":4,"Ok":1}"#), 0).expect("explicit ok");
        assert_eq!(explicit["Ok"], 1);
        for raw in [
            r#"{"great":-1}"#,
            r#"{"Great":2,"great":3}"#,
            r#"{"slider__hit":1}"#,
        ] {
            assert_eq!(statistics(Some(raw), 0), Err(Error::Invalid));
        }
        assert_eq!(statistics(Some(&" ".repeat(65_537)), 0), Err(Error::Limit));
    }
}
