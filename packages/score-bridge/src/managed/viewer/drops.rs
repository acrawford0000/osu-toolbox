//! One main-window offer at a time. Only the app visible at drop time can use it.
use super::{Managed, Reply, STORAGE, extension};
use crate::managed::skins;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tauri::{DragDropEvent, Emitter, Manager, Window, WindowEvent};

const STALE: &str = "This drop expired. Drop the file again to continue.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Viewer,
    Studio,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Offer {
    Replay { token: u32, name: String },
    Skin { token: u32, name: String },
    Folder { token: u32, name: String },
    Assets { token: u32, names: Vec<String> },
    Unsupported,
}

pub(in crate::managed) enum SkinInput {
    Archive(PathBuf),
    Folder(PathBuf),
    Assets(Vec<PathBuf>),
}

enum Input {
    Replay(PathBuf),
    Skin(SkinInput),
}

pub(in crate::managed) fn check_parent(path: &Path) -> Reply<()> {
    if path.parent().is_some_and(osu_media::pinned_directory) {
        Ok(())
    } else {
        Err("The dropped file’s folder is unavailable or has changed. Drop the file again.")
    }
}

fn classify(mut paths: Vec<PathBuf>, target: Target, token: u32) -> Option<(Offer, Input)> {
    if paths.is_empty()
        || paths.len() > skins::MAX_SELECTION
        || paths.iter().any(|p| check_parent(p).is_err())
    {
        return None;
    }
    if let [path] = paths.as_slice() {
        let name = path.file_name()?.to_string_lossy().into_owned();
        if path.is_dir() {
            if !osu_media::pinned_directory(path) {
                return None;
            }
            return Some((
                Offer::Folder { token, name },
                Input::Skin(SkinInput::Folder(paths.pop()?)),
            ));
        }
        if extension(path, "osr") {
            return Some((Offer::Replay { token, name }, Input::Replay(paths.pop()?)));
        }
        if extension(path, "osk") {
            return Some((
                Offer::Skin { token, name },
                Input::Skin(SkinInput::Archive(paths.pop()?)),
            ));
        }
    }
    if target == Target::Studio {
        let names = skins::asset_drop_names(&paths)?;
        return Some((
            Offer::Assets { token, names },
            Input::Skin(SkinInput::Assets(paths)),
        ));
    }
    None
}

#[derive(Default)]
pub(super) struct Drops {
    active: Option<Target>,
    token: u32,
    pending: Option<(Instant, Input)>,
}

impl Drops {
    fn invalidate(&mut self) {
        self.token = self.token.wrapping_add(1);
        self.pending = None;
    }

    fn activate(&mut self, target: Target, active: bool) {
        // A previous route can finish unmounting after its successor starts.
        if active || self.active == Some(target) {
            self.invalidate();
            self.active = active.then_some(target);
        }
    }

    fn begin(&mut self) -> Option<(Target, u32)> {
        let target = self.active?;
        self.invalidate();
        Some((target, self.token))
    }

    fn finish(&mut self, token: u32, item: Option<(Offer, Input)>) -> Option<Offer> {
        if self.token != token {
            return None;
        }
        let Some((offer, input)) = item else {
            return Some(Offer::Unsupported);
        };
        self.pending = Some((Instant::now(), input));
        Some(offer)
    }

    fn discard(&mut self, token: u32) {
        if self.token == token {
            self.pending = None;
        }
    }

    fn take(&mut self, token: u32) -> Reply<Input> {
        if token != self.token {
            return Err(STALE);
        }
        let (when, input) = self.pending.take().ok_or(STALE)?;
        if when.elapsed() >= Duration::from_secs(60) {
            return Err(STALE);
        }
        Ok(input)
    }

    pub(super) fn replay_for(&mut self, token: u32, studio: bool) -> Reply<PathBuf> {
        let target = if studio {
            Target::Studio
        } else {
            Target::Viewer
        };
        if self.active != Some(target) {
            return Err(STALE);
        }
        self.replay(token)
    }

    pub(super) fn replay(&mut self, token: u32) -> Reply<PathBuf> {
        let Input::Replay(path) = self.take(token)? else {
            return Err(STALE);
        };
        Ok(path)
    }

