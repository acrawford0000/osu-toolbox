//! Audit indexed references without opening a fallback copy or decoding music.
use super::{Entry, GameSource, Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Clear,
    Missing,
    Unchecked,
}

/// Only trust a stable reference beneath this occurrence's own folder, or
/// the exact content-addressed object named by the indexed Realm mapping.
pub(super) fn reference(root: &Path, map: &Path, path: &Path, lazer: bool) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    if lazer {
        let key = path.file_name()?.to_str()?;
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let expected = root.join(&key[..1]).join(&key[..2]).join(key);
        return (expected == path).then_some(expected);
    }
    let parent = map.parent()?;
    let suffix = path.strip_prefix(parent).ok()?;
    let relative = osu_media::relative_asset(suffix.to_str()?)?;
    if relative != suffix || relative.components().count() > 64 {
        return None;
    }
    // Windows device names and wildcards cannot identify regular audio
    // files consistently, even when the map came from a different OS.
    for component in relative.iter() {
        let part = component.to_str()?;
        let stem = part.split('.').next()?.trim_end().to_ascii_uppercase();
        if part.contains(['*', '?', '<', '>', '|'])
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || stem
                .strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT"))
                .is_some_and(|n| {
                    matches!(n, "¹" | "²" | "³") || n.len() == 1 && n.as_bytes()[0].is_ascii_digit()
                })
        {
            return None;
        }
    }
    Some(parent.join(relative))
}

pub(super) fn check(item: &Entry, folder: &GameSource) -> Check {
    let Some(path) = &item.audio else {
        return Check::Unchecked;
    };
    let root = item.root.as_path();
    if !folder.available() || !osu_media::pinned_directory(root) {
        return Check::Unchecked;
    }
    if osu_media::safe_file(root, path).is_some() {
        return Check::Clear;
    }
    // The lazer grant can omit the Windows verbatim prefix. Rebase only
    // the validated suffix, never canonicalize an untrusted target.
    let Some(leaf) = path
        .strip_prefix(root)
        .ok()
        .and_then(|suffix| osu_media::directory(root).map(|base| base.join(suffix)))
    else {
        return Check::Unchecked;
    };
    if osu_media::missing_indexed_file(root, &leaf) && folder.available() {
        Check::Missing
    } else {
        Check::Unchecked
    }
}
