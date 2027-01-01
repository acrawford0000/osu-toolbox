//! Connected sets share a verified local set, an exact revision or a positive
//! difficulty ID. Titles never establish identity. Ambiguity holds the whole group.
use super::report::{Difficulty, Entry, Finding, Side};
use super::{Connection, Error, HashMap, HashSet, Path, Set, Target, identity, sql};
use crate::maps::LocalMap;
use std::collections::BTreeMap;

struct Occurrence {
    map: LocalMap,
    side: usize,
    set: Option<String>,
}

#[derive(Default)]
struct Groups {
    // A union by size keeps merges bounded even for adversarial input order.
    parent: Vec<usize>,
    size: Vec<usize>,
    owner: HashMap<String, usize>,
    items: Vec<Occurrence>,
}
impl Groups {
    fn root(&self, mut i: usize) -> usize {
        while i != self.parent[i] {
            i = self.parent[i];
        }
        i
    }
    fn push(&mut self, item: Occurrence) {
        let i = self.items.len();
        self.parent.push(i);
        self.size.push(1);
        let keys = [
            Some(item.map.hash.clone()),
            item.set.as_ref().map(|s| format!("{}:{s}", item.side)),
            item.map.beatmap_id.map(|id| format!("#{id}")),
        ];
        for key in keys.into_iter().flatten() {
            if let Some(other) = self.owner.insert(key, i) {
                let (mut a, mut b) = (self.root(i), self.root(other));
                if a == b {
                    continue;
                }
                if self.size[a] < self.size[b] {
                    std::mem::swap(&mut a, &mut b);
                }
                self.parent[b] = a;
                self.size[a] += self.size[b];
            }
        }
        self.items.push(item);
    }
    fn finish(
        mut self,
        progress: &mut impl FnMut(usize, usize) -> bool,
    ) -> Result<Vec<Set>, Error> {
        let total = self.items.len();
        let mut grouped: HashMap<usize, Vec<Occurrence>> = HashMap::new();
        for (i, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            if i % 256 == 0 && !progress(i, total) {
                return Err(Error::Busy);
            }
            grouped.entry(self.root(i)).or_default().push(item);
        }
        drop(self);
        let mut rows = Vec::with_capacity(grouped.len());
        let count = grouped.len();
        for (i, group) in grouped.into_values().enumerate() {
            if i % 128 == 0 && !progress(i, count) {
                return Err(Error::Busy);
            }
            rows.push(build(group)?);
        }
        rows.sort_unstable_by(|a, b| {
            (&a.entry.title, &a.entry.key).cmp(&(&b.entry.title, &b.entry.key))
        });
        if !progress(count, count) {
            return Err(Error::Busy);
        }
        Ok(rows)
    }
}

pub(super) fn read(
    db: &Connection,
    pair: &[String; 2],
    progress: &mut impl FnMut(usize, usize) -> bool,
) -> Result<Vec<Set>, Error> {
    let mut stmt = db
        .prepare(
            "SELECT g.installation,b.data,b.root,b.path,b.hash
        FROM beatmap_files b JOIN catalog_roots g ON g.root=b.root
        WHERE b.present=1 AND g.installation IN (?1,?2)",
        )
        .map_err(sql)?;
    let mut rows = stmt.query([&pair[0], &pair[1]]).map_err(sql)?;
    let mut groups = Groups::default();
    let mut budget = 256usize << 20;
    while let Some(row) = rows.next().map_err(sql)? {
        let n = groups.items.len();
        if n.is_multiple_of(256) && !progress(n, 0) {
            return Err(Error::Busy);
        }
        let text = |i| {
            row.get_ref(i)
                .map_err(sql)?
                .as_str()
                .map_err(|_| Error::Unmanaged)
        };
        let data = text(1)?;
        if data.len() > 512 * 1024 || n >= crate::maps::MAX_MAPS {
            return Err(Error::Unmanaged);
        }
        budget = budget
            .checked_sub(data.len() + 768)
            .ok_or(Error::Unmanaged)?;
        let mut map = super::super::decode(data.as_bytes())?;
        if map.root != text(2)?
            || map.path != text(3)?
            || map.hash != text(4)?
            || osu_source::revision_md5(&map.hash).is_none()
        {
            return Err(Error::Unmanaged);
        }
        map.hash.make_ascii_lowercase();
        map.beatmap_id = map.beatmap_id.filter(|&id| id > 0);
        let installation = text(0)?;
        let side = usize::from(installation == pair[1]);
        let set = identity::set_key(installation, &mut map);
        groups.push(Occurrence { map, side, set });
    }
    groups.finish(progress)
}

