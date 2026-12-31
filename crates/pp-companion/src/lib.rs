//! Local PP Counter companion and static overlay adapter.
//! No account, game installation or score data is needed.
use reqwest::{Client, redirect::Policy};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
pub mod catalog;
pub mod community;
mod session;
pub use session::{Program, Report, Session, Theme};

/// Fixed supported dashboard origin. Never follow redirects or proxy loopback traffic.
pub const DASHBOARD: &str = "http://127.0.0.1:24050/";
type Result<T> = std::result::Result<T, &'static str>;

/// Dashboard availability and versions reported in its optional upgrade banner.
#[derive(Serialize, Default, Debug)]
pub struct Dashboard {
    /// Recognized tosu dashboard.
    pub ready: bool,
    /// Port occupied by a different service.
    pub conflict: bool,
    /// Running version when disclosed.
    pub version: Option<String>,
    /// Update advertised by tosu.
    pub offered: Option<String>,
}
fn parse_dashboard(html: &str) -> Dashboard {
    if !html.contains("<title>tosu dashboard") || !html.contains("/assets/homepage") {
        return Dashboard {
            conflict: true,
            ..Dashboard::default()
        };
    }
    let versions = html
        .split_once("New version available. ")
        .and_then(|(_, s)| s.split_once('<'))
        .and_then(|(pair, _)| pair.split_once(" => "))
        .and_then(|(a, b)| Some((version(a)?, version(b)?)));
    let (version, offered) = versions.unzip();
    Dashboard {
        ready: true,
        conflict: false,
        version,
        offered,
    }
}
fn version(input: &str) -> Option<String> {
    let s = input.trim().trim_start_matches('v');
    if s.len() > 48 {
        return None;
    }
    Version::parse(s).ok().map(|v| v.to_string())
}
enum FetchError {
    Refused,
    Unavailable,
}
fn classify(error: reqwest::Error) -> FetchError {
    use std::error::Error;
    let mut source = error.source();
    while let Some(cause) = source {
        if cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused)
        {
            return FetchError::Refused;
        }
        source = cause.source();
    }
    FetchError::Unavailable
}
async fn fetch(local: bool) -> std::result::Result<Vec<u8>, FetchError> {
    let (url, limit, timeout) = if local {
        (DASHBOARD, 128 * 1024, 2)
    } else {
        (
            "https://api.github.com/repos/tosuapp/tosu/releases/latest",
            512 * 1024,
            12,
        )
    };
    let mut builder = Client::builder()
        .user_agent("osu-toolbox-pp-counter")
        .redirect(Policy::none())
        .timeout(Duration::from_secs(timeout));
    if local {
        builder = builder.no_proxy();
    }
    let mut response = builder
        .build()
        .map_err(|_| FetchError::Unavailable)?
        .get(url)
        .send()
        .await
        .map_err(classify)?;
    if !response.status().is_success() {
        return Err(FetchError::Unavailable);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| FetchError::Unavailable)?
    {
        if chunk.len() > limit - data.len() {
            if local {
                data.extend_from_slice(&chunk[..limit - data.len()]);
                break;
            }
            return Err(FetchError::Unavailable);
        }
        data.extend_from_slice(&chunk);
        if data.len() == limit && local {
            break;
        }
    }
    Ok(data)
}
/// Inspect only the dashboard page. Never call an update or settings endpoint.
pub async fn dashboard() -> Dashboard {
    if session::port_available(([127, 0, 0, 1], 24050).into()) {
        return Dashboard::default();
    }
    match fetch(true).await {
        Ok(bytes) => parse_dashboard(&String::from_utf8_lossy(&bytes)),
        Err(FetchError::Refused) => Dashboard::default(),
        Err(_) => Dashboard {
            conflict: true,
            ..Dashboard::default()
        },
    }
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
}
fn parse_release(bytes: &[u8]) -> Option<String> {
    let r = serde_json::from_slice::<Release>(bytes).ok()?;
    if r.draft || r.prerelease {
        return None;
    }
    version(&r.tag_name)
}
/// Check upstream stable release metadata, without downloading an executable.
/// # Errors
/// Returns a retryable error for offline, malformed or oversized responses.
pub async fn latest() -> Result<String> {
    let bytes = fetch(false)
        .await
        .map_err(|_| "Could not check GitHub releases. Retry later or open Releases.")?;
    parse_release(&bytes).ok_or("Unrecognized tosu release. Check the upstream release page.")
}

/// The six first-party layouts. Width and height are logical pixels.
/// `id` is a closed identifier, never an arbitrary path.
#[must_use]
pub fn dimensions(id: &str) -> Option<(u32, u32)> {
    Some(match id {
        "orbit" => (326, 134),
        "needle" => (347, 70),
        "ribbon" => (346, 95),
        "delta" => (340, 105),
        "split" => (341, 92),
        "mono" => (340, 100),
        _ => {
            return catalog::bundled(id)
                .filter(|r| !r.theme())
                .map(|_| (360, 108));
        }
    })
}

