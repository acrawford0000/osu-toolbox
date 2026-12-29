//! Per-window replay preferences shared by the two native hosts.
use crate::{Toolbox, bindings::ViewerOptions};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
    time::Duration,
};

const FILE: &str = "viewer-options-v1.json";
const UNAVAILABLE: &str = "Could not load viewer options. Changes apply to this window only.";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    master: f32,
    music: f32,
    hits: f32,
    muted: bool,
    dim: f32,
    #[serde(default)]
    renderer: i32,
    #[serde(default)]
    unlimited: bool,
    quality: f32,
    cursor_size: f32,
    trails: bool,
    #[serde(default = "enabled")]
    flying_notes: bool,
    show_keys: bool,
    show_score: bool,
    show_hud: bool,
    mania_speed: i32,
}

fn enabled() -> bool {
    true
}

impl Settings {
    fn capture(ui: &Toolbox) -> Self {
        let v = ui.global::<ViewerOptions>();
        Self {
            master: v.get_master(),
            music: v.get_music(),
            hits: v.get_hits(),
            muted: v.get_muted(),
            dim: v.get_dim(),
            renderer: v.get_renderer(),
            unlimited: v.get_unlimited(),
            quality: v.get_quality(),
            cursor_size: v.get_cursor_size(),
            trails: v.get_trails(),
            flying_notes: v.get_flying_notes(),
            show_keys: v.get_show_keys(),
            show_score: v.get_show_score(),
            show_hud: v.get_show_hud(),
            mania_speed: v.get_mania_speed(),
        }
    }

    fn apply(self, ui: &Toolbox) {
        let v = ui.global::<ViewerOptions>();
        v.set_master(self.master);
        v.set_music(self.music);
        v.set_hits(self.hits);
        v.set_muted(self.muted);
        v.set_dim(self.dim);
        v.set_renderer(self.renderer);
        v.set_unlimited(self.unlimited);
        v.set_quality(self.quality);
        v.set_cursor_size(self.cursor_size);
        v.set_trails(self.trails);
        v.set_flying_notes(self.flying_notes);
        v.set_show_keys(self.show_keys);
        v.set_show_score(self.show_score);
        v.set_show_hud(self.show_hud);
        v.set_mania_speed(self.mania_speed);
    }

