//! Local saved moments for the active Replay Viewer chart and ruleset.
use crate::{
    Player, Toolbox,
    bindings::{Bookmarks, SavedMoment},
};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, ModelRc};
use std::{
    io::{self, Write},
    path::Path,
    rc::Rc,
    sync::mpsc::{self, SyncSender},
    thread,
};

const FILE: &str = "viewer-bookmarks-v1.json";
const MAX_BYTES: usize = 2 << 20;
const MAX_MARKS: usize = 4096;
const MAX_TIME: i32 = 86_400_000;
const FAILED: &str = "Could not save bookmarks. Check local storage and try again.";

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
struct Chart {
    hash: String,
    mode: u8,
}

impl Chart {
    fn valid(&self) -> bool {
        self.mode < 4
            && self.hash.len() == 32
            && self
                .hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    chart: Chart,
    time: i32,
    note: String,
}

fn stamp(ms: i32) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}

fn label(text: &str, time: i32) -> String {
    let clean: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect();
    if clean.trim().is_empty() {
        stamp(time)
    } else {
        clean.trim().to_owned()
    }
}

fn validate(marks: &[Mark]) -> io::Result<()> {
    if marks.len() > MAX_MARKS
        || !marks.iter().all(|m| {
            m.chart.valid() && (0..=MAX_TIME).contains(&m.time) && m.note == label(&m.note, m.time)
        })
        || !marks
            .windows(2)
            .all(|w| (&w[0].chart, w[0].time) < (&w[1].chart, w[1].time))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

enum Edit {
    Load,
    Save(i32, String),
    Remove(i32),
}

// Both hosts re-read under the same lock. Never replace unreadable or invalid data.
fn update(root: &Path, chart: &Chart, edit: Edit) -> io::Result<Vec<Mark>> {
    if !chart.valid() || !osu_media::pinned_directory(root) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = root.join(FILE);
    let guard = crate::preferences::open_lock(&root.join("viewer-bookmarks-v1.lock"))?;
    guard.try_lock()?;
    let mut marks: Vec<Mark> = match osu_media::read_file(&path, MAX_BYTES) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e),
    };
    validate(&marks)?;
    if let Edit::Save(time, _) | Edit::Remove(time) = &edit {
        marks.retain(|m| &m.chart != chart || m.time != *time);
        if let Edit::Save(time, note) = edit {
            marks.push(Mark {
                chart: chart.clone(),
                time,
                note,
            });
            marks.sort_unstable_by(|a, b| (&a.chart, a.time).cmp(&(&b.chart, b.time)));
        }
        validate(&marks)?;
        let bytes = serde_json::to_vec(&marks)?;
        if bytes.len() > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
    }
    marks.retain(|m| &m.chart == chart);
    Ok(marks)
}

struct Job {
    generation: i32,
    chart: Chart,
    edit: Edit,
}

impl Job {
    fn run(self, root: Option<&Path>, ui: &slint::Weak<Toolbox>) {
        let saved = match &self.edit {
            Edit::Save(time, _) => Some(format!("Bookmark saved at {}", stamp(*time))),
            _ => None,
        };
        let loading = matches!(self.edit, Edit::Load);
        let result = root
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
            .and_then(|root| update(root, &self.chart, self.edit));
        let _ = ui.upgrade_in_event_loop(move |ui| {
            let b = ui.global::<Bookmarks>();
            if b.get_generation() != self.generation {
                return;
            }
            b.set_pending(b.get_pending() - 1);
            let message = match result {
                Ok(marks) => {
                    let rows: Vec<_> = marks
                        .into_iter()
                        .map(|m| SavedMoment {
                            time: m.time,
                            stamp: stamp(m.time).into(),
                            note: m.note.into(),
                        })
                        .collect();
                    b.set_moments(ModelRc::from(rows.as_slice()));
                    if let Some(saved) = saved.as_deref() {
                        b.set_draft(Default::default());
                        saved
                    } else if loading {
                        ""
                    } else {
                        "Bookmark removed."
                    }
                }
                Err(_) if loading => {
                    "Could not load bookmarks. Check local storage and reopen the chart."
                }
                Err(_) => FAILED,
            };
            b.set_notice(message.into());
            if !loading && !ui.global::<Player>().get_loading() {
                ui.global::<Player>().set_status(message.into());
            }
        });
    }
}