fn label(value: &str) -> String {
    let s: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect();
    if s.trim().is_empty() || s.contains(['/', '\\']) {
        "Unknown".into()
    } else {
        s
    }
}

fn build(group: Vec<Occurrence>) -> Result<Set, Error> {
    let first = group.first().ok_or(Error::Unmanaged)?;
    let mut locations: [HashSet<&str>; 2] = Default::default();
    let mut revisions: BTreeMap<&str, (&LocalMap, [usize; 2])> = BTreeMap::new();
    let mut ids: HashMap<u32, [usize; 2]> = HashMap::new();
    let mut uncertain = false;
    for item in &group {
        if let Some(set) = &item.set {
            locations[item.side].insert(set);
        } else {
            uncertain = true;
        }
        let (map, counts) = revisions
            .entry(&item.map.hash)
            .or_insert((&item.map, [0; 2]));
        if map.beatmap_id != item.map.beatmap_id {
            return Err(Error::Unmanaged);
        }
        if counts[item.side] == 0
            && let Some(id) = item.map.beatmap_id
        {
            ids.entry(id).or_default()[item.side] += 1;
        }
        counts[item.side] += 1;
    }
    let oversized = revisions.len() > 128;
    uncertain |= locations.iter().any(|s| s.len() > 1);
    let key = revisions
        .first_key_value()
        .ok_or(Error::Unmanaged)?
        .0
        .to_string();
    let mut counts = [0; 2];
    let mut difficulties: Vec<Difficulty> = Vec::new();
    for (hash, (map, copies)) in revisions {
        let side = |i: usize| {
            (copies[i] > 0).then(|| Side {
                revision: hash.to_owned(),
                copies: copies[i],
            })
        };
        for i in 0..2 {
            counts[i] += usize::from(copies[i] > 0);
        }
        if oversized {
            continue;
        }
        let id = map.beatmap_id;
        let repeated = id.is_some_and(|n| ids[&n].iter().any(|&v| v > 1));
        let finding = if copies.iter().any(|&v| v > 1) {
            Finding::Duplicate
        } else if repeated {
            Finding::Conflict
        } else if copies == [1, 1] {
            Finding::Match
        } else if id.is_none() {
            Finding::Unknown
        } else if copies[0] > 0 {
            Finding::ToLazer
        } else {
            Finding::ToStable
        };
        let mut d = Difficulty {
            name: label(&map.difficulty),
            id,
            stable: side(0),
            lazer: side(1),
            finding,
        };
        if !repeated
            && id.is_some()
            && let Some(other) = difficulties.iter_mut().find(|x| x.id == id)
        {
            other.stable = other.stable.take().or(d.stable.take());
            other.lazer = other.lazer.take().or(d.lazer.take());
            other.finding = Finding::Conflict;
        } else {
            difficulties.push(d);
        }
    }
    difficulties.sort_by_key(|d| d.id);
    let mut finding = difficulties.first().map_or(Finding::Unknown, |d| d.finding);
    if difficulties.iter().any(|d| d.finding != finding) {
        finding = Finding::Mixed;
    }
    if uncertain
        && matches!(
            finding,
            Finding::ToStable | Finding::ToLazer | Finding::Match
        )
    {
        finding = Finding::Unknown;
    }
    let target = match finding {
        Finding::ToLazer => Some(Target::Stable(
            Path::new(&first.map.path)
                .parent()
                .ok_or(Error::Unmanaged)?
                .to_owned(),
        )),
        Finding::ToStable => first.set.clone().map(Target::Lazer),
        _ => None,
    };
    let mut terms = String::new();
    for item in &group {
        let m = &item.map;
        for word in [&m.title, &m.artist, &m.mapper, &m.difficulty, &m.hash] {
            terms.push_str(&label(word).to_lowercase());
            terms.push(' ');
        }
        if let Some(alias) = crate::readings::compact(&label(&m.title)) {
            terms.push_str(&alias);
            terms.push(' ');
        }
        if let Some(name) = m.title_romanized.as_deref() {
            terms.push_str(&label(name).to_lowercase());
            terms.push(' ');
        }
        if let Some(id) = m.beatmap_id {
            terms.push_str(&format!("#{id} "));
        }
    }
    let entry = Entry {
        key,
        title: label(&first.map.title),
        title_romanized: first
            .map
            .title_romanized
            .as_deref()
            .map(label)
            .filter(|name| name != "Unknown" && name != &first.map.title),
        artist: label(&first.map.artist),
        mapper: label(&first.map.mapper),
        finding,
        stable: counts[0],
        lazer: counts[1],
        difficulties,
    };
    Ok(Set {
        entry,
        target,
        terms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::sync::{Estimate, Query, Report};
    use serde_json::{json, to_value};
    use std::sync::Arc;

    fn add(groups: &mut Groups, side: usize, set: &str, revision: u32, id: Option<u32>) {
        let map = LocalMap {
            title: "夜の歌".into(),
            artist: "Test".into(),
            difficulty: format!("Chart {revision}"),
            mapper: "Rei".into(),
            path: format!("/Songs/{set}/{revision}.osu"),
            root: "/Songs".into(),
            hash: format!("{revision:032x}"),
            beatmap_id: id,
            mode: Some(0),
            lazer_set: None,
            audio: None,
            background: None,
            artist_romanized: None,
            title_romanized: Some("Night song".into()),
        };
        groups.push(Occurrence {
            map,
            side,
            set: Some(set.into()),
        });
    }

    #[test]
    fn same_title_is_not_identity_and_partial_sets_never_inflate_estimates()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut groups = Groups::default();
        for (side, set, rev, id) in [
            (0, "a", 1, 10),
            (1, "b", 1, 10),
            (0, "a", 2, 11),
            (0, "a", 3, 12),
            (1, "b", 4, 12),
            (0, "extra", 5, 13),
            (0, "copy", 5, 13),
            (1, "exists", 5, 13),
            (0, "new", 6, 14),
            (1, "other", 7, 15),
            (0, "same", 8, 16),
            (1, "same", 8, 16),
        ] {
            add(&mut groups, side, set, rev, Some(id));
        }
        add(&mut groups, 0, "local", 9, None);
        let rows = groups.finish(&mut |_, _| true)?;
        let report = Report {
            token: "token".into(),
            pair: ["s".into(), "l".into()],
            time: 0,
            checked: false,
            estimates: vec![Estimate::Pending; rows.len()],
            rows: Arc::new(rows),
        };
        let summary = to_value(report.summary(1))?;
        assert_eq!(summary["sets"], 6);
        assert_eq!(summary["matched"], 1);
        assert_eq!(summary["held"], 3);
        assert_eq!(summary["toLazer"]["sets"], 1);
        assert_eq!(summary["toStable"]["sets"], 1);
        let mut q = json!({"run":1,"direction":"both","finding":"conflict","search":"rei #12","limit":1,"offset":0});
        let page =
            |q: &serde_json::Value| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
                let query: Query = serde_json::from_value(q.clone())?;
                Ok(to_value(report.page(&query)?)?)
            };
        let result = page(&q)?;
        let item = &result["items"][0];
        assert_eq!(item["finding"], "mixed");
        assert_eq!(item["titleReading"], "yoru no uta");
        assert_eq!(item["titleRomanized"], "Night song");
        q["search"] = json!("夜 yoru night #12");
        assert_eq!(page(&q)?, result);
        let diffs = &item["difficulties"];
        assert_eq!(diffs[0]["finding"], "match");
        assert_eq!(diffs[1]["finding"], "toLazer");
        assert_eq!(diffs[2]["finding"], "conflict");
        assert_ne!(
            diffs[2]["stable"]["revision"],
            diffs[2]["lazer"]["revision"]
        );
        q["finding"] = json!("duplicate");
        q["search"] = json!("");
        assert_eq!(
            page(&q)?["items"][0]["difficulties"][0]["stable"]["copies"],
            2
        );
        q["finding"] = json!("differences");
        q["direction"] = json!("toStable");
        q["offset"] = json!(3);
        assert_eq!(page(&q)?["total"], 4);
        q["limit"] = json!(33);
        assert!(page(&q).is_err());
        Ok(())
    }

    #[test]
    fn oversized_set_is_held_without_losing_an_unrelated_set() -> Result<(), Error> {
        let mut groups = Groups::default();
        for id in 1..=129 {
            add(&mut groups, 0, "huge", id, Some(id));
        }
        add(&mut groups, 1, "small", 130, Some(130));
        let rows = groups.finish(&mut |_, _| true)?;
        assert_eq!(rows.len(), 2);
        assert!(rows[0].entry.finding == Finding::Unknown && rows[0].target.is_none());
        assert!(rows[1].entry.finding == Finding::ToStable && rows[1].target.is_some());
        Ok(())
    }
}
