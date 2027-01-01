//! Ordered, anonymous mapset sources shared across desktop profiles.
//! Only the native catalog supplies endpoints. No credentials or custom URLs cross IPC.
use crate::installations::named_lock;
use osu_downloader::{Mirror, MirrorKind};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

const FILE: &str = "beatmap-mirrors-v1.json";
const READ: &str = "Could not read beatmap mirror settings. Check storage and retry.";
const WRITE: &str = "Could not save beatmap mirrors. Check storage and retry.";
const INVALID: &str = "Invalid beatmap mirror list. Check the saved settings before downloading.";
pub(super) const NONE: &str =
    "No beatmap mirrors enabled. Enable one in Global Settings and retry.";

// Fixed, versioned set. A dependency upgrade must never opt users into a new provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Provider {
    Nekoha,
    Nerinyan,
    OsuDirect,
    Sayobot,
    Beatconnect,
    Osudl,
    Catboy,
    Hinamizawa,
}

const ALL: [Provider; 8] = [
    Provider::Nekoha,
    Provider::Nerinyan,
    Provider::OsuDirect,
    Provider::Sayobot,
    Provider::Beatconnect,
    Provider::Osudl,
    Provider::Catboy,
    Provider::Hinamizawa,
];

impl Provider {
    fn kind(self) -> MirrorKind {
        match self {
            Self::Nekoha => MirrorKind::Nekoha,
            Self::Nerinyan => MirrorKind::Nerinyan,
            Self::OsuDirect => MirrorKind::OsuDirect,
            Self::Sayobot => MirrorKind::Sayobot,
            Self::Beatconnect => MirrorKind::Beatconnect,
            Self::Osudl => MirrorKind::Osudl,
            Self::Catboy => MirrorKind::Catboy,
            Self::Hinamizawa => MirrorKind::Hinamizawa,
        }
    }

    fn mirror(self) -> Result<Mirror, &'static str> {
        // The pinned built-in omits Nekoha's no-video query.
        if self == Self::Nekoha {
            return Mirror::custom("https://mirror.nekoha.moe/api/download/{id}?noVideo=1")
                .map_err(|_| INVALID);
        }
        Mirror::builtin(self.kind())
            .map(Mirror::no_video)
            .ok_or(INVALID)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    id: Provider,
    enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    providers: [Choice; ALL.len()],
    fallback: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            providers: ALL.map(|id| Choice { id, enabled: true }),
            fallback: true,
        }
    }
}

impl Settings {
    fn validate(&self) -> Result<(), &'static str> {
        if ALL
            .iter()
            .all(|id| self.providers.iter().any(|item| item.id == *id))
        {
            Ok(())
        } else {
            Err(INVALID)
        }
    }

    fn selected(&self) -> impl Iterator<Item = Provider> + '_ {
        self.providers
            .iter()
            .filter(|item| item.enabled)
            .map(|item| item.id)
            .take(if self.fallback { ALL.len() } else { 1 })
    }
}

/// Save only if no other window changed the list since it was opened.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirrorChange {
    previous: Settings,
    next: Settings,
}

#[derive(Serialize)]
struct Description {
    id: Provider,
    label: &'static str,
    limit: Option<&'static str>,
}

/// Saved order and capabilities for anonymous mapset downloads.
#[derive(Serialize)]
pub struct MirrorState {
    settings: Settings,
    catalog: [Description; ALL.len()],
}

fn read(root: &Path) -> Result<Settings, &'static str> {
    let path = root.join(FILE);
    let bytes = match osu_media::read_file(&path, 4096) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Settings::default()),
        Err(_) => return Err(READ),
    };
    let settings: Settings = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    settings.validate()?;
    Ok(settings)
}

