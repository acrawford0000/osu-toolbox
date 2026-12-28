//! Build a comparison grid from one immutable report. Cell indices always refer
//! to the original report so filters cannot change the editor destination.
use super::{MODES, Report, Scope, catalog, category, label};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Cell {
    pub(super) items: Vec<usize>,
    pub(super) caption: String,
    pub(super) reason: String,
}

pub(super) struct Line<'a> {
    pub(super) check: &'a str,
    pub(super) cells: Vec<Cell>,
}

fn applies(r: &Report, check: &str, scope: Scope) -> bool {
    let Some(rule) = catalog().get(check) else {
        return false;
    };
    if rule[2] == "General" {
        return scope.is_none();
    }
    scope.is_some_and(|m| {
        rule[3] == "All"
            || rule[3]
                .split(',')
                .any(|v| Some(&v) == MODES.get(r.maps[m].mode))
    })
}

pub(super) struct Filter<'a> {
    pub(super) kind: i32,
    pub(super) query: &'a str,
    pub(super) require_match: bool,
}

pub(super) fn build<'a>(
    r: &Report,
    checks: impl Iterator<Item = &'a str>,
    filter: Filter<'_>,
    visible: impl Fn(usize) -> bool,
) -> Vec<Line<'a>> {
    let mut groups = BTreeMap::new();
    for (i, f) in r.issues.iter().enumerate() {
        let items = groups
            .entry((f.check.as_str(), f.map))
            .or_insert_with(Vec::new);
        if visible(i) {
            items.push(i);
        }
    }
    let states: BTreeMap<_, _> = r
        .states
        .iter()
        .map(|(k, m, v)| ((k.as_str(), *m), v.as_deref()))
        .collect();
    let mut lines = Vec::new();
    for check in checks {
        let mut matches = false;
        let mut incomplete = false;
        let mut cells = Vec::with_capacity(r.maps.len() + 1);
        for scope in std::iter::once(None).chain((0..r.maps.len()).map(Some)) {
            let key = (check, scope);
            let found = groups.remove(&key);
            let hidden = found.as_ref().is_some_and(Vec::is_empty);
            let items = found.unwrap_or_default();
            let partial = !r.warnings.is_empty();
            let reason = match states.get(&key) {
                Some(Some(v)) => Some(*v),
                Some(None) if partial => Some("Partial input"),
                None if partial && applies(r, check, scope) => {
                    Some("No result for incomplete input")
                }
                _ => None,
            };
            incomplete |= reason.is_some();
            matches |= !items.is_empty();
            let caption = if let Some(&i) = items.first() {
                let level = &r.issues[i].level;
                let noun = if reason.is_some() {
                    "Partial"
                } else if items.iter().any(|&id| r.issues[id].level != *level) {
                    "findings"
                } else if level == "Minor" {
                    "Negligible"
                } else {
                    level.as_str()
                };
                format!("{} {noun}", items.len())
            } else if hidden {
                "Hidden".into()
            } else if let Some(v) = reason {
                if v.starts_with("Partial") {
                    "Partial"
                } else {
                    "Skipped"
                }
                .into()
            } else if states.contains_key(&key) {
                "✓ 0".into()
            } else {
                "—".into()
            };
            let description = if hidden {
                "Hidden by filters"
            } else if let Some(v) = reason {
                v
            } else if !items.is_empty() {
                ""
            } else if states.contains_key(&key) {
                "No findings"
            } else {
                "Not applicable"
            };
            cells.push(Cell {
                caption,
                reason: description.into(),
                items,
            });
        }
        if !matches
            && (filter.require_match
                || (!filter.query.is_empty()
                    && !format!("{check} {} {}", label(check), category(check))
                        .to_lowercase()
                        .contains(filter.query)))
        {
            continue;
        }
        let show = match filter.kind {
            1 => matches,
            2 => true,
            3 => incomplete,
            _ => matches || incomplete,
        };
        if show {
            lines.push((!matches, label(check), Line { check, cells }));
        }
    }
    lines.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    lines.into_iter().map(|v| v.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_skipped_and_clean_are_distinct() {
        let report: Report = serde_json::from_str(
            r#"{
            "artist":"","title":"","files":[],"maps":[],"warnings":[],
            "issues":[{"map":null,"level":"Warning","check":"A","message":"one","evidence":[]},
                      {"map":null,"level":"Problem","check":"A","message":"two","evidence":[]}],
            "states":[["A",null,null],["B",null,"missing input"],["C",null,null]]
        }"#,
        )
        .expect("valid fixture");
        let grid = |kind, show| {
            build(
                &report,
                ["A", "B", "C", "D"].into_iter(),
                Filter {
                    kind,
                    query: "",
                    require_match: false,
                },
                |i| show && i == 1,
            )
        };
        assert_eq!(grid(0, true).len(), 2);
        assert_eq!(grid(1, true)[0].cells[0].items, [1]);
        assert_eq!(grid(3, true)[0].check, "B");
        let all = grid(2, false);
        assert_eq!(
            all.iter()
                .map(|line| line.cells[0].caption.as_str())
                .collect::<Vec<_>>(),
            ["Hidden", "Skipped", "✓ 0", "—"]
        );
    }
}
