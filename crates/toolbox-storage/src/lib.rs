//! One data home for trusted desktop applications, without sharing their WebViews.
use std::path::{Path, PathBuf};
use tokio::sync::{RwLock, RwLockReadGuard};

/// Hosts which may have imported scores before the shared store shipped.
pub const SCORE_HOSTS: [&str; 2] = [
    "dev.acrawford.osu-toolbox",
    "dev.acrawford.osu-toolbox.score-explorer",
];

/// Resolve a native application data path. Unknown bundle IDs stay isolated.
/// ```
/// use toolbox_storage::{shared_home, SCORE_HOSTS};
/// let home = std::path::Path::new("test-root");
/// assert_eq!(shared_home(&home.join(SCORE_HOSTS[0])), shared_home(&home.join(SCORE_HOSTS[1])));
/// ```
pub fn shared_home(home: &Path) -> PathBuf {
    root(home, cfg!(debug_assertions))
}

fn root(home: &Path, development: bool) -> PathBuf {
    match home.file_name().and_then(|v| v.to_str()) {
        Some(id)
            if SCORE_HOSTS.contains(&id)
                || matches!(
                    id,
                    "dev.acrawford.osu-toolbox.slint"
                        | "dev.acrawford.osu-toolbox.chart"
                        | "dev.acrawford.osu-toolbox.beatmap-auditor"
                        | "dev.acrawford.osu-toolbox.beatmap-explorer"
                        | "dev.acrawford.osu-toolbox.collection-manager"
                        | "dev.acrawford.osu-toolbox.replay-manager"
                        | "dev.acrawford.osu-toolbox.replay-viewer"
                        | "dev.acrawford.osu-toolbox.tournament-client"
                        | "dev.acrawford.osu-toolbox.skin-studio"
                        | "dev.acrawford.osu-toolbox.lyric-storyboard"
                        | "dev.acrawford.osu-toolbox.medal-browser"
                        | "dev.acrawford.osu-toolbox.playstyle-analyzer"
                        | "dev.acrawford.osu-toolbox.score-downloader"
                ) =>
        {
            home.with_file_name(if development {
                "dev.acrawford.osu-toolbox.development"
            } else {
                "dev.acrawford.osu-toolbox.folders"
            })
        }
        _ => home.join("folders"),
    }
}

/// Locations belonging to this release family only. Development builds never probe production.
pub fn prior_homes(shared: &Path) -> Vec<PathBuf> {
    if shared
        .file_name()
        .is_some_and(|n| n == "dev.acrawford.osu-toolbox.folders")
    {
        SCORE_HOSTS
            .iter()
            .map(|id| shared.with_file_name(id))
            .collect()
    } else {
        Vec::new()
    }
}

/// The installer requests the exclusive side immediately before replacing the running app.
pub static ACTIVITY: RwLock<()> = RwLock::const_new(());

/// Admit a worker unless the current app is already installing an update.
/// # Errors
/// Returns a displayable message instead of queuing work during shutdown.
pub fn work() -> Result<RwLockReadGuard<'static, ()>, &'static str> {
    ACTIVITY
        .try_read()
        .map_err(|_| "An update is being installed.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_order_and_development_isolation() {
        let home = Path::new("data");
        let suite = root(&home.join(SCORE_HOSTS[0]), false);
        assert_eq!(prior_homes(&suite), SCORE_HOSTS.map(|name| home.join(name)));
        for id in [
            SCORE_HOSTS[0],
            SCORE_HOSTS[1],
            "dev.acrawford.osu-toolbox.slint",
            "dev.acrawford.osu-toolbox.chart",
            "dev.acrawford.osu-toolbox.beatmap-auditor",
            "dev.acrawford.osu-toolbox.beatmap-explorer",
            "dev.acrawford.osu-toolbox.collection-manager",
            "dev.acrawford.osu-toolbox.replay-manager",
            "dev.acrawford.osu-toolbox.replay-viewer",
            "dev.acrawford.osu-toolbox.tournament-client",
            "dev.acrawford.osu-toolbox.skin-studio",
            "dev.acrawford.osu-toolbox.lyric-storyboard",
            "dev.acrawford.osu-toolbox.medal-browser",
            "dev.acrawford.osu-toolbox.playstyle-analyzer",
            "dev.acrawford.osu-toolbox.score-downloader",
        ] {
            assert_eq!(root(&home.join(id), false), suite);
            assert!(prior_homes(&root(&home.join(id), true)).is_empty());
        }
        assert!(
            prior_homes(&root(
                &home.join("dev.acrawford.osu-toolbox.preview"),
                false
            ))
            .is_empty()
        );
    }
}