/// Own the serial disk worker for the lifetime of this viewer.
pub(crate) struct Store {
    tx: Option<Rc<SyncSender<Job>>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Store {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Store {
    pub(crate) fn new(ui: &Toolbox) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Job>(8);
        let weak = ui.as_weak();
        let root = crate::data_root();
        let worker = thread::Builder::new()
            .name("viewer-bookmarks".into())
            .spawn(move || {
                for job in rx {
                    job.run(root.as_deref(), &weak);
                }
            })
            .ok();
        Self {
            tx: Some(Rc::new(tx)),
            worker,
        }
    }

    pub(crate) fn select(&self, ui: &Toolbox, hash: &str, mode: u8) {
        let b = ui.global::<Bookmarks>();
        let generation = b.get_generation().wrapping_add(1);
        b.set_generation(generation);
        b.set_moments(Default::default());
        b.set_draft(Default::default());
        b.set_notice(Default::default());
        b.set_pending(0);
        let chart = Chart {
            hash: if hash.is_empty() {
                // The built-in sample is the only session without a file hash.
                format!(
                    "{:x}",
                    md5::compute(include_bytes!(
                        "../../../crates/replay-renderer/src/demo.osu"
                    ))
                )
            } else {
                hash.to_ascii_lowercase()
            },
            mode,
        };
        let Some(tx) = self.tx.as_ref().map(Rc::downgrade) else {
            return;
        };
        let weak = ui.as_weak();
        let send = move |edit| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let b = ui.global::<Bookmarks>();
            if b.get_generation() != generation {
                return;
            }
            if tx.upgrade().is_some_and(|tx| {
                tx.try_send(Job {
                    generation,
                    chart: chart.clone(),
                    edit,
                })
                .is_ok()
            }) {
                b.set_pending(b.get_pending() + 1);
            } else {
                let message = "Bookmarks unavailable. Reopen the chart to retry.";
                b.set_notice(message.into());
                ui.global::<Player>().set_status(message.into());
            }
        };
        send(Edit::Load);
        let add = send.clone();
        let weak = ui.as_weak();
        b.on_add(move |note| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let p = ui.global::<Player>();
            let time = p.get_time().round();
            if p.get_ready() && (0.0..=MAX_TIME as f32).contains(&time) {
                let time = time as i32;
                add(Edit::Save(time, label(&note, time)));
            }
        });
        let weak = ui.as_weak();
        b.on_remove(move |time| {
            if weak
                .upgrade()
                .is_some_and(|ui| ui.global::<Player>().get_ready())
            {
                send(Edit::Remove(time));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn chart(id: char, mode: u8) -> Chart {
        Chart {
            hash: id.to_string().repeat(32),
            mode,
        }
    }

    #[test]
    fn bookmarks_reload_in_order_replace_and_remove_only_on_exact_chart() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let a = chart('a', 0);
        let b = chart('b', 0);
        let converted = chart('a', 3);
        for key in [&a, &b, &converted] {
            assert!(update(&root, key, Edit::Load)?.is_empty());
            update(&root, key, Edit::Save(62003, "first".into()))?;
        }
        update(&root, &a, Edit::Save(0, "start".into()))?;
        update(&root, &a, Edit::Save(62003, "edited".into()))?;
        let marks = update(&root, &a, Edit::Load)?;
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].time, 0);
        assert_eq!(marks[1].note, "edited");
        update(&root, &a, Edit::Remove(62003))?;
        assert_eq!(update(&root, &a, Edit::Load)?.len(), 1);
        for key in [&b, &converted] {
            assert_eq!(update(&root, key, Edit::Load)?[0].note, "first");
        }
        Ok(())
    }

    #[test]
    fn bookmarks_reject_corruption_oversize_and_invalid_edits_without_overwrite() -> io::Result<()>
    {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let path = root.join(FILE);
        let key = chart('c', 1);
        update(&root, &key, Edit::Save(10, "ok".into()))?;
        let original = fs::read(&path)?;
        for edit in [
            Edit::Save(-1, "bad".into()),
            Edit::Save(0, "x".repeat(101)),
            Edit::Save(MAX_TIME + 1, "late".into()),
        ] {
            assert!(update(&root, &key, edit).is_err());
            assert_eq!(fs::read(&path)?, original);
        }
        for invalid in [
            b"broken".to_vec(),
            vec![b' '; MAX_BYTES + 1],
            serde_json::to_vec(&[Mark {
                chart: chart('z', 0),
                time: 42,
                note: "hidden".into(),
            }])?,
        ] {
            fs::write(&path, &invalid)?;
            assert!(update(&root, &key, Edit::Remove(10)).is_err());
            assert_eq!(fs::read(&path)?, invalid);
        }
        Ok(())
    }

    #[test]
    fn bookmarks_trim_and_bound_unicode_notes_and_format_times() {
        assert_eq!(label("  \n", 62003), "01:02.003");
        assert_eq!(label("  hi\tthere  ", 0), "hithere");
        assert_eq!(label(&"あ".repeat(101), 0), "あ".repeat(100));
    }
}
