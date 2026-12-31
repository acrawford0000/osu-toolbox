//! Data-only PP styles. No scripts, paths, URLs or executable launch grants.
use crate::{Result, community};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const SOURCE: &str =
    "https://raw.githubusercontent.com/acrawford0000/osu-toolbox/main/assets/counters/index.json";
const BUILTINS: &[u8] = include_bytes!("../../../assets/counters/index.json");
const BAD: &str = "Invalid counter catalog.";
const LIMIT: usize = 128 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
/// A data-only preset using a renderer supplied by Toolbox.
pub struct Recipe {
    id: String,
    name: String,
    style: String,
    color: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    version: u8,
    items: Vec<Recipe>,
}

impl Recipe {
    /// Stable identifier used for selection and export.
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Whether this is a JKPS color preset.
    pub fn theme(&self) -> bool {
        self.style == "jkps"
    }
    fn valid(&self) -> bool {
        let valid_color = |s: &str| {
            s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
        };
        (1..=36).contains(&self.id.len())
            && self.id.starts_with(|c: char| c.is_ascii_lowercase())
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !matches!(
                self.id.as_str(),
                "orbit" | "needle" | "mono" | "delta" | "split" | "ribbon"
            )
            && matches!(
                self.style.as_str(),
                "classic" | "sakura" | "triangles" | "jkps"
            )
            && !self.name.trim().is_empty()
            && self.name.len() <= 48
            && self
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || " .-_".contains(c))
            && valid_color(&self.color)
            && valid_color(&self.text)
    }
    /// Create a new standalone JKPS color preset. Never overwrite existing settings.
    /// # Errors
    /// Returns an error for invalid grants, existing directories and failed writes.
    pub fn save_theme(&self, root: &Path) -> Result<PathBuf> {
        if !self.valid() || !self.theme() || !osu_media::pinned_directory(root) {
            return Err(BAD);
        }
        let fail = "Could not save the preset. Choose a writable folder without an existing copy.";
        let path = root.join(format!("Toolbox-{}", self.id));
        fs::create_dir(&path).map_err(|_| fail)?;
        if !osu_media::pinned_directory(&path) {
            return Err(fail);
        }
        let cfg = path.join("JKPS.cfg");
        let rgba = |color: &str| -> Result<String> {
            let rgb = u32::from_str_radix(&color[1..], 16).map_err(|_| BAD)?;
            Ok(format!(
                "{},{},{},255",
                rgb >> 16,
                (rgb >> 8) & 255,
                rgb & 255
            ))
        };
        let destination = community::Destination::new(path)?;
        let mut file = tempfile::NamedTempFile::new_in(destination.path()?).map_err(|_| fail)?;
        writeln!(
            file,
            "[Button graphics]\nTexture color: {}\n\n[Buttons text]\nText color: {}",
            rgba(&self.color)?,
            rgba(&self.text)?
        )
        .map_err(|_| fail)?;
        file.as_file().sync_all().map_err(|_| fail)?;
        destination.path()?;
        file.persist_noclobber(&cfg).map_err(|_| fail)?;
        Ok(cfg)
    }
}

fn parse(bytes: &[u8]) -> Result<Vec<Recipe>> {
    if bytes.len() > LIMIT {
        return Err(BAD);
    }
    let index: Index = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    let mut ids = HashSet::new();
    if index.version != 1
        || index.items.is_empty()
        || index.items.len() > 128
        || !index
            .items
            .iter()
            .all(|r| r.valid() && !r.id.starts_with("custom-") && ids.insert(&r.id))
    {
        return Err(BAD);
    }
    Ok(index.items)
}

pub(crate) fn bundled(id: &str) -> Option<Recipe> {
    parse(BUILTINS).ok()?.into_iter().find(|r| r.id == id)
}

/// Resolve window dimensions only for recognized, matching counter IDs.
pub fn size(id: &str, recipe: Option<&Recipe>) -> Option<(u32, u32)> {
    match recipe {
        Some(r) if r.valid() && r.id == id && !r.theme() => Some((360, 108)),
        Some(_) => None,
        None => crate::dimensions(id),
    }
}

/// Fetch only the fixed project catalog. Caller sets the startup deadline.
/// # Errors
/// Rejects network failures and invalid or oversized responses.
pub async fn download() -> Result<Vec<u8>> {
    let data = community::fetch(
        &community::client()?,
        SOURCE.parse().map_err(|_| BAD)?,
        LIMIT,
    )
    .await?;
    parse(&data)?;
    Ok(data)
}