    pub(super) fn skin(&mut self, token: u32) -> Reply<(PathBuf, bool)> {
        if self.active != Some(Target::Viewer) {
            return Err(STALE);
        }
        match self.take(token)? {
            Input::Skin(SkinInput::Archive(path)) => Ok((path, false)),
            Input::Skin(SkinInput::Folder(path)) => Ok((path, true)),
            Input::Replay(_) | Input::Skin(SkinInput::Assets(_)) => Err(STALE),
        }
    }
}

pub(in crate::managed) fn studio_input(state: &Managed, token: u32) -> Reply<SkinInput> {
    let mut drops = state.viewer.drops.lock().map_err(|_| STORAGE)?;
    if drops.active != Some(Target::Studio) {
        return Err(STALE);
    }
    let Input::Skin(input) = drops.take(token)? else {
        return Err(STALE);
    };
    Ok(input)
}

/// Register the currently visible replay or Studio screen after its listener is ready.
///
/// # Errors
/// Rejects child windows and unavailable sessions.
#[tauri::command]
pub fn viewer_drop_active(
    window: Window,
    state: tauri::State<'_, Managed>,
    studio: bool,
    active: bool,
) -> Reply<()> {
    if window.label() != "main" {
        return Err(STALE);
    }
    let target = if studio {
        Target::Studio
    } else {
        Target::Viewer
    };
    state
        .viewer
        .drops
        .lock()
        .map_err(|_| STORAGE)?
        .activate(target, active);
    Ok(())
}

/// Offer a bounded selection only to the active app in the main window.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event else {
        return;
    };
    let Some(state) = window.try_state::<Managed>() else {
        return;
    };
    let Some((target, token)) = state
        .viewer
        .drops
        .lock()
        .ok()
        .and_then(|mut drops| drops.begin())
    else {
        return;
    };
    let window = window.clone();
    // Reject oversize selections without duplicating their paths. Metadata lookup
    // may touch a sleeping drive, so keep it outside the lock and off the UI thread.
    let paths = (paths.len() <= skins::MAX_SELECTION).then(|| paths.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let candidate = paths.and_then(|paths| classify(paths, target, token));
        let event = match target {
            Target::Viewer => "viewer-drop",
            Target::Studio => "studio-drop",
        };
        if let Some(state) = window.try_state::<Managed>()
            && let Ok(mut drops) = state.viewer.drops.lock()
            && let Some(offer) = drops.finish(token, candidate)
            && window.emit_to("main", event, offer).is_err()
        {
            drops.discard(token);
        }
    });
}

