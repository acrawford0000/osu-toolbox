//! Optional, read-only OpenTabletDriver settings projection.
use serde::{Deserialize, Serialize};
use std::path::Path;

const LIMIT: usize = 512 * 1024;
const ABSOLUTE: &str = "OpenTabletDriver.Desktop.Output.AbsoluteMode";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Settings {
    profiles: Vec<Profile>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Profile {
    output_mode: Option<Output>,
    absolute_mode_settings: Option<Absolute>,
}
#[derive(Deserialize)]
struct Output {
    #[serde(rename = "Path")]
    path: String,
}
#[derive(Deserialize)]
struct Absolute {
    #[serde(rename = "Tablet")]
    tablet: Option<Area>,
}

/// Absolute tablet bounds in millimetres with rotation in degrees.
#[derive(Deserialize, Serialize)]
#[serde(rename_all(deserialize = "PascalCase", serialize = "camelCase"))]
pub struct Area {
    width: f64,
    height: f64,
    x: f64,
    y: f64,
    rotation: f64,
}

fn parse(bytes: &[u8]) -> Option<Vec<Option<Area>>> {
    let settings: Settings =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?;
    if !(1..=32).contains(&settings.profiles.len()) {
        return None;
    }
    Some(
        settings
            .profiles
            .into_iter()
            .map(|profile| {
                if profile.output_mode?.path != ABSOLUTE {
                    return None;
                }
                profile.absolute_mode_settings?.tablet.filter(|a| {
                    (1.0..=2000.0).contains(&a.width)
                        && (1.0..=2000.0).contains(&a.height)
                        && a.x.abs() <= 2000.0
                        && a.y.abs() <= 2000.0
                        && a.rotation.abs() <= 360.0
                })
            })
            .collect(),
    )
}

/// Resolve only the fixed settings file under the OS local data directory.
/// Keep profile positions intact. Unknown modes and invalid bounds have no area.
#[must_use]
pub fn areas(local: &Path) -> Option<Vec<Option<Area>>> {
    let path = Path::new("OpenTabletDriver/settings.json");
    if !osu_media::pinned_directory(local) {
        return None;
    }
    let safe = osu_media::safe_file(local, path)?;
    let bytes = osu_media::read_file(&safe, LIMIT).ok()?;
    if !osu_media::pinned_directory(local) || osu_media::safe_file(local, path)? != safe {
        return None;
    }
    parse(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn preserves_slots_and_only_returns_absolute_dimensions()
    -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        assert!(areas(&root).is_none());
        fs::create_dir(root.join("OpenTabletDriver"))?;
        let path = root.join("OpenTabletDriver/settings.json");
        let sample = r#"{"Profiles":[{"OutputMode":{"Path":"Relative"}},{"Name":"private","OutputMode":{"Path":"OpenTabletDriver.Desktop.Output.AbsoluteMode"},"AbsoluteModeSettings":{"Tablet":{"Width":80,"Height":50,"X":50,"Y":28,"Rotation":-2,"Other":42}}}]}"#;
        fs::write(&path, format!("\u{feff}{sample}"))?;
        assert_eq!(
            serde_json::to_value(areas(&root))?,
            serde_json::json!([null,{"width":80.0,"height":50.0,"x":50.0,"y":28.0,"rotation":-2.0}])
        );
        assert!(parse(sample.replace("80", "-1").as_bytes()).unwrap()[1].is_none());
        fs::write(&path, "{")?;
        assert!(areas(&root).is_none());
        fs::write(&path, vec![b' '; LIMIT + 1])?;
        assert!(areas(&root).is_none());
        Ok(())
    }
}