/// Read or explicitly update preferences in the host-selected shared home.
/// This never contacts any provider or opens a score history.
///
/// # Errors
/// Rejects unavailable storage, malformed settings and stale edits.
pub fn beatmap_mirrors(
    home: &Path,
    change: Option<MirrorChange>,
) -> Result<MirrorState, &'static str> {
    fs::create_dir_all(home).map_err(|_| READ)?;
    let _guard = named_lock(home, "beatmap-mirrors.lock").map_err(|_| READ)?;
    let mut settings = read(home)?;
    if let Some(change) = change {
        change.next.validate()?;
        if change.previous != settings {
            return Err(
                "Beatmap mirrors changed in another window. Close and reopen to review them.",
            );
        }
        if change.next != settings {
            let bytes = serde_json::to_vec(&change.next).map_err(|_| WRITE)?;
            let mut file = tempfile::NamedTempFile::new_in(home).map_err(|_| WRITE)?;
            file.write_all(&bytes).map_err(|_| WRITE)?;
            file.as_file().sync_all().map_err(|_| WRITE)?;
            file.persist(home.join(FILE)).map_err(|_| WRITE)?;
            settings = change.next;
        }
    }
    Ok(MirrorState {
        settings,
        catalog: ALL.map(|id| Description {
            id,
            label: id.kind().label(),
            limit: id.kind().limit_summary(),
        }),
    })
}

impl crate::Profile {
    pub(crate) fn download_mirrors(&self) -> Result<Vec<Mirror>, &'static str> {
        let settings = if let Some(shared) = &self.shared_folders {
            let _guard = named_lock(&shared.home, "beatmap-mirrors.lock").map_err(|_| READ)?;
            read(&shared.home)?
        } else {
            Settings::default()
        };
        settings.selected().map(Provider::mirror).collect()
    }
}

#[cfg(test)]
pub(super) fn defaults() -> Vec<Mirror> {
    Settings::default()
        .selected()
        .map(|id| id.mirror().unwrap())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_profiles_read_only_enabled_sources_in_the_saved_order() {
        let root = tempfile::tempdir().unwrap();
        let shared = root.path().join("shared");
        let original = beatmap_mirrors(&shared, None).unwrap().settings;
        let profile = crate::Profile::open_shared(&root.path().join("one"), &shared).unwrap();
        let second = crate::Profile::open_shared(&root.path().join("two"), &shared).unwrap();
        let first = profile.download_mirrors().unwrap();
        assert_eq!(first.len(), 8);
        for (provider, mirror) in ALL.iter().zip(&first) {
            assert_eq!(mirror.host(), provider.kind().host());
            assert!(!mirror.kind().requires_auth());
        }
        let mut next = original.clone();
        next.providers.swap(0, 3);
        next.providers[1].enabled = false;
        let save = |previous, next| beatmap_mirrors(&shared, Some(MirrorChange { previous, next }));
        save(original.clone(), next.clone()).unwrap();
        let selected = profile.download_mirrors().unwrap();
        assert_eq!(selected.len(), 7);
        assert_eq!(selected[0].kind(), MirrorKind::Sayobot);
        assert_eq!(selected[1].kind(), MirrorKind::OsuDirect);
        let mut single = next.clone();
        single.fallback = false;
        save(next, single.clone()).unwrap();
        let enabled = second.download_mirrors().unwrap();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].kind(), MirrorKind::Sayobot);
        assert!(save(original.clone(), original).is_err());
        assert_eq!(beatmap_mirrors(&shared, None).unwrap().settings, single);
        let mut off = single.clone();
        for item in &mut off.providers {
            item.enabled = false;
        }
        save(single, off).unwrap();
        assert!(profile.download_mirrors().unwrap().is_empty());
        assert_eq!(selected.len(), 7); // Active jobs retain their snapshot.
    }

    #[test]
    fn invalid_sources_never_enable_defaults_or_overwrite_storage() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path();
        let profile = crate::Profile::open_shared(&home.join("profile"), home).unwrap();
        let path = home.join(FILE);
        let previous = Settings::default();
        let mut duplicate = previous.clone();
        duplicate.providers[1] = duplicate.providers[0];
        let change = MirrorChange {
            previous,
            next: duplicate.clone(),
        };
        assert!(beatmap_mirrors(home, Some(change)).is_err());
        assert!(!path.exists());
        let json = serde_json::to_string(&Settings::default()).unwrap();
        for invalid in [
            json.replace("nekoha", "other"),
            json.replace("nekoha", "https://example.invalid"),
            json.replace("fallback", "fallbackUnknown"),
            serde_json::to_string(&duplicate).unwrap(),
            " ".repeat(4097),
            "{".into(),
        ] {
            fs::write(&path, &invalid).unwrap();
            assert!(beatmap_mirrors(home, None).is_err());
            assert!(profile.download_mirrors().is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        }
    }
}
