//! A filter may temporarily hide a selection. Only explicit navigation changes it.
use super::{Issue, LEVELS, Report, Row, Scope, category, label};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Selection {
    pub(super) issue: Option<usize>,
    pub(super) cell: Option<(String, Scope)>,
}
impl Selection {
    pub(super) fn remember(&mut self, row: &Row, issue: Option<usize>) {
        match row {
            Row::Finding(id) => {
                self.issue = Some(*id);
                self.cell = None;
            }
            Row::Cell(k, m) => {
                self.issue = issue;
                self.cell = Some((k.clone(), *m));
            }
            _ => {}
        }
    }
    pub(super) fn target(&self, report: &Report, matrix: bool) -> Option<Row> {
        if matrix && let Some((key, scope)) = &self.cell {
            return Some(Row::Cell(key.clone(), *scope));
        }
        let id = self.issue?;
        let issue = report.issues.get(id)?;
        Some(if matrix {
            Row::Cell(issue.check.clone(), issue.map)
        } else {
            Row::Finding(id)
        })
    }
    pub(super) fn occurrence(&self, items: &[usize]) -> usize {
        self.issue
            .and_then(|id| items.iter().position(|&i| i == id))
            .unwrap_or_default()
    }
    pub(super) fn refresh(&self, old: &Report, new: &Report) -> Self {
        let Some(Row::Cell(check, scope)) = self.target(old, true) else {
            return Self::default();
        };
        let Some(scope) = remap_scope(old, new, scope) else {
            return Self::default();
        };
        let matches = |f: &Issue| f.check == check && f.map == scope;
        let mut next = Self {
            issue: None,
            cell: Some((check.clone(), scope)),
        };
        if let Some(id) = self.issue {
            let prior = &old.issues[id];
            let exact = |f: &Issue| {
                f.message == prior.message
                    && f.time == prior.time
                    && f.level == prior.level
                    && f.file == prior.file
            };
            // Equal occurrences remain distinct even if earlier rows were inserted.
            let rank = old.issues[..id]
                .iter()
                .filter(|f| f.check == prior.check && f.map == prior.map && exact(f))
                .count();
            next.issue = new
                .issues
                .iter()
                .enumerate()
                .filter(|(_, f)| matches(f) && exact(f))
                .nth(rank)
                .map(|(i, _)| i)
                .or_else(|| new.issues.iter().position(matches));
        }
        next
    }
}

pub(super) fn remap_scope(old: &Report, new: &Report, scope: Scope) -> Option<Scope> {
    let Some(index) = scope else {
        return Some(None);
    };
    let name = &old.maps.get(index)?.file;
    new.maps.iter().position(|d| d.file == *name).map(Some)
}

pub(super) fn group_key(f: &Issue, by_category: bool) -> &str {
    if by_category {
        category(&f.check)
    } else {
        &f.check
    }
}

