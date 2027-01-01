//! Set-wide checks, independently implemented against Mapset Verifier v2.2.0
//! (Naxess and contributors, GPL-3.0, see docs/mapset-verifier.md).
//! Every lookup uses the provided manifest. Never resolve a map path on the host.

use crate::{Asset, Level, Map, Output, References};
use std::collections::{BTreeMap, BTreeSet};

mod audio;
pub(crate) use audio::Spectrum;
pub use audio::{skin_sound_wave, valid_skin_sample, waveform, waveform_peaks};
mod metadata;
mod resources;
pub(crate) use resources::Video;
mod samples;
mod skin;
#[cfg(test)]
mod tests;

pub(crate) fn run(maps: &[Map], files: &[Asset], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    let Some(first) = maps.first() else { return };
    metadata::check(maps, first, out);
    let mut assets = Assets {
        complete: !out.partial && !maps.iter().any(|m| m.incomplete),
        ..Assets::default()
    };
    let parsed: BTreeSet<_> = maps.iter().map(|m| m.file.as_str()).collect();
    for file in files {
        let key = path_key(&file.name);
        if assets.by_name.insert(key.clone(), file).is_some() || !safe(&key) {
            assets.complete = false;
            assets.ambiguous.insert(key.clone());
        }
        let (stem, ext) = split_extension(&key);
        // An empty .osu has no references. An unreadable or partially loaded
        // one can still refer to assets that are absent from the other maps.
        if ext == "osu" && !parsed.contains(file.name.as_str()) && !known_empty(file) {
            assets.complete = false;
        }
        if matches!(ext, "wav" | "ogg" | "mp3") {
            // osu! selects one extension when several variants exist.
            let priority = |ext: &str| match ext {
                "wav" => 0,
                "ogg" => 1,
                _ => 2,
            };
            let choice = assets
                .samples
                .entry(stem.to_owned())
                .or_insert_with(|| key.clone());
            if priority(ext) < priority(split_extension(choice).1) {
                *choice = key.clone();
            }
        }
    }
    check_files(maps, files, out);
    if cancelled() {
        return;
    }
    let events = resources::check(maps, first, &mut assets, out, cancelled);
    if cancelled() {
        return;
    }
    let sounds = samples::collect(maps, &mut assets, out, cancelled);
    if cancelled() {
        return;
    }
    audio::check(maps, &mut assets, &events, &sounds, out, cancelled);
    if cancelled() {
        return;
    }
    check_unused(maps, &assets, out);
    out.references_complete = assets.complete && !assets.capped;
    out.references = assets.links;
}

#[derive(Default)]
struct Assets<'a> {
    by_name: BTreeMap<String, &'a Asset>,
    samples: BTreeMap<String, String>,
    used: BTreeSet<String>,
    ambiguous: BTreeSet<String>,
    links: BTreeMap<String, References>,
    count: usize,
    capped: bool,
    complete: bool,
}

#[derive(Clone, Copy, Default)]
enum Origin {
    Difficulty(usize),
    Shared,
    #[default]
    Unknown,
}

impl<'a> Assets<'a> {
    // Keep the inspection budget independent of unused-file and media checks.
    fn mark(&mut self, key: &str, source: Origin) -> bool {
        let Some(file) = self.by_name.get(key) else {
            return false;
        };
        if !self.used.contains(key) {
            self.used.insert(key.to_owned());
        }
        if matches!(source, Origin::Unknown) || self.ambiguous.contains(key) {
            return true;
        }
        if self.count >= 16_384 {
            self.capped = true;
            return true;
        }
        let links = if let Some(existing) = self.links.get_mut(&file.name) {
            existing
        } else {
            self.links.entry(file.name.clone()).or_default()
        };
        let added = match source {
            Origin::Difficulty(index) => links.maps.insert(index),
            Origin::Shared => !std::mem::replace(&mut links.shared, true),
            Origin::Unknown => false,
        };
        self.count += usize::from(added);
        true
    }
}

fn path_key(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_lowercase()
}

pub(crate) fn safe(path: &str) -> bool {
    !path.contains([':', '\0']) && !path.split('/').any(|c| matches!(c, "" | ".." | "."))
}

fn split_extension(name: &str) -> (&str, &str) {
    name.rsplit_once('.')
        .filter(|(_, ext)| !ext.contains('/'))
        .unwrap_or((name, ""))
}

