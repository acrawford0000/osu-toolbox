//! Release policy adapted from Score Explorer's desktop updater (GPL-3.0-only).
use super::{INVALID, Reply, storage::MANIFEST_LIMIT};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use reqwest::{Client, StatusCode, redirect::Policy};
use std::time::Duration;
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

pub(super) const RELEASES: &str = "https://github.com/acrawford0000/osu-toolbox/releases";
pub(super) const NETWORK: &str = "Could not reach GitHub Releases. Try again when connected.";
const NOT_PUBLISHED: &str = "No update feed is available for this app yet. Check GitHub Releases.";

#[derive(Clone, Copy, Debug)]
pub(super) struct Product {
    pub binary: &'static str,
    pub name: &'static str,
    pub identifier: &'static str,
}

const PRODUCTS: [Product; 3] = [
    Product {
        binary: "osu-toolbox",
        name: "osu! Toolbox",
        identifier: "dev.acrawford.osu-toolbox",
    },
    Product {
        binary: "osu-toolbox-score-explorer",
        name: "osu! Score Explorer",
        identifier: "dev.acrawford.osu-toolbox.score-explorer",
    },
    Product {
        binary: "osu-toolbox-chart",
        name: "osu! Chart",
        identifier: "dev.acrawford.osu-toolbox.chart",
    },
];

impl Product {
    pub(super) fn identify(config: &tauri::Config) -> Option<Self> {
        let product = PRODUCTS.into_iter().find(|product| {
            product.identifier == config.identifier
                && config.product_name.as_deref() == Some(product.name)
        })?;
        let updater = config.plugins.0.get("updater")?;
        (updater["endpoints"] == serde_json::json!([product.feed()])
            && updater["requireSignedVersion"] == true)
            .then_some(product)
    }

    pub(super) fn feed(self) -> String {
        format!("{RELEASES}/latest/download/{}.json", self.binary)
    }

    pub(super) fn updater<R: tauri::Runtime>(self, app: &tauri::AppHandle<R>) -> Reply<Updater> {
        app.updater_builder()
            .target("windows-x86_64")
            .version_comparator(|current, release| {
                release.version.pre.is_empty()
                    && release.version.build.is_empty()
                    && release.version > current
            })
            .build()
            .map_err(|_| "Could not start the updater.")
    }

    // Use the same Tauri parser, target, version comparator and verification
    // context for bounded network responses and for metadata read from disk.
    pub(super) fn parse(self, updater: &Updater, data: &[u8]) -> Reply<Option<Update>> {
        let raw = serde_json::from_slice(data).map_err(|_| INVALID)?;
        let Some(update) = updater.restore_update(raw).map_err(|_| INVALID)? else {
            return Ok(None);
        };
        let version = &update.version;
        let filename = format!("{}-{version}-windows-x64-setup.exe", self.binary);
        if update.download_url.as_str() != format!("{RELEASES}/download/v{version}/{filename}") {
            return Err("Unexpected installer location. Check GitHub Releases.");
        }
        // Tauri verifies the signed version. Also bind the exact product using
        // the signed filename, even if a packager accidentally reuses a key.
        let encoded = BASE64_STANDARD
            .decode(&update.signature)
            .map_err(|_| INVALID)?;
        let signature =
            minisign_verify::Signature::decode(std::str::from_utf8(&encoded).map_err(|_| INVALID)?)
                .map_err(|_| INVALID)?;
        let comment = signature.trusted_comment();
        for (field, expected) in [("file:", filename.as_str()), ("version:", version.as_str())] {
            let mut values = comment
                .split('\t')
                .filter_map(|part| part.strip_prefix(field));
            if values.next() != Some(expected) || values.next().is_some() {
                return Err(INVALID);
            }
        }
        Ok(Some(update))
    }

    #[cfg(windows)]
    pub(super) fn registered(self) -> bool {
        use tauri::utils::{config::BundleType, platform::bundle_type};
        if !cfg!(target_arch = "x86_64") || !matches!(bundle_type(), Some(BundleType::Nsis)) {
            return false;
        }
        let key = format!(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}",
            self.name
        );
        let Ok(path) = windows_registry::CURRENT_USER
            .open(key)
            .and_then(|key| key.get_string("InstallLocation"))
        else {
            return false;
        };
        let expected =
            std::path::Path::new(path.trim_matches('"')).join(format!("{}.exe", self.binary));
        matches!((std::env::current_exe().and_then(std::fs::canonicalize), expected.canonicalize()),
            (Ok(actual), Ok(expected)) if actual == expected)
    }

    #[cfg(not(windows))]
    pub(super) fn registered(self) -> bool {
        false
    }
}

pub(super) fn trusted_key(config: &tauri::Config) -> bool {
    config
        .plugins
        .0
        .get("updater")
        .and_then(|settings| settings["pubkey"].as_str())
        .and_then(|text| BASE64_STANDARD.decode(text).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .is_some_and(|text| minisign_verify::PublicKey::decode(&text).is_ok())
}

#[cfg(windows)]
pub(super) fn unmetered() -> bool {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    let Ok(cost) = NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| profile.GetConnectionCost())
    else {
        return false;
    };
    cost.NetworkCostType()
        .is_ok_and(|value| value == NetworkCostType::Unrestricted)
        && !cost.Roaming().unwrap_or(true)
        && !cost.OverDataLimit().unwrap_or(true)
        && !cost.ApproachingDataLimit().unwrap_or(true)
        && !cost.BackgroundDataUsageRestricted().unwrap_or(true)
}

#[cfg(not(windows))]
pub(super) fn unmetered() -> bool {
    false
}

// The plugin's own check/download conveniences have no hard response
// ceiling. Stream both inputs with explicit limits, then call verify/install.
pub(super) async fn fetch(url: &str, limit: usize) -> Reply<Vec<u8>> {
    let manifest = limit == MANIFEST_LIMIT;
    let client = Client::builder()
        .user_agent("osu-toolbox-updater")
        .https_only(true)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 5
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .timeout(Duration::from_secs(if manifest { 25 } else { 300 }))
        .build()
        .map_err(|_| NETWORK)?;
    let mut response = client.get(url).send().await.map_err(|_| NETWORK)?;
    match response.status() {
        StatusCode::OK => (),
        StatusCode::NOT_FOUND if manifest => return Err(NOT_PUBLISHED),
        _ => return Err(NETWORK),
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if chunk.len() > limit - bytes.len() {
            return Err(INVALID);
        }
        bytes.try_reserve(chunk.len()).map_err(|_| INVALID)?;
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
