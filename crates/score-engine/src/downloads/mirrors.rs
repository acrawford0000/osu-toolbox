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
    fn health_url(self) -> Option<&'static str> {
        // Mino OpenAPI getHealth: unauthenticated plain text, no beatmap ID.
        (self == Self::Catboy).then_some("https://catboy.best/api/health")
    }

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
    testable: bool,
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
            testable: id.health_url().is_some(),
        }),
    })
}

/// An explicit connectivity check for a fixed provider. No URL is accepted over IPC.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirrorProbe {
    id: Provider,
}

impl MirrorProbe {
    /// Check reachability without reading settings or starting a download.
    ///
    /// # Errors
    /// Reports unavailable checks, network failures and unexpected service replies.
    pub async fn check(self) -> Result<(), &'static str> {
        let url = self
            .id
            .health_url()
            .ok_or("This mirror has no connection test.")?;
        check_health(url, std::time::Duration::from_secs(5)).await
    }
}

async fn check_health(url: &str, timeout: std::time::Duration) -> Result<(), &'static str> {
    const TIMEOUT: &str = "Connection test timed out. Try again later.";
    const UNEXPECTED: &str = "Unexpected mirror response. Availability is unknown.";
    let failure = |error: reqwest::Error| {
        if error.is_timeout() {
            TIMEOUT
        } else {
            "Could not reach the mirror. Check your connection."
        }
    };
    let mut response = reqwest::Client::builder()
        .https_only(!cfg!(test))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .user_agent(concat!("osu-toolbox/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Could not start the connection test.")?
        .get(url)
        .send()
        .await
        .map_err(failure)?;
    match response.status().as_u16() {
        200 => {}
        404 => return Err("Connection test unavailable on this mirror."),
        429 => return Err("Mirror rate limit reached. Try again later."),
        500..=599 => return Err("The mirror is temporarily unavailable."),
        _ => return Err(UNEXPECTED),
    }
    let plain = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("text/plain"));
    if !plain || response.content_length().is_some_and(|size| size > 8) {
        return Err(UNEXPECTED);
    }
    let mut bytes = Vec::with_capacity(8);
    while let Some(chunk) = response.chunk().await.map_err(failure)? {
        if chunk.len() > 8 - bytes.len() {
            return Err(UNEXPECTED);
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.trim_ascii() != b"ok" {
        return Err(UNEXPECTED);
    }
    Ok(())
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

    #[tokio::test]
    async fn only_documented_health_checks_can_run_without_a_map_or_account() {
        for id in ALL {
            if id != Provider::Catboy {
                assert!(id.health_url().is_none());
            }
        }
        assert!(serde_json::from_str::<MirrorProbe>(r#"{"id":"catboy","url":"other"}"#).is_err());
        assert_eq!(
            Provider::Catboy.health_url(),
            Some("https://catboy.best/api/health")
        );
        let plain = "Content-Type: text/plain; charset=utf-8\r\n";
        for (status, headers, body, expected) in [
            (200, plain, "ok\n", None),
            (200, plain, "not ok", Some("Unexpected")),
            (200, plain, "ok          ", Some("Unexpected")),
            (
                200,
                "Content-Type: text/plain\r\nTransfer-Encoding: chunked\r\n",
                "2\r\nok\r\n7\r\n       \r\n0\r\n\r\n",
                Some("Unexpected"),
            ),
            (200, "Content-Type: text/html\r\n", "ok", Some("Unexpected")),
            (302, "Location: /archive\r\n", "", Some("Unexpected")),
            (404, plain, "", Some("unavailable on this mirror")),
            (429, plain, "", Some("rate limit")),
            (503, plain, "", Some("temporarily unavailable")),
        ] {
            let (base, requests, worker) =
                crate::downloads::tests::server(vec![(status, headers, body.as_bytes().to_vec())]);
            let result = check_health(
                &format!("{base}/api/health"),
                std::time::Duration::from_secs(3),
            )
            .await;
            worker.join().unwrap();
            if let Some(message) = expected {
                assert!(result.unwrap_err().contains(message));
            } else {
                result.unwrap();
            }
            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 1);
            assert!(requests[0].starts_with("GET /api/health "));
            assert!(!requests[0].to_ascii_lowercase().contains("authorization:"));
        }
    }

    #[tokio::test]
    async fn silent_health_endpoint_times_out() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/health", listener.local_addr().unwrap());
        assert!(
            check_health(&url, std::time::Duration::from_millis(100))
                .await
                .unwrap_err()
                .contains("timed out")
        );
    }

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