    fn validate(self) -> io::Result<Self> {
        if [self.master, self.music, self.hits, self.dim]
            .into_iter()
            .all(|value| (0.0..=1.0).contains(&value))
            && (0..=3).contains(&self.renderer)
            && [0.5, 0.75, 1.0].contains(&self.quality)
            && (0.4..=2.0).contains(&self.cursor_size)
            && (0..=40).contains(&self.mania_speed)
        {
            Ok(self)
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    }
}

fn load(root: &Path) -> io::Result<Option<Settings>> {
    if !osu_media::pinned_directory(root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    match osu_media::read_file(&root.join(FILE), 4096) {
        Ok(bytes) => serde_json::from_slice::<Settings>(&bytes)?
            .validate()
            .map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn startup_renderer(root: &Path) -> i32 {
    load(root)
        .ok()
        .flatten()
        .map_or(0, |settings| settings.renderer)
}

// Lock a separate file so replacing the JSON does not invalidate the lock.
// Only write local changes. Concurrent edits of the same field use the last edit.
fn save(root: &Path, previous: Settings, next: Settings) -> io::Result<()> {
    next.validate()?;
    if !osu_media::pinned_directory(root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let lock = root.join("viewer-options-v1.lock");
    let guard = crate::preferences::open_lock(&lock)?;
    guard.try_lock()?;
    let mut disk = serde_json::to_value(load(root)?.unwrap_or(previous))?;
    let before = serde_json::to_value(previous)?;
    let serde_json::Value::Object(fields) = serde_json::to_value(next)? else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    for (key, value) in fields {
        if before[&key] != value {
            disk[key] = value;
        }
    }
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    tmp.write_all(&serde_json::to_vec(&disk)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(root.join(FILE))?;
    Ok(())
}

struct Session {
    ui: slint::Weak<Toolbox>,
    root: PathBuf,
    saved: Settings,
    pending: Option<(Settings, JoinHandle<io::Result<()>>)>,
}

impl Session {
    fn finish(&mut self) -> io::Result<()> {
        if let Some((sent, worker)) = self.pending.take() {
            worker
                .join()
                .map_err(|_| io::Error::other("viewer options writer stopped"))??;
            self.saved = sent;
        }
        Ok(())
    }

    fn poll(&mut self, ui: &Toolbox) -> io::Result<()> {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, worker)| !worker.is_finished())
        {
            return Ok(());
        }
        self.finish()?;
        let next = Settings::capture(ui);
        if self.saved != next {
            let root = self.root.clone();
            let previous = self.saved;
            let worker = thread::Builder::new()
                .name("viewer-options".into())
                .spawn(move || save(&root, previous, next))?;
            self.pending = Some((next, worker));
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.finish().is_err() {
            eprintln!("Could not complete the viewer options write.");
        }
        if let Some(ui) = self.ui.upgrade() {
            let next = Settings::capture(&ui);
            if next != self.saved && save(&self.root, self.saved, next).is_err() {
                eprintln!("Could not save viewer options on exit.");
            }
        }
    }
}

/// Restore before starting playback. Drop the returned timer before the window
/// handle so the last edit can be flushed even when the user immediately exits.
pub fn connect(ui: &crate::Toolbox) -> slint::Timer {
    let timer = Timer::default();
    let v = ui.global::<ViewerOptions>();
    let Some(root) = crate::data_root() else {
        v.set_storage_status(UNAVAILABLE.into());
        return timer;
    };
    match load(&root) {
        Ok(Some(settings)) => settings.apply(ui),
        Ok(None) => (),
        Err(_) => {
            v.set_storage_status(UNAVAILABLE.into());
            return timer;
        }
    }
    v.set_original_renderer(v.get_renderer());
    let mut session = Session {
        ui: ui.as_weak(),
        root,
        saved: Settings::capture(ui),
        pending: None,
    };
    let mut retry_ticks = 0;
    timer.start(TimerMode::Repeated, Duration::from_millis(400), move || {
        let Some(ui) = session.ui.upgrade() else {
            return;
        };
        let v = ui.global::<ViewerOptions>();
        if retry_ticks > 0 {
            retry_ticks -= 1;
            return;
        }
        if session.poll(&ui).is_err() {
            retry_ticks = 12;
            v.set_storage_status("Could not save viewer options. Retrying…".into());
        } else if session.pending.is_none() && !v.get_storage_status().is_empty() {
            v.set_storage_status(Default::default());
        }
    });
    timer
}

#[cfg(test)]
mod tests {
    use super::*;

    const INITIAL: Settings = Settings {
        master: 0.7,
        music: 0.8,
        hits: 0.25,
        muted: false,
        dim: 0.55,
        renderer: 0,
        unlimited: false,
        quality: 1.0,
        cursor_size: 1.0,
        trails: true,
        flying_notes: true,
        show_keys: true,
        show_score: true,
        show_hud: true,
        mania_speed: 0,
    };

    #[test]
    fn renderer_startup_defaults_and_restores_preferences() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let mut legacy = serde_json::to_value(INITIAL)?;
        let object = legacy.as_object_mut().expect("settings object");
        object.remove("renderer");
        object.remove("unlimited");
        object.remove("flying_notes");
        std::fs::write(root.join(FILE), serde_json::to_vec(&legacy)?)?;
        assert_eq!(load(&root)?, Some(INITIAL));
        let mut prior = INITIAL;
        for renderer in [1, 2, 3, 0] {
            let next = Settings {
                renderer,
                flying_notes: renderer == 0,
                unlimited: renderer == 2,
                ..INITIAL
            };
            save(&root, prior, next)?;
            assert_eq!(load(&root)?, Some(next));
            assert_eq!(startup_renderer(&root), renderer);
            prior = next;
        }
        assert!(
            save(
                &root,
                prior,
                Settings {
                    renderer: 4,
                    ..INITIAL
                }
            )
            .is_err()
        );
        assert_eq!(load(&root)?, Some(INITIAL));
        Ok(())
    }

    #[test]
    fn viewer_options_merge_independent_windows() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        assert_eq!(load(&root)?, None);
        let muted = Settings {
            muted: true,
            ..INITIAL
        };
        save(&root, INITIAL, muted)?;
        let display = Settings {
            quality: 0.5,
            cursor_size: 2.0,
            mania_speed: 40,
            ..INITIAL
        };
        save(&root, INITIAL, display)?;
        assert_eq!(
            load(&root)?,
            Some(Settings {
                muted: true,
                ..display
            })
        );
        Ok(())
    }

    #[test]
    fn viewer_options_reject_invalid_values_and_preserve_unreadable_files() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        for invalid in [
            Settings {
                master: f32::NAN,
                ..INITIAL
            },
            Settings {
                dim: -0.1,
                ..INITIAL
            },
            Settings {
                cursor_size: 0.0,
                ..INITIAL
            },
            Settings {
                quality: 0.8,
                ..INITIAL
            },
            Settings {
                mania_speed: 41,
                ..INITIAL
            },
        ] {
            assert!(save(&root, INITIAL, invalid).is_err());
        }
        for bytes in [b"{".as_slice(), &[b' '; 4097]] {
            std::fs::write(root.join(FILE), bytes)?;
            assert!(load(&root).is_err());
            assert!(
                save(
                    &root,
                    INITIAL,
                    Settings {
                        muted: true,
                        ..INITIAL
                    }
                )
                .is_err()
            );
            assert_eq!(std::fs::read(root.join(FILE))?, bytes);
        }
        Ok(())
    }
}