/// Revoke an offer on escape, cancel or navigation. Never revoke a newer drop.
///
/// # Errors
/// Reports unavailable session state.
#[tauri::command]
pub fn viewer_discard(state: tauri::State<'_, Managed>, token: u32) -> Reply<()> {
    state
        .viewer
        .drops
        .lock()
        .map_err(|_| STORAGE)?
        .discard(token);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(unix, windows))]
    #[test]
    fn replacement_folder_links_do_not_retarget_confirmed_drops()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::fs;
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let folder = root.join("Selected");
        let moved = root.join("Moved");
        fs::create_dir(&folder)?;
        fs::write(folder.join("skin.ini"), "[General]\nName: Test")?;
        let asset = folder.join("cursor.png");
        fs::write(&asset, [])?;
        let mut drops = Drops::default();
        drops.activate(Target::Viewer, true);
        let (target, token) = drops.begin().ok_or(STALE)?;
        drops
            .finish(token, classify(vec![folder.clone()], target, token))
            .ok_or(STALE)?;
        check_parent(&asset)?;
        fs::rename(&folder, &moved)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&moved, &folder)?;
        #[cfg(windows)]
        {
            use std::{os::windows::process::CommandExt, process::Command};
            let status = Command::new("powershell.exe")
                .creation_flags(0x0800_0000)
                .env("TEST_JUNCTION", &folder)
                .env("TEST_TARGET", &moved)
                .args(["-NoProfile", "-NonInteractive", "-Command",
                    "New-Item -ItemType Junction -Path $env:TEST_JUNCTION -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"])
                .status()?;
            assert!(status.success());
        }
        assert!(asset.is_file());
        let (path, is_folder) = drops.skin(token)?;
        assert!(super::super::dropped_skin(&path, is_folder).is_err());
        assert!(check_parent(&asset).is_err());
        assert!(classify(vec![asset], Target::Studio, token).is_none());
        Ok(())
    }

    #[test]
    fn drops_are_local_single_use_and_superseded_by_newer_drops()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("replay.OSR");
        let mut drops = Drops::default();
        assert!(drops.begin().is_none());
        drops.activate(Target::Viewer, true);
        assert!(classify(vec![PathBuf::from("untrusted.osr")], Target::Viewer, 0).is_none());
        assert!(classify(vec![root.path().join("song.osu")], Target::Viewer, 0).is_none());
        let (_, first) = drops.begin().ok_or(STALE)?;
        let (target, next) = drops.begin().ok_or(STALE)?;
        assert!(
            drops
                .finish(first, classify(vec![path.clone()], target, first))
                .is_none()
        );
        let offer = drops
            .finish(next, classify(vec![path.clone()], target, next))
            .ok_or(STALE)?;
        assert_eq!(
            serde_json::to_value(offer)?,
            serde_json::json!({"kind":"replay","name":"replay.OSR","token":next})
        );
        drops.discard(first);
        assert!(drops.replay(first).is_err());
        assert_eq!(drops.replay(next)?, path);
        assert!(drops.replay(next).is_err());
        let (_, skin) = drops.begin().ok_or(STALE)?;
        drops.finish(
            skin,
            classify(vec![root.path().join("custom.OSK")], target, skin),
        );
        assert!(drops.replay(skin).is_err());
        let (_, folder) = drops.begin().ok_or(STALE)?;
        drops.finish(
            folder,
            classify(vec![root.path().to_owned()], target, folder),
        );
        assert_eq!(drops.skin(folder)?, (root.path().to_owned(), true));
        let (_, cancel) = drops.begin().ok_or(STALE)?;
        drops.finish(cancel, classify(vec![path.clone()], target, cancel));
        drops.discard(cancel);
        assert!(drops.replay(cancel).is_err());
        let (_, expired) = drops.begin().ok_or(STALE)?;
        drops.finish(expired, classify(vec![path.clone()], target, expired));
        drops.pending.as_mut().ok_or(STALE)?.0 -= Duration::from_secs(61);
        assert!(drops.replay(expired).is_err());
        let (_, replay) = drops.begin().ok_or(STALE)?;
        drops.finish(replay, classify(vec![path], target, replay));
        assert!(drops.skin(replay).is_err());
        Ok(())
    }

    #[test]
    fn studio_drops_reject_mixed_batches_and_expire_on_navigation()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let replay = root.path().join("play.osr");
        let art = root.path().join("cursor.PNG");
        let sound = root.path().join("hit.wav");
        let mut drops = Drops::default();
        drops.activate(Target::Studio, true);
        let (studio, token) = drops.begin().ok_or(STALE)?;
        drops.finish(token, classify(vec![replay.clone()], studio, token));
        assert!(drops.replay_for(token, false).is_err());
        assert_eq!(drops.replay_for(token, true)?, replay);
        assert!(classify(vec![art.clone()], Target::Viewer, token).is_none());
        assert!(classify(vec![art.clone(); 129], studio, token).is_none());
        assert!(classify(vec![root.path().join("animation.gif")], studio, token).is_none());
        let (_, assets) = drops.begin().ok_or(STALE)?;
        let batch = vec![art.clone(), sound];
        drops.finish(assets, classify(batch.clone(), studio, assets));
        assert!(drops.skin(assets).is_err());
        assert!(
            matches!(drops.take(assets)?, Input::Skin(SkinInput::Assets(paths)) if paths == batch)
        );
        assert!(drops.take(assets).is_err());
        let (_, pending) = drops.begin().ok_or(STALE)?;
        drops.finish(pending, classify(vec![replay.clone()], studio, pending));
        let (_, mixed) = drops.begin().ok_or(STALE)?;
        assert!(matches!(
            drops.finish(mixed, classify(vec![art, replay.clone()], studio, mixed)),
            Some(Offer::Unsupported)
        ));
        assert!(drops.replay(pending).is_err());
        assert!(drops.take(mixed).is_err());
        let (_, loading) = drops.begin().ok_or(STALE)?;
        drops.activate(Target::Viewer, true);
        drops.activate(Target::Studio, false);
        assert!(
            drops
                .finish(loading, classify(vec![replay], studio, loading))
                .is_none()
        );
        assert!(matches!(drops.begin(), Some((Target::Viewer, _))));
        drops.activate(Target::Viewer, false);
        assert!(drops.begin().is_none());
        Ok(())
    }
}
