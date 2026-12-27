//! The webview cannot choose the program, arguments, or working directory.
use super::{GUIDE, Path, PathBuf, Reply, SETUP};

const CLIENT: &str = "Select the local osu!.exe in your separate tournament folder.";
const SEPARATE: &str = "Use a fresh folder outside your game library, or the separate client with Host setup.txt and tournament.cfg.";

pub(super) fn client(path: &Path, protected: &[PathBuf]) -> Reply<bool> {
    let folder = path.parent().ok_or(CLIENT)?;
    if path
        .file_name()
        .is_none_or(|name| !name.eq_ignore_ascii_case("osu!.exe"))
        || !osu_media::pinned_directory(folder)
        || path.to_str().is_none_or(|s| {
            s.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        })
    {
        return Err(CLIENT);
    }
    let exe = osu_media::safe_file(folder, path).ok_or(CLIENT)?;
    if protected
        .iter()
        .any(|root| crate::managed::export::within(folder, root))
    {
        return Err(SEPARATE);
    }
    let prepared = osu_media::read_file(&folder.join(GUIDE), 4096)
        .is_ok_and(|text| text.starts_with(SETUP.as_bytes()))
        && osu_media::safe_file(folder, Path::new("tournament.cfg")).is_some();
    // Even an unregistered everyday client can share the same launcher name.
    // The first run must be from an empty folder with just the copied program.
    if !prepared
        && (crate::managed::export::restricted(folder, &[])
            || std::fs::read_dir(folder).map_err(|_| CLIENT)?.any(|item| {
                !item.is_ok_and(|entry| entry.file_name().eq_ignore_ascii_case("osu!.exe"))
            }))
    {
        return Err(SEPARATE);
    }
    let mut magic = osu_media::open_file(&exe).map_err(|_| CLIENT)?;
    let mut header = [0; 2];
    std::io::Read::read_exact(&mut magic, &mut header).map_err(|_| CLIENT)?;
    if &header != b"MZ" {
        return Err(CLIENT);
    }
    Ok(prepared)
}

#[cfg(windows)]
pub(super) async fn choose(window: tauri::Window) -> Reply<bool> {
    use crate::managed::{LOCAL_ONLY, PICKER_BUSY, export, folders};
    use std::{
        path::{Component, Prefix},
        process::Command,
    };
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    folders(window, |registry, state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Choose osu!.exe in your separate tournament installation")
            .add_filter("osu!stable", &["exe"])
            .blocking_pick_file()
        else {
            return Ok(false);
        };
        let path = file.into_path().map_err(|_| LOCAL_ONLY)?;
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return Err(CLIENT);
        };
        if !matches!(prefix.kind(), Prefix::Disk(_)) {
            return Err(CLIENT);
        }
        let protected = export::protected(registry, window)?;
        let prepared = client(&path, &protected)?;
        // Keep this regular file pinned against replacement through the
        // confirmation and Windows process creation.
        let _selected = osu_media::open_file(&path).map_err(|_| CLIENT)?;
        let step = if prepared {
            "Open osu!tourney with this folder's tournament.cfg?"
        } else {
            "Start a separate installation for sign-in? Sign in inside osu!, remember your details and exit before copying the host files."
        };
        let question = format!(
            "{step}\n\n{}\n\nOnly run an official copy you trust. The game can update and change files in this folder.",
            path.display()
        );
        if !window.dialog()
            .message(question)
            .title("Confirm osu!stable launch")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNo)
            .parent(window)
            .blocking_show()
        {
            return Ok(false);
        }
        if client(&path, &protected)? != prepared {
            return Err("The installation changed. Select the tournament client again.");
        }
        let mut child = Command::new(&path)
            .current_dir(path.parent().ok_or(CLIENT)?)
            .spawn()
            .map_err(|_| "Could not start the selected osu!stable client.")?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(true)
    })
    .await
}
