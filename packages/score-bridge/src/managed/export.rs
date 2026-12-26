//! Native-only protection for user-selected output folders.
use super::{FolderRegistry, Reply, STORAGE, safe_error};
use std::path::{Path, PathBuf};
use tauri::{Manager, Window};

pub(super) fn protected(registry: &FolderRegistry, window: &Window) -> Reply<Vec<PathBuf>> {
    let mut protected = Vec::new();
    let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
    protected.push(toolbox_storage::shared_home(&home));
    protected.push(home);
    for source in registry.sources().map_err(safe_error(STORAGE))? {
        protected.push(source.root.into());
        protected.extend(source.songs.into_iter().map(PathBuf::from));
    }
    Ok(protected)
}
pub(super) fn within(dir: &Path, root: &Path) -> bool {
    dir.starts_with(root)
        || root
            .canonicalize()
            .is_ok_and(|resolved| dir.starts_with(resolved))
        || same_file::Handle::from_path(root).is_ok_and(|protected| {
            dir.ancestors().any(|parent| {
                osu_media::matches_directory(root, parent)
                    || same_file::Handle::from_path(parent).is_ok_and(|actual| actual == protected)
            })
        })
}

pub(super) fn restricted(directory: &Path, protected: &[PathBuf]) -> bool {
    protected.iter().any(|root| within(directory, root))
        || directory.ancestors().any(|path| {
            ["osu!.db", "scores.db", "client.realm"]
                .iter()
                .any(|name| path.join(name).is_file())
        })
}
