//! Bounded probes of platform defaults supplied by a trusted desktop host.
//! These return suggestions. They never edit a profile or walk a directory.
use crate::{GameSource, Installation};
use std::{
    collections::HashSet,
    path::{Component, Path, PathBuf},
};

fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix::{Disk, VerbatimDisk};
        if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Disk(_) | VerbatimDisk(_)))
        {
            return false;
        }
    }
    path.is_absolute() && !path.components().any(|c| c == Component::ParentDir)
}

// A moved lazer store leaves storage.ini in the platform's default data folder.
// Follow one explicit FullPath, never a chain of user-controlled redirects.
fn moved(root: &Path) -> Option<PathBuf> {
    let path = osu_media::safe_file(root, Path::new("storage.ini"))?;
    let bytes = osu_media::read_file(&path, 64 * 1024).ok()?;
    let text = std::str::from_utf8(&bytes)
        .ok()?
        .trim_start_matches('\u{feff}');
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let path = Path::new(value.trim());
        (key.trim().eq_ignore_ascii_case("FullPath") && local(path)).then(|| path.to_path_buf())
    })
}

/// Return distinct, usable stable and lazer candidates from known locations.
/// No content is imported. Present the resolved paths before adding any.
#[must_use]
pub fn discover(stable: &[PathBuf], lazer: &[PathBuf]) -> Vec<GameSource> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut offer = |installation: Installation<'_>| {
        if let Ok(source) = installation.resolve()
            && local(Path::new(&source.root))
            && seen.insert(source.id())
        {
            result.push(source);
        }
    };
    for path in stable.iter().take(64).filter(|path| local(path)) {
        offer(Installation::Stable(path, None));
    }
    for path in lazer.iter().take(64).filter(|path| local(path)) {
        if let Ok(root) = osu_media::selected_directory(path)
            && local(&root)
        {
            if let Some(store) = moved(&root) {
                offer(Installation::Lazer(&store));
            }
            offer(Installation::Lazer(&root));
        }
    }
    result
}
