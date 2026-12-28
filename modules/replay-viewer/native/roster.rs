//! Window-local comparison drafts. File paths stay out of the Slint model.
use crate::{RosterState, Toolbox};
use slint::{ComponentHandle, SharedString, VecModel};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
};

const LIMIT: usize = 100;

#[derive(Default)]
struct Attempt {
    path: PathBuf,
    number: usize,
    ticks: u64,
    score: u32,
    combo: u16,
    misses: u32,
    accuracy: Option<f64>,
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(char::is_control, " ")
}

impl Attempt {
    fn read(path: PathBuf) -> Option<Self> {
        let bytes = osu_media::read_file(&path, osu_replay::MAX_REPLAY_BYTES).ok()?;
        let parts = osu_replay::sections(&bytes).ok()?;
        if parts.frames.is_empty() {
            return None;
        }
        let header = parts.header;
        Some(Self {
            path,
            number: 0,
            ticks: header.ticks,
            score: header.score,
            combo: header.combo,
            misses: header.hits.misses,
            accuracy: header.hits.stable_accuracy(header.mode),
        })
    }

    fn label(&self, order: i32) -> SharedString {
        let detail = match order {
            0 => {
                let seconds =
                    i64::try_from(self.ticks / 10_000_000).unwrap_or_default() - 62_135_596_800;
                chrono::DateTime::from_timestamp(seconds, 0)
                    .filter(|_| self.ticks != 0)
                    .map_or_else(|| "Undated".into(), |date| date.date_naive().to_string())
            }
            1 => self.score.to_string(),
            2 => format!("{}×", self.combo),
            3 => format!("{} misses", self.misses),
            4 => self
                .accuracy
                .map_or_else(|| "—".into(), |v| format!("{v:.2}%")),
            _ => return format!("#{} · {}", self.number, filename(&self.path)).into(),
        };
        format!("#{} · {detail} · {}", self.number, filename(&self.path)).into()
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Selection {
    map: PathBuf,
    slots: [Option<PathBuf>; 4],
    offsets: [i32; 4],
}

#[derive(Default)]
struct Session {
    map: PathBuf,
    attempts: Vec<Attempt>,
    saved: Option<Selection>,
}

impl Session {
    fn selection(&self, indices: [i32; 4], offsets: [i32; 4]) -> Selection {
        let slots = indices.map(|index| {
            usize::try_from(index)
                .ok()?
                .checked_sub(1)
                .and_then(|i| self.attempts.get(i))
                .map(|item| item.path.clone())
        });
        Selection {
            map: self.map.clone(),
            slots,
            offsets,
        }
    }

    fn indices(&self, selection: &Selection) -> [i32; 4] {
        selection.slots.each_ref().map(|path| {
            self.attempts
                .iter()
                .position(|item| Some(&item.path) == path.as_ref())
                .and_then(|i| i32::try_from(i + 1).ok())
                .unwrap_or_default()
        })
    }

    fn sort(&mut self, order: i32, ascending: bool) {
        self.attempts.sort_by(|a, b| {
            let comparison = match order {
                1 => a.score.cmp(&b.score),
                2 => a.combo.cmp(&b.combo),
                3 => a.misses.cmp(&b.misses),
                4 => match (a.accuracy, b.accuracy) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    _ => return b.accuracy.is_some().cmp(&a.accuracy.is_some()),
                },
                5 => filename(&a.path)
                    .to_lowercase()
                    .cmp(&filename(&b.path).to_lowercase()),
                _ => a.ticks.cmp(&b.ticks),
            };
            if ascending {
                comparison
            } else {
                comparison.reverse()
            }
        });
    }

    fn append(&mut self, selection: &mut Selection, attempts: Vec<Attempt>) {
        // Prefill only the first batch. Later imports must preserve explicit Auto choices.
        if self.attempts.is_empty() {
            for (slot, attempt) in selection.slots.iter_mut().zip(&attempts) {
                *slot = Some(attempt.path.clone());
            }
        }
        for mut attempt in attempts {
            attempt.number = self.attempts.len() + 1;
            self.attempts.push(attempt);
        }
    }

    fn restore(&self) -> Option<Selection> {
        self.saved.clone()
    }

    fn current(&self, state: &RosterState<'_>) -> Selection {
        self.selection(
            [
                state.get_slot_a(),
                state.get_slot_b(),
                state.get_slot_c(),
                state.get_slot_d(),
            ],
            [
                state.get_offset_a(),
                state.get_offset_b(),
                state.get_offset_c(),
                state.get_offset_d(),
            ],
        )
    }

    fn show(&mut self, state: &RosterState<'_>, selection: Selection) {
        let order = state.get_order();
        self.sort(order, state.get_ascending());
        let labels: Vec<_> = std::iter::once(SharedString::from("Auto"))
            .chain(self.attempts.iter().map(|a| a.label(order)))
            .collect();
        state.set_choices(Rc::new(VecModel::from(labels)).into());
        let [a, b, c, d] = self.indices(&selection);
        state.set_slot_a(a);
        state.set_slot_b(b);
        state.set_slot_c(c);
        state.set_slot_d(d);
        let [a, b, c, d] = selection.offsets;
        state.set_offset_a(a);
        state.set_offset_b(b);
        state.set_offset_c(c);
        state.set_offset_d(d);
        self.map = selection.map;
        state.set_beatmap(filename(&self.map).into());
    }
}

fn add(ui: &Toolbox, session: Arc<Mutex<Session>>) {
    let Some(paths) = rfd::FileDialog::new()
        .add_filter("Replay", &["osr"])
        .pick_files()
    else {
        return;
    };
    let state = ui.global::<RosterState>();
    let Ok(data) = session.lock() else {
        return;
    };
    let mut seen: Vec<_> = data.attempts.iter().map(|a| a.path.clone()).collect();
    drop(data);
    let total = paths.len();
    let mut pending = Vec::new();
    for path in paths {
        if seen.len() >= LIMIT {
            break;
        }
        if !seen.contains(&path) {
            seen.push(path.clone());
            pending.push(path);
        }
    }
    if pending.is_empty() {
        state.set_status("Already added or the 100 replay limit was reached.".into());
        return;
    }
    state.set_busy(true);
    let weak = ui.as_weak();
    if std::thread::Builder::new()
        .spawn(move || {
            let attempts: Vec<_> = pending.into_iter().filter_map(Attempt::read).collect();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let state = ui.global::<RosterState>();
                state.set_busy(false);
                let Ok(mut data) = session.lock() else {
                    return;
                };
                let mut selection = data.current(&state);
                let count = attempts.len();
                data.append(&mut selection, attempts);
                data.show(&state, selection);
                let skipped = total - count;
                state.set_status(if skipped == 0 {
                    format!("Added {count}. Select Auto to clear a slot.").into()
                } else {
                    format!("Added {count}. Skipped {skipped} invalid, duplicate or excess files.")
                        .into()
                });
            });
        })
        .is_err()
    {
        state.set_busy(false);
        state.set_status("Could not start reading replays. Try again.".into());
    }
}

