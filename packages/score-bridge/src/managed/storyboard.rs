//! Save editor projects, subtitles and storyboards. File and ZIP paths never come from IPC.
use super::{LOCAL_ONLY, PICKER_BUSY, Reply, export, folders, skins};
use score_engine::storyboard::Storyboard;
use std::{io::ErrorKind, path::PathBuf};
use tauri::{
    Window,
    ipc::{InvokeBody, Request},
};
use tauri_plugin_dialog::DialogExt;

const OUTPUT: &str =
    "Could not save. Choose a new name in a writable folder outside osu! and Toolbox.";
static EXPORT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

fn save(output: &Storyboard<'_>, mut path: PathBuf, protected: &[PathBuf]) -> Reply<()> {
    let ext = output.extension();
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    let name = path.file_name().and_then(|s| s.to_str()).ok_or(OUTPUT)?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        || name.contains('\\')
        || skins::asset_name(name).is_err()
    {
        return Err(match ext {
            "json" => "Choose a valid new filename ending in .json.",
            "srt" => "Choose a valid new filename ending in .srt.",
            _ => "Choose a valid new filename ending in .zip.",
        });
    }
    let dir =
        osu_media::selected_directory(path.parent().ok_or(LOCAL_ONLY)?).map_err(|_| OUTPUT)?;
    if export::restricted(&dir, protected) {
        return Err(OUTPUT);
    }
    let target = dir.join(name);
    let mut temporary = tempfile::NamedTempFile::new_in(&dir).map_err(|_| OUTPUT)?;
    output.write(temporary.as_file_mut())?;
    temporary.as_file().sync_all().map_err(|_| OUTPUT)?;
    if !osu_media::pinned_directory(&dir) {
        return Err(OUTPUT);
    }
    temporary.persist_noclobber(target).map_err(|err| {
        if err.error.kind() == ErrorKind::AlreadyExists {
            "File already exists. Choose a new name."
        } else {
            OUTPUT
        }
    })?;
    Ok(())
}

/// Open Save As for a validated project, subtitle file or ZIP. False means cancelled.
///
/// # Errors
/// Rejects concurrent requests, unsupported content, unsafe folders and existing files.
/// No filesystem path is accepted from or returned to the webview.
#[tauri::command]
pub async fn storyboard_save(window: Window, request: Request<'_>) -> Reply<bool> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Choose a valid storyboard export.");
    };
    Storyboard::check_size(bytes)?;
    let permit = EXPORT.try_acquire().map_err(|_| PICKER_BUSY)?;
    let bytes = bytes.clone();
    folders(window, move |registry, state, window| {
        let _permit = permit;
        let _dialog = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let output = Storyboard::parse(&bytes)?;
        let ext = output.extension();
        let title = match ext {
            "json" => "Save a new lyric project",
            "srt" => "Save new SRT subtitles",
            _ => "Save a new storyboard ZIP",
        };
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title(title)
            .add_filter(title, &[ext])
            .set_file_name(format!("lyric-storyboard.{ext}"))
            .blocking_save_file()
        else {
            return Ok(false);
        };
        save(
            &output,
            file.into_path().map_err(|_| LOCAL_ONLY)?,
            &export::protected(registry, window)?,
        )?;
        Ok(true)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PROJECT: &[u8]=br##"{"version":1,"source":"[00:00]Lift","offset":"-","tail":"3000","style":"fade","position":"bottom","color":"#ffffff"}"##;

    #[test]
    fn subtitles_keep_save_guards() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let output = Storyboard::parse(b"SRT\n[[50,150,\"A\"]]")?;
        assert!(save(&output, root.join("copy.zip"), &[]).is_err());
        assert!(save(&output, root.join("copy"), &[root.to_owned()]).is_err());
        save(&output, root.join("copy"), &[])?;
        assert!(save(&output, root.join("copy.srt"), &[]).is_err());
        assert_eq!(
            fs::read(root.join("copy.srt"))?,
            b"1\r\n00:00:00,050 --> 00:00:00,150\r\nA\r\n\r\n"
        );
        Ok(())
    }
    #[test]
    fn project_round_trip_does_not_replace_files_or_accept_paths()
    -> Result<(), Box<dyn std::error::Error>> {
        let temporary = tempfile::tempdir()?;
        let root = temporary.path();
        let output = Storyboard::parse(PROJECT)?;
        save(&output, root.join("draft"), &[])?;
        let path = root.join("draft.json");
        assert_eq!(fs::read(&path)?, PROJECT);
        fs::write(&path, b"previous draft")?;
        assert!(save(&output, path.clone(), &[]).is_err());
        assert_eq!(fs::read(path)?, b"previous draft");
        for name in [
            "item.zip",
            "item.exe",
            "bad:stream.json",
            "NUL.json",
            "a.json.",
        ] {
            assert!(save(&output, root.join(name), &[]).is_err());
        }
        assert!(save(&output, root.join("missing").join("new.json"), &[]).is_err());
        assert_eq!(fs::read_dir(root)?.count(), 1);
        let mut project: serde_json::Value = serde_json::from_slice(PROJECT)?;
        project["path"] = "draft.json".into();
        assert!(Storyboard::parse(&serde_json::to_vec(&project)?).is_err());
        let mut large = PROJECT.to_vec();
        large.resize((1 << 20) + 1, b' ');
        assert!(Storyboard::parse(&large).is_err());
        Ok(())
    }
    #[test]
    fn protected_roots_and_unregistered_game_markers_prevent_writes()
    -> Result<(), Box<dyn std::error::Error>> {
        let temporary = tempfile::tempdir()?;
        let root = temporary.path();
        let sub = root.join("nested");
        fs::create_dir(&sub)?;
        let output = Storyboard::parse(PROJECT)?;
        assert!(save(&output, sub.join("draft"), &[root.to_owned()]).is_err());
        #[cfg(unix)]
        {
            let alias = root.join("alias");
            std::os::unix::fs::symlink(&sub, &alias)?;
            assert!(save(&output, alias.join("linked"), std::slice::from_ref(&sub)).is_err());
        }
        fs::write(root.join("client.realm"), b"")?;
        assert!(save(&output, sub.join("draft"), &[]).is_err());
        assert_eq!(fs::read_dir(sub)?.count(), 0);
        Ok(())
    }
}
