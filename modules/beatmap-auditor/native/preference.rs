use crate::{BeatmapAuditorState, Toolbox};
use slint::ComponentHandle;
use std::{
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

fn path(root: &Path, standalone: bool) -> PathBuf {
    root.join(if standalone {
        "beatmap-auditor-standalone-view-v1"
    } else {
        "beatmap-auditor-toolbox-view-v1"
    })
}

fn load(root: &Path, standalone: bool) -> io::Result<bool> {
    if !osu_media::pinned_directory(root) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    match osu_media::read_file(&path(root, standalone), 5) {
        Ok(bytes) => match bytes.as_slice() {
            b"list" => Ok(false),
            b"cards" => Ok(true),
            _ => Err(ErrorKind::InvalidData.into()),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn save(root: &Path, standalone: bool, cards: bool) -> io::Result<()> {
    // Reject links, unexpected contents and non-files before replacing anything.
    load(root, standalone)?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(if cards { b"cards" } else { b"list" })?;
    file.as_file().sync_all()?;
    if !osu_media::pinned_directory(root) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    file.persist(path(root, standalone)).map_err(|e| e.error)?;
    Ok(())
}

pub(super) fn connect(ui: &Toolbox) {
    let state = ui.global::<BeatmapAuditorState>();
    let standalone = ui.get_standalone();
    let root = crate::data_root();
    match root.as_deref().and_then(|dir| load(dir, standalone).ok()) {
        Some(cards) => state.set_cards(cards),
        None => state.set_view_error(true),
    }
    let weak = ui.as_weak();
    state.on_choose_view(move |cards| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<BeatmapAuditorState>();
        state.set_cards(cards);
        state.set_view_error(
            root.as_deref()
                .is_none_or(|dir| save(dir, standalone, cards).is_err()),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_default_and_hosts_restore_independently() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        assert!(!load(&root, false)?);
        save(&root, false, true)?;
        assert!(load(&root, false)?);
        assert!(!load(&root, true)?);
        save(&root, true, true)?;
        save(&root, false, false)?;
        assert!(!load(&root, false)?);
        assert!(load(&root, true)?);
        Ok(())
    }

    #[test]
    fn unexpected_files_are_preserved_and_retry_can_recover() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let target = path(&root, false);
        for bytes in [b"bad".as_slice(), b"cards!"] {
            std::fs::write(&target, bytes)?;
            assert!(load(&root, false).is_err());
            assert!(save(&root, false, true).is_err());
            assert_eq!(std::fs::read(&target)?, bytes);
        }
        std::fs::remove_file(target)?;
        save(&root, false, true)?;
        assert!(load(&root, false)?);
        Ok(())
    }
}