fn clean(field: &str) -> String {
    field
        .chars()
        .filter(|c| !r#"\/?*:|"<>"#.contains(*c))
        .collect()
}

fn base_name(map: &Map) -> String {
    format!(
        "{} - {} ({})",
        clean(map.get("Artist")),
        clean(map.get("Title")),
        clean(map.get("Creator"))
    )
}

fn label(map: &Map) -> &str {
    match map.get("Version") {
        "" => &map.file,
        name => name,
    }
}

fn known_empty(file: &Asset) -> bool {
    file.bytes.as_deref().is_some_and(|data| {
        data.len() as u64 == file.size
            && std::str::from_utf8(data)
                .is_ok_and(|s| s.trim_start_matches('\u{feff}').trim().is_empty())
    })
}

fn check_files(maps: &[Map], files: &[Asset], out: &mut Output) {
    const VALIDITY: &str = "CheckUpdateValidity";
    const EMPTY: &str = "CheckEmptyDifficultyFile";
    const ZERO: &str = "CheckZeroBytes";
    for id in [EMPTY, ZERO, VALIDITY] {
        out.ran(id, None);
    }
    for file in files {
        let name = &file.name;
        let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let len = leaf.encode_utf16().count();
        if len > 130 {
            out.issue(
                VALIDITY,
                None,
                Level::Warning,
                None,
                format!("Shorten {name} to at most 130 characters. Its name has {len}."),
            );
        }
        if split_extension(leaf).1.eq_ignore_ascii_case("osu") {
            if known_empty(file) {
                out.issue(
                    EMPTY,
                    None,
                    Level::Problem,
                    None,
                    format!("{name} contains no beatmap data."),
                );
            } else if file
                .bytes
                .as_deref()
                .is_none_or(|data| data.len() as u64 != file.size)
            {
                out.skip(EMPTY, None, "Some difficulty files were unavailable.");
            }
        } else if file.size == 0 {
            if file.bytes.is_some() {
                out.issue(
                    ZERO,
                    None,
                    Level::Problem,
                    None,
                    format!("{name} is empty. Remove it or add the intended content."),
                );
            } else {
                out.skip(
                    ZERO,
                    None,
                    "A resource was unavailable and its size is unknown.",
                );
            }
        }
    }
    for map in maps {
        let expected = format!("{} [{}].osu", base_name(map), clean(map.get("Version")));
        let leaf = map.file.rsplit(['/', '\\']).next().unwrap_or(&map.file);
        if expected.to_lowercase() != leaf.to_lowercase() {
            out.issue(
                VALIDITY,
                None,
                Level::Warning,
                None,
                format!("Rename {leaf} to {expected} so stable can find updates."),
            );
        }
    }
}

fn check_unused(maps: &[Map], assets: &Assets<'_>, out: &mut Output) {
    const RULE: &str = "CheckUnusedFiles";
    if !assets.complete {
        out.skip(
            RULE,
            None,
            "A partial manifest or unresolved references prevent reliable unused-file detection.",
        );
        return;
    }
    out.ran(RULE, None);
    let skin = skin::Skin::for_set(maps, assets);
    for (key, file) in &assets.by_name {
        let leaf = key.rsplit('/').next().unwrap_or(key);
        let (stem, ext) = split_extension(leaf);
        if ext == "osu" || leaf == "thumbs.db" || assets.used.contains(key) {
            continue;
        }
        match skin.classify(stem, ext) {
            skin::Use::Stable => continue,
            skin::Use::Lazer => {
                out.issue(
                    RULE,
                    None,
                    Level::Info,
                    None,
                    format!("{} may be used only by lazer.", file.name),
                );
                continue;
            }
            skin::Use::Unused => {}
        }
        if let Some(selected) = assets
            .samples
            .get(split_extension(key).0)
            .filter(|s| assets.used.contains(*s))
        {
            out.issue(
                RULE,
                None,
                Level::Problem,
                None,
                format!(
                    "{} is unused. The sample resolves to {selected}.",
                    file.name
                ),
            );
        } else {
            out.issue(
                RULE,
                None,
                Level::Problem,
                None,
                format!("No difficulty or storyboard uses {}.", file.name),
            );
        }
    }
}