/// Attach local file selection and comparison controls to one host window.
pub fn connect(ui: &Toolbox) {
    let session = Arc::new(Mutex::new(Session::default()));
    let weak = ui.as_weak();
    ui.global::<RosterState>().on_command(move |command| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let state = ui.global::<RosterState>();
        if state.get_busy() {
            return;
        }
        if command == "add" {
            add(&ui, Arc::clone(&session));
            return;
        }
        let Ok(mut data) = session.lock() else {
            return;
        };
        match command.as_str() {
            "map" => {
                drop(data);
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Beatmap", &["osu"])
                    .pick_file()
                    && let Ok(mut data) = session.lock()
                {
                    state.set_beatmap(filename(&path).into());
                    data.map = path;
                    state.set_status(
                        "Choose replays for this beatmap or leave slots on Auto.".into(),
                    );
                }
            }
            "sort" => {
                let selection = data.current(&state);
                data.show(&state, selection);
            }
            "restore" => {
                if let Some(selection) = data.restore() {
                    data.show(&state, selection);
                    state.set_status("Restored the last submitted comparison.".into());
                }
            }
            "compare" if !data.map.as_os_str().is_empty() => {
                let selection = data.current(&state);
                data.saved = Some(selection.clone());
                drop(data);
                state.set_saved(true);
                state.set_status("Restore selection returns to this comparison.".into());
                crate::viewer::roster(&ui, selection.map, selection.slots, selection.offsets);
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session {
            map: "chart.osu".into(),
            attempts: vec![
                Attempt {
                    path: "b.osr".into(),
                    score: 20,
                    ticks: 1,
                    accuracy: None,
                    ..Attempt::default()
                },
                Attempt {
                    path: "a.osr".into(),
                    score: 10,
                    ticks: 2,
                    accuracy: Some(99.0),
                    ..Attempt::default()
                },
            ],
            saved: None,
        }
    }

    #[test]
    fn restore_follows_files_after_sorting_and_changing_map() {
        let mut data = session();
        let offsets = [0, -150, 42, 300];
        let selected = data.selection([2, 0, 1, 2], offsets);
        data.saved = Some(selected.clone());
        data.map = "other.osu".into();
        data.sort(1, true);
        let restored = data.restore().expect("submitted comparison");
        assert_eq!(restored, selected);
        assert_eq!(data.indices(&restored), [1, 0, 2, 1]);
        data.sort(0, true);
        assert_eq!(data.indices(&restored), [2, 0, 1, 2]);
    }

    #[test]
    fn later_imports_keep_explicit_auto_and_offsets() {
        let mut data = Session::default();
        let mut selection = data.selection([0; 4], [5; 4]);
        data.append(&mut selection, session().attempts);
        assert_eq!(data.indices(&selection), [1, 2, 0, 0]);
        selection.slots[0] = None;
        data.append(
            &mut selection,
            vec![Attempt {
                path: "third.osr".into(),
                ..Attempt::default()
            }],
        );
        assert_eq!(data.indices(&selection), [0, 2, 0, 0]);
        assert_eq!(selection.offsets, [5; 4]);
    }

    #[test]
    fn empty_and_stale_choices_use_auto() {
        let data = session();
        assert!(data.restore().is_none());
        let draft = data.selection([-1, 0, 3, i32::MAX], [0; 4]);
        assert_eq!(draft.slots, [None, None, None, None]);
        assert_eq!(data.indices(&draft), [0; 4]);
    }

    #[test]
    fn missing_accuracy_sorts_last_in_both_directions() {
        let mut data = session();
        for ascending in [false, true] {
            data.sort(4, ascending);
            assert_eq!(data.attempts[0].accuracy, Some(99.0));
            assert_eq!(data.attempts[1].accuracy, None);
        }
    }
}
