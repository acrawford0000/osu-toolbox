//! Only closed choices are durable. Queries and installation labels can contain private data.
use super::State;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::Path,
};

const VIEW: &str = "replay-manager.view.v1";

fn filename(standalone: bool) -> &'static str {
    if standalone {
        "replay-manager.standalone.v1.json"
    } else {
        "replay-manager.toolbox.v1.json"
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    cards: bool,
    mode: i32,
    order: i32,
    origin: i32,
    client: i32,
}

impl Preferences {
    pub fn current(s: &State<'_>) -> Self {
        Self {
            cards: s.get_cards(),
            mode: s.get_mode(),
            order: s.get_order(),
            origin: s.get_origin(),
            client: s.get_client(),
        }
    }

    pub fn apply(self, s: &State<'_>) {
        s.set_cards(self.cards);
        s.set_mode(self.mode);
        s.set_order(self.order);
        s.set_origin(self.origin);
        s.set_client(self.client);
    }

    pub fn load(root: &Path, standalone: bool) -> Self {
        if !osu_media::pinned_directory(root) {
            return Self::default();
        }
        let path = root.join(filename(standalone));
        if let Ok(bytes) = osu_media::read_file(&path, 256) {
            return serde_json::from_slice::<Self>(&bytes)
                .ok()
                .filter(|p| {
                    (0..=4).contains(&p.mode)
                        && (0..=3).contains(&p.order)
                        && (0..=3).contains(&p.origin)
                        && (0..=2).contains(&p.client)
                })
                .unwrap_or_default();
        }
        // Only migrate the old shared view before either host has its own preferences.
        let cards = !path.exists()
            && !root.join(filename(!standalone)).exists()
            && osu_media::read_file(&root.join(VIEW), 5).is_ok_and(|v| v == b"cards");
        Self {
            cards,
            ..Self::default()
        }
    }

    pub fn save(self, root: &Path, standalone: bool, view_changed: bool) -> io::Result<()> {
        if !osu_media::pinned_directory(root) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut file, &self)?;
        file.persist(root.join(filename(standalone)))?;
        // Keep the existing view file compatible with older native builds.
        if view_changed {
            let mut file = tempfile::NamedTempFile::new_in(root)?;
            file.write_all(if self.cards { b"cards" } else { b"table" })?;
            file.persist(root.join(VIEW))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_restore_independent_views_and_filters_and_reset() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let prefs = Preferences {
            cards: true,
            mode: 4,
            order: 3,
            origin: 2,
            client: 1,
        };
        prefs.save(&root, true, true)?;
        assert_eq!(osu_media::read_file(&root.join(VIEW), 5)?, b"cards");
        assert_eq!(Preferences::load(&root, false), Preferences::default());
        Preferences::default().save(&root, false, true)?;
        assert_eq!(osu_media::read_file(&root.join(VIEW), 5)?, b"table");
        assert_eq!(Preferences::load(&root, true), prefs);
        let reset = Preferences {
            cards: true,
            ..Preferences::default()
        };
        reset.save(&root, true, false)?;
        assert_eq!(Preferences::load(&root, true), reset);
        assert_eq!(Preferences::load(&root, false), Preferences::default());
        Ok(())
    }

    #[test]
    fn legacy_view_and_invalid_filter_files() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        std::fs::write(root.join(VIEW), b"cards")?;
        assert!(Preferences::load(&root, true).cards);
        std::fs::write(root.join(filename(true)), [b' '; 257])?;
        assert_eq!(Preferences::load(&root, true), Preferences::default());
        for invalid in [
            r#"{"mode":-1}"#,
            r#"{"order":4}"#,
            r#"{"client":3}"#,
            r#"{"origin":4}"#,
            "{",
        ] {
            std::fs::write(root.join(filename(true)), invalid)?;
            assert_eq!(Preferences::load(&root, true), Preferences::default());
        }
        Ok(())
    }
}