fn cache(root: &Path, bytes: &[u8]) -> Option<()> {
    let mut file = tempfile::NamedTempFile::new_in(root).ok()?;
    file.write_all(bytes).ok()?;
    file.as_file().sync_all().ok()?;
    file.persist(root.join("catalog.json")).ok()?;
    Some(())
}

/// Scan two shallow directories and merge additions without overriding shipped IDs.
/// # Errors
/// Rejects redirected library roots or invalid updates.
pub fn discover(root: &Path, update: Option<&[u8]>) -> Result<(Vec<Recipe>, bool)> {
    let fail = "Cannot open the custom counters folder.";
    fs::create_dir_all(root).map_err(|_| fail)?;
    if !osu_media::pinned_directory(root) {
        return Err(fail);
    }
    let mut result = parse(BUILTINS)?;
    let mut ids: HashSet<_> = result.iter().map(|r| r.id.clone()).collect();
    let mut saved = true;
    let remote = if let Some(data) = update {
        let entries = parse(data)?;
        saved = cache(root, data).is_some();
        entries
    } else {
        osu_media::safe_file(root, &root.join("catalog.json"))
            .and_then(|f| osu_media::read_file(&f, LIMIT).ok())
            .and_then(|data| parse(&data).ok())
            .unwrap_or_default()
    };
    for r in remote {
        if ids.insert(r.id.clone()) {
            result.push(r)
        }
    }
    for kind in ["tosu", "jkps"] {
        let dir = root.join(kind);
        if !dir.exists() {
            let _ = fs::create_dir(&dir);
        }
        if !osu_media::pinned_directory(&dir) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.take(64).flatten() {
            let path = entry.path();
            if !osu_media::pinned_directory(&path) {
                continue;
            }
            let Some(file) = osu_media::safe_file(&path, &path.join("design.json")) else {
                continue;
            };
            let Ok(data) = osu_media::read_file(&file, 4096) else {
                continue;
            };
            let Ok(mut recipe) = serde_json::from_slice::<Recipe>(&data) else {
                continue;
            };
            if !recipe.valid()
                || recipe.id.len() > 24
                || recipe.theme() != (kind == "jkps")
                || entry.file_name().to_str() != Some(recipe.id())
            {
                continue;
            }
            recipe.id = format!("custom-{kind}-{}", recipe.id);
            if recipe.valid() && ids.insert(recipe.id.clone()) {
                result.push(recipe)
            }
        }
    }
    Ok((result, saved))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_updates_cache_and_exports() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let data = String::from_utf8(BUILTINS.to_vec())?.replace("retro", "classic-blue");
        let fresh = discover(dir, Some(data.as_bytes()))?.0;
        assert!(fresh.iter().any(|r| r.id() == "classic-blue"));
        for bad in [
            data.replace("classic-blue", "../x"),
            data.replace("classic-blue", "sakura"),
            data.replace("classic-blue", "orbit"),
            data.replace("classic-blue", "<script>"),
            data.replace("classic-blue", "x\",\"url\":\"https://example.com"),
        ] {
            assert!(discover(dir, Some(bad.as_bytes())).is_err())
        }
        let local = dir.join("tosu/retro");
        fs::create_dir(&local)?;
        fs::write(
            local.join("design.json"),
            serde_json::to_vec(&bundled("retro").ok_or(BAD)?)?,
        )?;
        let cached = discover(dir, None)?.0;
        assert!(cached.iter().any(|r| r.id() == "classic-blue"));
        let design = cached
            .iter()
            .find(|r| r.id() == "custom-tosu-retro")
            .ok_or(BAD)?;
        crate::publish_recipe(dir, design.id(), Some(design))?;
        let js = fs::read_to_string(dir.join("Toolbox-Custom-tosu-retro/counter.js"))?;
        assert!(js.contains("custom-tosu-retro") && !js.contains("import bundled"));
        let theme = bundled("tidal").ok_or(BAD)?;
        let cfg = theme.save_theme(dir)?;
        assert!(theme.save_theme(dir).is_err());
        let mut session = crate::Session::default();
        session.select_theme(cfg)?;
        assert_eq!(session.themes()[0].color, "#174567");
        Ok(())
    }
}
