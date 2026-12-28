//! Explicit snapshot export and same-source comparison, without retaining a folder path.
use super::{Run, Session, State, Toolbox};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    sync::{Arc, Mutex},
};

const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    source: String,
    // Keep negligible observations separate so the current preference applies to both sides.
    findings: Vec<(bool, String)>,
}

impl Snapshot {
    pub(super) fn capture(run: &Run) -> Self {
        Self {
            source: run.id.clone(),
            findings: run
                .report
                .issues
                .iter()
                .enumerate()
                .map(|(i, f)| (f.level == "Minor", run.report.describe(i)))
                .collect(),
        }
    }
    pub(super) fn compare(&self, run: &Run, minor: bool) -> Option<String> {
        if self.source != run.id {
            return None;
        }
        let mut previous = BTreeMap::new();
        let mut count = 0;
        for (small, text) in &self.findings {
            if minor || !*small {
                *previous.entry(text.as_str()).or_insert(0usize) += 1;
                count += 1;
            }
        }
        let mut current = 0;
        let mut same = 0;
        for (i, f) in run.report.issues.iter().enumerate() {
            if !minor && f.level == "Minor" {
                continue;
            }
            current += 1;
            if let Some(n) = previous
                .get_mut(run.report.describe(i).as_str())
                .filter(|v| **v > 0)
            {
                *n -= 1;
                same += 1;
            }
        }
        Some(format!(
            "{count} previous  ·  {current} current\n\n{same} matching descriptions\n{} new or changed\n{} absent or changed\n\nMissing evidence, changed tiers and unavailable checks can change the counts. No fixes are inferred.",
            current - same,
            count - same
        ))
    }
    fn save(&self, path: &Path) -> Result<(), &'static str> {
        let dir = path
            .parent()
            .and_then(|p| osu_media::selected_directory(p).ok())
            .ok_or("Choose a local folder.")?;
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            return Err("Choose a new .json file.");
        }
        let bytes = serde_json::to_vec(self).map_err(|_| "Could not encode the snapshot.")?;
        if bytes.len() > MAX_BYTES {
            return Err("Snapshot exceeds 16 MiB.");
        }
        let guard = crate::destination::Guard::new(&dir)?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(&dir).map_err(|_| "Could not create the snapshot.")?;
        tmp.write_all(&bytes)
            .and_then(|()| tmp.as_file().sync_all())
            .map_err(|_| "Could not write the snapshot.")?;
        guard.check(&dir)?;
        tmp.persist_noclobber(dir.join(path.file_name().ok_or("Choose a filename.")?))
            .map_err(|_| "Choose a new filename. Existing files are preserved.")?;
        Ok(())
    }
    fn read(path: &Path, source: &str) -> Result<Self, &'static str> {
        let bytes = osu_media::read_file(path, MAX_BYTES)
            .map_err(|_| "Choose a readable snapshot up to 16 MiB.")?;
        let saved: Self =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid verifier snapshot.")?;
        if saved.source != source {
            return Err("This snapshot belongs to another source.");
        }
        if saved.findings.len() > 8000 {
            return Err("Snapshot exceeds the findings limit.");
        }
        Ok(saved)
    }
}

pub(super) fn choose(ui: &Toolbox, session: Arc<Mutex<Session>>, save: bool) {
    let dialog = rfd::FileDialog::new().add_filter("Verifier snapshot", &["json"]);
    let path = if save {
        dialog.set_file_name("mapset-snapshot.json").save_file()
    } else {
        dialog.pick_file()
    };
    let Some(path) = path else { return };
    let Ok(data) = session.lock() else { return };
    let Some(run) = &data.current else { return };
    let source = run.id.clone();
    let snapshot = save.then(|| Snapshot::capture(run));
    let folder = run.source.clone();
    drop(data);
    let weak = ui.as_weak();
    let s = ui.global::<State>();
    s.set_snapshot_busy(true);
    s.set_status("Processing snapshot…".into());
    let worker = std::thread::Builder::new()
        .name("verifier-snapshot".into())
        .spawn(move || {
            let result = if let Some(snapshot) = snapshot {
                if folder.as_ref().is_some_and(|root| {
                    path.parent()
                        .and_then(|p| osu_media::selected_directory(p).ok())
                        .is_some_and(|d| d.starts_with(root))
                }) {
                    Err("Save the snapshot outside the mapset folder.")
                } else {
                    snapshot.save(&path).map(|()| snapshot)
                }
            } else {
                Snapshot::read(&path, &source)
            };
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let s = ui.global::<State>();
                s.set_snapshot_busy(false);
                let Ok(mut data) = session.lock() else { return };
                if !data.current.as_ref().is_some_and(|run| run.id == source) {
                    return;
                }
                match result {
                    Ok(snapshot) => {
                        data.baseline = Some(snapshot);
                        if s.get_page() == 5 {
                            data.select(&s, 0);
                        }
                        s.set_status(
                            if save {
                                "Snapshot saved and pinned."
                            } else {
                                "Comparing with the selected snapshot."
                            }
                            .into(),
                        );
                    }
                    Err(e) => s.set_status(e.into()),
                }
            });
        });
    if worker.is_err() {
        s.set_snapshot_busy(false);
        s.set_status("Could not start the snapshot worker.".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_is_bound_to_source_and_never_overwrites() {
        let dir = tempfile::tempdir().expect("private test directory");
        let path = dir.path().join("snapshot.json");
        let snapshot = Snapshot {
            source: "example".into(),
            findings: vec![(false, "Warning".into()), (true, "Minor".into())],
        };
        snapshot.save(&path).expect("new snapshot");
        assert!(snapshot.save(&path).is_err());
        assert!(Snapshot::read(&path, "another folder").is_err());
        let saved = Snapshot::read(&path, "example").expect("same source");
        assert_eq!(saved.findings, snapshot.findings);
    }
}