#[derive(Default)]
pub(super) struct Findings {
    pub(super) ordered: Vec<usize>,
    pub(super) shown: Vec<usize>,
    pub(super) headers: Vec<String>,
    pub(super) collapsed: Vec<bool>,
}
pub(super) fn group(
    report: &Report,
    ids: Vec<usize>,
    by_category: bool,
    closed: &BTreeSet<String>,
    preferred: Option<usize>,
) -> Findings {
    let mut groups = BTreeMap::new();
    for i in ids {
        groups
            .entry(group_key(&report.issues[i], by_category))
            .or_insert_with(Vec::new)
            .push(i);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    let severity = |id: usize| {
        LEVELS
            .iter()
            .position(|v| *v == report.issues[id].level)
            .unwrap_or(6)
    };
    groups.sort_by_key(|(_, ids)| ids.iter().map(|&id| severity(id)).min());
    let mut result = Findings::default();
    for (key, ids) in groups {
        let folded = closed.contains(key);
        let count = ids.len();
        result.ordered.extend_from_slice(&ids);
        let heading = format!(
            "{}  ·  {count}",
            if by_category {
                key.to_owned()
            } else {
                label(key)
            }
        );
        result.headers.push(heading);
        if folded {
            result
                .shown
                .push(preferred.filter(|id| ids.contains(id)).unwrap_or(ids[0]));
            result.collapsed.push(true);
        } else {
            result.shown.extend(ids);
            result.headers.resize(result.shown.len(), String::new());
            result.collapsed.resize(result.shown.len(), false);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Report {
        serde_json::from_str(r#"{
            "artist":"","title":"","files":[],"maps":[],"warnings":[],"states":[],
            "issues":[{"level":"Warning","check":"CheckConcurrentLines","message":"one","time":500,"evidence":[]},
                      {"level":"Warning","check":"CheckConcurrentLines","message":"two","time":750,"evidence":[]},
                      {"level":"Warning","check":"CheckConcurrentLines","message":"two","time":750,"evidence":[]},
                      {"level":"Problem","check":"CheckBitrate","message":"three","evidence":[]}]
        }"#).expect("synthetic report")
    }
    #[test]
    fn restoring_filters_keeps_original_occurrence_and_check() {
        let report = fixture();
        let mut selection = Selection::default();
        selection.remember(&Row::Finding(2), None);
        assert_eq!(selection.occurrence(&[0]), 0);
        assert_eq!(selection.occurrence(&[0, 1, 2]), 2);
        let cell = selection.target(&report, true).expect("selected cell");
        assert!(cell == Row::Cell("CheckConcurrentLines".into(), None));
        selection.remember(&cell, Some(1));
        assert!(selection.target(&report, false) == Some(Row::Finding(1)));
        selection.remember(&Row::Cell("CheckAudioFormat".into(), None), None);
        assert!(
            selection.target(&report, true) == Some(Row::Cell("CheckAudioFormat".into(), None))
        );
    }
    #[test]
    fn collapsing_preserves_group_members_and_selected_duplicate() {
        let r = fixture();
        let closed = BTreeSet::from(["CheckConcurrentLines".to_owned()]);
        let grouped = group(&r, vec![0, 1, 2, 3], false, &closed, Some(2));
        assert_eq!(grouped.shown, [3, 2]);
        assert_eq!(grouped.ordered, [3, 0, 1, 2]);
        assert_eq!(grouped.collapsed, [false, true]);
        let opened = group(&r, grouped.ordered, false, &BTreeSet::new(), Some(2));
        assert_eq!(opened.shown, [3, 0, 1, 2]);
        assert_eq!(opened.headers.len(), 4);
    }
    #[test]
    fn recheck_matches_duplicate_rank_after_unrelated_insertion() {
        let old = fixture();
        let mut new = fixture();
        new.issues.rotate_right(1);
        let mut selection = Selection::default();
        selection.remember(&Row::Finding(2), None);
        let restored = selection.refresh(&old, &new);
        assert_eq!(restored.issue, Some(3));
        assert_eq!(restored.occurrence(&[1, 2, 3]), 2);
    }

    #[test]
    fn recheck_tracks_filename_instead_of_difficulty_position_or_label() {
        let mut old = fixture();
        let mut new = fixture();
        let maps = || {
            serde_json::from_str::<Vec<super::super::Difficulty>>(
                r#"[
            {"name":"Hard","file":"a.osu","creator":"sample","mode":0,"tier":3,"inferred":3,
             "objects":2,"ar":7,"od":5,"cs":4,"hp":5,"incomplete":false},
            {"name":"Hard","file":"b.osu","creator":"sample","mode":0,"tier":3,"inferred":3,
             "objects":2,"ar":7,"od":5,"cs":4,"hp":5,"incomplete":false}
        ]"#,
            )
            .expect("synthetic spread")
        };
        old.maps = maps();
        new.maps = maps();
        new.maps.reverse();
        old.issues[1].map = Some(0);
        new.issues[1].map = Some(1);
        let mut selection = Selection::default();
        selection.remember(&Row::Finding(1), None);
        let updated = selection.refresh(&old, &new);
        assert_eq!(updated.issue, Some(1));
        assert!(
            updated.target(&new, true) == Some(Row::Cell("CheckConcurrentLines".into(), Some(1)))
        );
        new.maps.pop();
        assert!(selection.refresh(&old, &new).target(&new, true).is_none());
    }
}