/// Write only compiled-in starter files inside a user-selected static folder.
/// The metadata marker is published last so partial writes are not offered as counters.
/// # Errors
/// Refuses existing destinations, linked folders and malformed IDs.
pub fn publish(root: &Path, id: &str) -> Result<()> {
    publish_recipe(root, id, None)
}

/// Export the built-in renderer and at most one validated design.
/// # Errors
/// Rejects unknown or mismatched designs and occupied destinations.
pub fn publish_recipe(root: &Path, id: &str, recipe: Option<&catalog::Recipe>) -> Result<()> {
    use std::{fs, io::Write};
    let bundled = catalog::bundled(id);
    let recipe = recipe.or(bundled.as_ref());
    let (width, height) = catalog::size(id, recipe).ok_or("Unknown overlay.")?;
    let items = recipe.into_iter().collect::<Vec<_>>();
    let data = serde_json::json!({"version":1,"items":items});
    let renderer = include_str!("../../../modules/pp-counter/src/counter.js");
    let (_, body) = renderer
        .split_once("// Standalone ES module.")
        .ok_or("Renderer unavailable.")?;
    let script = format!("const bundled = {data};\n// Standalone ES module.{body}");
    let mut name = id.to_owned();
    name[..1].make_ascii_uppercase();
    let dir = root.join(format!("Toolbox-{name}"));
    if !osu_media::pinned_directory(root) {
        return Err("Choose a regular local static folder.");
    }
    let metadata = format!(
        "Usecase: obs-overlay\nName: Toolbox {name}\nVersion: 1.0\nAuthor: osu! Toolbox contributors\nCompatibleWith: tosu\nResolution: {width}x{height}\nNotes: Live PP via tosu v2.\n"
    );
    let html = format!(
        r#"<!doctype html><meta charset="utf-8"><title>Toolbox {name}</title><style>body{{margin:0;overflow:hidden}}canvas{{display:block;width:100%}}</style><canvas width="{width}" height="{height}"></canvas><script type="module">import {{play}} from './counter.js';play(document.querySelector('canvas'),'{id}','ws://127.0.0.1:'+location.port+'/websocket/v2');</script>"#
    );
    fs::create_dir(&dir).map_err(|_| {
        "Could not create a new overlay folder. Check for an existing copy or a read-only destination."
    })?;
    let error = "Incomplete copy. Inspect the new Toolbox overlay folder before retrying.";
    for (file, body) in [
        ("counter.js", script.as_str()),
        ("index.html", html.as_str()),
        ("metadata.txt", metadata.as_str()),
    ] {
        if !osu_media::pinned_directory(&dir) {
            return Err(error);
        }
        let mut staging = tempfile::NamedTempFile::new_in(&dir).map_err(|_| error)?;
        staging
            .write_all(body.as_bytes())
            .and_then(|()| staging.as_file().sync_all())
            .map_err(|_| error)?;
        if !osu_media::pinned_directory(&dir) {
            return Err(error);
        }
        staging
            .persist_noclobber(dir.join(file))
            .map_err(|_| error)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_are_validated() {
        assert_eq!(
            parse_release(br#"{"tag_name":"v4.27.0","draft":false,"prerelease":false}"#).as_deref(),
            Some("4.27.0")
        );
        assert!(
            parse_release(br#"{"tag_name":"other","draft":false,"prerelease":false}"#).is_none()
        );
        assert!(
            parse_release(br#"{"tag_name":"v1.0.0","draft":true,"prerelease":false}"#).is_none()
        );
        assert!(parse_dashboard("<title>something else</title>").conflict);
        let d = parse_dashboard(
            "<title>tosu dashboard v1.5</title>/assets/homepage New version available. 4.25.0 => 4.27.0</div>",
        );
        assert_eq!(d.version.as_deref(), Some("4.25.0"));
        assert_eq!(d.offered.as_deref(), Some("4.27.0"));
    }
    #[test]
    fn publish_uses_new_directories_only() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        assert!(publish(root.path(), "../outside").is_err());
        for id in ["orbit", "needle", "ribbon", "delta", "split", "mono"] {
            assert_eq!(publish(root.path(), id), Ok(()));
            assert!(publish(root.path(), id).is_err());
        }
        let folder = root.path().join("Toolbox-Orbit");
        assert!(std::fs::read_to_string(folder.join("metadata.txt"))?.contains("326x134"));
        assert!(folder.join("counter.js").is_file());
        assert!(folder.join("index.html").is_file());
        Ok(())
    }
}
