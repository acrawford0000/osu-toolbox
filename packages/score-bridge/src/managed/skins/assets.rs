use crate::managed::Reply;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const BAD: &str = "Choose a readable skin folder or a valid .osk file.";
pub(super) const LARGE: &str = "This skin exceeds the viewer's size limits.";
pub(super) const ENTRIES: usize = 4096;
pub(super) const MAX: usize = 48 << 20;
pub(super) type Files = BTreeMap<String, String>;

pub(super) fn name(path: &str) -> Option<String> {
    if path.len() > 1024 || path.contains(':') || path.chars().any(char::is_control) {
        return None;
    }
    let normalized = path.replace('\\', "/");
    if normalized.split('/').any(|c| matches!(c, "" | "." | "..")) {
        return None;
    }
    Some(normalized.to_lowercase())
}

pub(super) fn config(key: &str) -> Option<usize> {
    match key {
        "skin.ini" | "skininfo.json" => Some(256 << 10),
        "playfield.json" | "mainhudcomponents.json" => Some(1 << 20),
        _ => None,
    }
}

fn stem(key: &str) -> Option<(&str, &str)> {
    let (stem, ext) = key.rsplit_once('.')?;
    Some((stem.strip_suffix("@2x").unwrap_or(stem), ext))
}

fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp")
}

pub(super) fn gameplay(key: &str) -> Option<usize> {
    let (stem, ext) = stem(key)?;
    if stem.contains('/') {
        return None;
    }
    match ext {
        "png" | "jpg" | "jpeg" | "webp"
            if matches!(
                stem,
                "sliderb"
                    | "circle"
                    | "spinner-circle"
                    | "spinner-background"
                    | "spinner-bottom"
                    | "spinner-top"
                    | "spinner-middle"
                    | "spinner-middle2"
                    | "spinner-glow"
                    | "spinner-approachcircle"
            ) || [
                "approachcircle",
                "cursor",
                "default-",
                "followpoint",
                "fruit-",
                "hit0",
                "hit50",
                "hit100",
                "hit300",
                "hitcircle",
                "inputoverlay-",
                "lighting",
                "mania-",
                "particle",
                "reversearrow",
                "score-",
                "scorebar-",
                "slider",
                "taiko",
            ]
            .iter()
            .any(|prefix| stem.starts_with(prefix)) =>
        {
            Some(8 << 20)
        }
        "wav" | "ogg" | "mp3" => {
            let stem = stem.strip_prefix("taiko-").unwrap_or(stem);
            let sample = ["normal-", "soft-", "drum-"]
                .into_iter()
                .find_map(|set| stem.strip_prefix(set))
                .unwrap_or(stem);
            matches!(
                sample,
                "hitnormal" | "hitfinish" | "hitwhistle" | "hitclap" | "slidertick"
            )
            .then_some(1 << 20)
        }
        _ => None,
    }
}

#[derive(Default)]
struct References {
    images: BTreeSet<String>,
    prefixes: BTreeMap<String, String>,
}

impl References {
    fn extend(&mut self, key: &str, bytes: &[u8]) {
        if key == "skin.ini" {
            let text = match bytes {
                [0xff, 0xfe, rest @ ..] | [0xfe, 0xff, rest @ ..] => {
                    let decode = if bytes[0] == 0xff {
                        u16::from_le_bytes
                    } else {
                        u16::from_be_bytes
                    };
                    std::borrow::Cow::Owned(
                        char::decode_utf16(rest.as_chunks::<2>().0.iter().copied().map(decode))
                            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                            .collect(),
                    )
                }
                _ => String::from_utf8_lossy(bytes),
            };
            for line in text.trim_start_matches('\u{feff}').lines() {
                let Some((setting, value)) = line.split_once(':') else {
                    continue;
                };
                let setting = setting.trim().to_ascii_lowercase();
                let value = value.split_once("//").map_or(value, |(value, _)| value);
                let Some(value) = name(value.trim().trim_matches('"')) else {
                    continue;
                };
                if matches!(
                    setting.as_str(),
                    "hitcircleprefix" | "scoreprefix" | "comboprefix"
                ) {
                    self.prefixes.insert(setting, format!("{value}-"));
                } else if setting.starts_with("noteimage")
                    || setting.starts_with("keyimage")
                    || matches!(
                        setting.as_str(),
                        "stageleft"
                            | "stageright"
                            | "stagebottom"
                            | "stagehint"
                            | "stagelight"
                            | "lightingn"
                            | "lightingl"
                            | "hit0"
                            | "hit50"
                            | "hit100"
                            | "hit200"
                            | "hit300"
                            | "hit300g"
                    )
                {
                    let mut value = value;
                    if let Some((base, ext)) = stem(&value)
                        && is_image(ext)
                    {
                        value.truncate(base.len());
                    }
                    self.images.insert(value);
                }
            }
        } else if let Ok(json) =
            serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        {
            self.sprites(&json);
        }
    }

    fn sprites(&mut self, value: &Value) {
        match value {
            Value::Object(values) => {
                if let Some(sprite) = values
                    .get("sprite_name")
                    .and_then(Value::as_str)
                    .and_then(name)
                {
                    self.images.insert(sprite);
                }
                for value in values.values() {
                    self.sprites(value);
                }
            }
            Value::Array(values) => {
                for value in values {
                    self.sprites(value);
                }
            }
            _ => {}
        }
    }

    fn allowance(&self, key: &str) -> Option<usize> {
        let (stem, ext) = stem(key)?;
        if !is_image(ext) {
            return None;
        }
        (self.images.contains(stem)
            || self.images.contains(family(stem).0)
            || self.images.contains(key)
            || self.images.contains(&format!("{stem}.{ext}"))
            || self.prefixes.values().any(|p| stem.starts_with(p)))
        .then_some(8 << 20)
    }
}

// Match the decoded-image budget in skin.ts. A large animation may fit in
// full at standard density even when its @2x frames would exhaust the budget.
const PIXELS: usize = 32_000_000;
struct Texture {
    key: String,
    pixels: usize,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Variants {
    standard: Option<Texture>,
    double: Option<Texture>,
}

impl Variants {
    fn best(&self) -> Option<&Texture> {
        self.double.as_ref().or(self.standard.as_ref())
    }
}

type Frames = BTreeMap<(u32, String), Variants>;

fn family(stem: &str) -> (&str, u32) {
    let suffix = stem
        .strip_prefix("sliderb")
        .map(|n| ("sliderb", n))
        .or_else(|| stem.rsplit_once('-'));
    if let Some((prefix, n)) = suffix
        && let Ok(frame) = n.parse()
    {
        return (prefix, frame);
    }
    (stem, 0)
}

#[derive(Default)]
struct Assets {
    files: Files,
    bytes: usize,
    textures: BTreeMap<String, Frames>,
    references: References,
    limited: bool,
    unreadable_sounds: bool,
}

impl Assets {
    fn insert(&mut self, key: String, bytes: Vec<u8>, limit: usize) -> Reply<()> {
        self.bytes += bytes.len();
        if bytes.len() > limit || self.bytes > MAX {
            return Err(LARGE);
        }
        if config(&key).is_some() {
            self.references.extend(&key, &bytes);
        } else if let Some((name, ext)) = stem(&key).filter(|(_, ext)| is_image(ext)) {
            if !still_image(ext, &bytes) {
                return Ok(());
            }
            let Ok(dim) = imagesize::blob_size(&bytes) else {
                return Ok(());
            };
            if dim.width == 0 || dim.height == 0 {
                return Ok(());
            }
            if dim.width > 8192 || dim.height > 8192 {
                self.limited = true;
                return Ok(());
            }
            let (group, frame) = family(name);
            let variants = self
                .textures
                .entry(group.into())
                .or_default()
                .entry((frame, name.into()))
                .or_default();
            let slot = if key[name.len()..].starts_with("@2x.") {
                &mut variants.double
            } else {
                &mut variants.standard
            };
            if slot.is_none() || ext == "png" {
                *slot = Some(Texture {
                    key,
                    pixels: dim.width * dim.height,
                    bytes,
                });
            }
            return Ok(());
        } else if bytes.is_empty() {
            // Empty sample placeholders in existing skins explicitly mute a slot.
        } else if !verifier_core::valid_skin_sample(&bytes) {
            let source_size = bytes.len();
            if let Some(wave) =
                verifier_core::skin_sound_wave(bytes, 5.).filter(|wave| wave.len() <= 1 << 20)
            {
                // Keep the expanded-input charge even for a large padded
                // file that decodes to a single silent frame.
                let projected = self.bytes + wave.len().saturating_sub(source_size);
                if projected <= MAX {
                    self.bytes = projected;
                    self.files.insert(key, STANDARD.encode(wave));
                } else {
                    self.limited = true;
                }
            } else {
                self.unreadable_sounds = true;
            }
            return Ok(());
        }
        self.files.insert(key, STANDARD.encode(bytes));
        Ok(())
    }

    fn finish(mut self, mut remaining: usize) -> Reply<Files> {
        let mut groups: Vec<_> = self
            .textures
            .into_values()
            .map(|frames| {
                let pixels = frames
                    .values()
                    .filter_map(Variants::best)
                    .map(|t| t.pixels as u64)
                    .sum::<u64>();
                let standard = frames
                    .values()
                    .filter_map(|pair| pair.standard.as_ref().or(pair.double.as_ref()))
                    .map(|t| t.pixels as u64)
                    .sum::<u64>();
                (pixels, standard.min(pixels), frames)
            })
            .collect();
        // Reserve a complete copy of every family before spending pixels on
        // HD upgrades. Keep the density consistent across animation frames.
        groups.sort_by_key(|(pixels, _, _)| *pixels);
        let mut reserve: u64 = groups.iter().map(|(_, minimum, _)| *minimum).sum();
        for (pixels, minimum, frames) in groups {
            reserve -= minimum;
            let double = pixels == minimum || pixels + reserve <= remaining as u64;
            for pair in frames.into_values() {
                // Header checks can't guarantee a browser can decode the
                // payload. Keep a bounded fallback which is decoded only
                // on failure, never both copies in the live texture budget.
                if double
                    && let (Some(high), Some(low)) = (&pair.double, &pair.standard)
                    && low.pixels <= high.pixels
                {
                    self.files
                        .insert(low.key.clone(), STANDARD.encode(&low.bytes));
                }
                let image = if double {
                    pair.double.or(pair.standard)
                } else {
                    pair.standard.or(pair.double)
                };
                if let Some(image) = image {
                    let Some(left) = remaining.checked_sub(image.pixels) else {
                        self.limited = true;
                        break;
                    };
                    remaining = left;
                    self.files.insert(image.key, STANDARD.encode(image.bytes));
                }
            }
        }
        if self.files.is_empty() {
            return Err(if self.limited {
                LARGE
            } else {
                "No supported skin assets were found."
            });
        }
        if self.limited {
            self.files.insert("viewer-limited".into(), String::new());
        }
        if self.unreadable_sounds {
            self.files
                .insert("viewer-unreadable-sounds".into(), String::new());
        }
        Ok(self.files)
    }
}

fn still_png(bytes: &[u8]) -> Option<()> {
    let mut chunks = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    while !chunks.is_empty() {
        let (header, data) = chunks.split_at_checked(8)?;
        let size = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
        let rest = data.get(size.checked_add(4)?..)?;
        match &header[4..] {
            b"acTL" | b"fcTL" | b"fdAT" => return None,
            b"IEND" => return (size == 0 && rest.is_empty()).then_some(()),
            _ => {}
        }
        chunks = rest;
    }
    None
}

fn still_webp(bytes: &[u8]) -> Option<()> {
    let (riff, mut chunks) = bytes.split_at_checked(12)?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WEBP" {
        return None;
    }
    while !chunks.is_empty() {
        let (header, data) = chunks.split_at_checked(8)?;
        let size = u32::from_le_bytes(header[4..].try_into().ok()?) as usize;
        if matches!(&header[..4], b"ANIM" | b"ANMF")
            || (&header[..4] == b"VP8X" && *data.first()? & 2 != 0)
        {
            return None;
        }
        chunks = data.get(size.checked_add(size % 2)?..)?;
    }
    Some(())
}

pub(super) fn still_image(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "png" => still_png(bytes).is_some(),
        "webp" => still_webp(bytes).is_some(),
        "jpg" | "jpeg" => bytes.starts_with(b"\xFF\xD8\xFF"),
        _ => false,
    }
}

pub(super) enum Asset {
    Missing,
    Oversized,
    Bytes(Vec<u8>),
}

pub(super) fn read_file(path: &std::path::Path, limit: usize) -> Reply<Asset> {
    match osu_media::read_file(path, limit) {
        Ok(bytes) => Ok(Asset::Bytes(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => Ok(Asset::Oversized),
        Err(_) => Err(BAD),
    }
}

// A skin uses logical filenames for all sources. Select config first so it can
// opt additional sprites in without sending unused menu art or unrelated files.
use super::OverlayArt;

fn overlay_asset(key: &str, art: OverlayArt) -> bool {
    if key == "skin.ini" {
        return matches!(art, OverlayArt::Cursor);
    }
    let Some((base, ext)) = stem(key) else {
        return false;
    };
    if !is_image(ext) {
        return false;
    }
    let name = family(base).0;
    match art {
        OverlayArt::Cursor => matches!(name, "cursor" | "cursormiddle" | "cursortrail"),
        OverlayArt::Catcher => matches!(
            name,
            "fruit-catcher-idle" | "fruit-catcher-kiai" | "fruit-catcher-fail" | "fruit-ryuuta"
        ),
    }
}

pub(super) fn load<T>(
    art: Option<OverlayArt>,
    entries: BTreeMap<String, T>,
    mut read: impl FnMut(T, usize) -> Reply<Asset>,
) -> Reply<Files> {
    let mut assets = Assets::default();
    let (configs, media): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .filter(|(key, _)| art.is_none_or(|a| overlay_asset(key, a)))
        .partition(|(key, _)| config(key).is_some());
    for (key, entry) in configs.into_iter().chain(media) {
        let Some(limit) = config(&key)
            .or_else(|| gameplay(&key))
            .or_else(|| assets.references.allowance(&key))
        else {
            continue;
        };
        match read(entry, limit)? {
            Asset::Bytes(bytes) => assets.insert(key, bytes, limit)?,
            Asset::Missing => (),
            Asset::Oversized if config(&key).is_some() => return Err(LARGE),
            Asset::Oversized => assets.limited = true,
        }
    }
    if art.is_some() && assets.files.is_empty() && assets.textures.is_empty() && !assets.limited {
        return Ok(Files::new());
    }
    assets.finish(PIXELS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_reads_skip_unrelated_assets_before_io() -> Reply<()> {
        for (art, expected) in [
            (
                OverlayArt::Cursor,
                vec!["cursor-0@2x.png", "cursormiddle.png", "cursortrail.png"],
            ),
            (
                OverlayArt::Catcher,
                vec!["fruit-catcher-kiai-2.png", "fruit-ryuuta.png"],
            ),
        ] {
            let entries = [
                "cursor-0@2x.png",
                "cursortrail.png",
                "cursormiddle.png",
                "fruit-catcher-kiai-2.png",
                "fruit-ryuuta.png",
                "fruit-apple.png",
                "cursorbait.png",
                "normal-hitnormal.wav",
                "hitcircle.png",
                "playfield.json",
                "folder/cursor.png",
            ]
            .into_iter()
            .map(|key| (key.to_owned(), key))
            .collect();
            let mut reads = Vec::new();
            let files = load(Some(art), entries, |key, _| {
                reads.push(key);
                Ok(Asset::Missing)
            })?;
            assert!(files.is_empty());
            assert_eq!(reads, expected);
        }
        Ok(())
    }

    #[test]
    fn recognizes_animations_taiko_and_skin_config() {
        assert!(gameplay("play-skip-123@2x.png").is_none());
        assert!(gameplay("spinner-middle2@2x.png").is_some());
        assert!(gameplay("sliderb17@2x.png").is_some());
        assert!(gameplay("inputoverlay-key@2x.png").is_some());
        assert!(gameplay("followpoint-5.png").is_some());
        assert!(gameplay("taiko-soft-hitnormal.wav").is_some());
        assert!(gameplay("hitnormal.ogg").is_some());
        assert!(gameplay("cursor.svg").is_none());
        assert!(config("skininfo.json").is_some());
        assert!(config("readme.json").is_none());
    }

    #[test]
    fn chooses_a_complete_lower_density_animation_before_trimming() -> Reply<()> {
        let texture = |key: String, pixels| Texture {
            key,
            pixels,
            bytes: vec![1],
        };
        let make = || {
            let mut assets = Assets::default();
            let frames = assets.textures.entry("scorebar-colour".into()).or_default();
            for n in 0..12 {
                let key = format!("scorebar-colour-{n}");
                frames.insert(
                    (n, key.clone()),
                    Variants {
                        standard: Some(texture(format!("{key}.png"), 5)),
                        double: Some(texture(format!("{key}@2x.png"), 20)),
                    },
                );
            }
            assets.textures.entry("cursor".into()).or_default().insert(
                (0, "cursor".into()),
                Variants {
                    standard: None,
                    double: Some(texture("cursor@2x.png".into(), 4)),
                },
            );
            assets
        };
        let high = make().finish(244)?;
        assert!(high.contains_key("scorebar-colour-11@2x.png"));
        assert!(high.contains_key("scorebar-colour-11.png"));
        assert_eq!(high.len(), 25);
        let standard = make().finish(64)?;
        assert_eq!(standard.len(), 13);
        assert!(standard.contains_key("cursor@2x.png"));
        assert!(standard.contains_key("scorebar-colour-11.png"));
        let partial = make().finish(19)?;
        assert!(partial.contains_key("viewer-limited"));
        assert!(partial.contains_key("scorebar-colour-2.png"));
        assert!(!partial.contains_key("scorebar-colour-10.png"));
        assert_eq!(family("sliderb17"), ("sliderb", 17));
        assert_eq!(family("scorebar-colour-10"), ("scorebar-colour", 10));
        Ok(())
    }

    #[test]
    fn reserves_space_for_an_animation_before_upgrading_large_sprites() -> Reply<()> {
        let mut assets = Assets::default();
        for (name, pixels) in [
            ("cursor", 1),
            ("spinner-circle", 6),
            ("scorebar-colour", 11),
        ] {
            let texture = |suffix: &str, pixels| Texture {
                key: format!("{name}{suffix}.png"),
                pixels,
                bytes: vec![1],
            };
            assets.textures.entry(name.into()).or_default().insert(
                (0, name.into()),
                Variants {
                    standard: Some(texture("", pixels)),
                    double: Some(texture("@2x", pixels * 4)),
                },
            );
        }
        let files = assets.finish(22)?;
        assert!(files.contains_key("cursor@2x.png"));
        assert!(files.contains_key("spinner-circle.png"));
        assert!(!files.contains_key("spinner-circle@2x.png"));
        assert!(files.contains_key("scorebar-colour.png"));
        assert!(!files.contains_key("viewer-limited"));
        Ok(())
    }

    #[test]
    fn ignores_menu_animations_and_preserves_config_after_oversized_media() -> Reply<()> {
        let entries = BTreeMap::from([
            ("play-skip-1.png".into(), "skip"),
            ("songselect.json".into(), "menu"),
            ("cursor@2x.png".into(), "oversized"),
            ("skin.ini".into(), "config"),
        ]);
        let files = load(None, entries, |entry, _| match entry {
            "config" => Ok(Asset::Bytes(b"Name: Example".to_vec())),
            "oversized" => Ok(Asset::Oversized),
            _ => Err("unexpected read"),
        })?;
        assert!(files.contains_key("skin.ini") && files.contains_key("viewer-limited"));
        assert_eq!(
            load(None, BTreeMap::from([("skin.ini".into(), ())]), |(), _| Ok(
                Asset::Oversized
            )),
            Err(LARGE)
        );
        Ok(())
    }

    #[test]
    fn utf16_prefixes_load_nested_digits() {
        let mut refs = References::default();
        let text: Vec<_> = "\u{feff}ScorePrefix: digits/score"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        refs.extend("skin.ini", &text);
        assert!(refs.allowance("digits/score-1.png").is_some());
    }

    #[test]
    fn accepts_only_confined_logical_paths() {
        assert_eq!(
            name(r"Folder\Sprite.PNG").as_deref(),
            Some("folder/sprite.png")
        );
        for entry in [
            "../cursor.png",
            "assets/../cursor.png",
            "/skin.ini",
            "C:/cursor.png",
            "cursor.png:stream",
        ] {
            assert!(name(entry).is_none());
        }
    }

    #[test]
    fn lazer_layout_and_ini_opt_in_custom_sprites() {
        let mut refs = References::default();
        refs.extend(
            "playfield.json",
            br#"{"DrawableInfo":{"global":[{"Settings":{"sprite_name":"FX\\Glow.PNG"}}]}}"#,
        );
        refs.extend(
            "skin.ini",
            b"ScorePrefix: SAC\\Score\\Score\nNoteImage0H: Maniay-Hold",
        );
        assert!(refs.allowance("fx/glow@2x.png").is_some());
        assert!(refs.allowance("sac/score/score-9.png").is_some());
        assert!(refs.allowance("maniay-hold.png").is_some());
        assert!(refs.allowance("fx/private.png").is_none());
    }

    #[test]
    fn mania_includes_only_referenced_stage_and_animation_families() {
        let mut refs = References::default();
        refs.extend(
            "skin.ini",
            b"[Mania]\nKeys:4\nStageLeft: \"art\\border.png\"\nNoteImage0: art\\left\nHit300g: art\\max\nLightingL: art\\glow",
        );
        for key in [
            "art/border@2x.png",
            "art/left-0.png",
            "art/max-6@2x.png",
            "art/glow.png",
        ] {
            assert!(refs.allowance(key).is_some(), "{key}");
        }
        for key in ["art/max-alt.png", "art/max.mp3", "other/max-6.png"] {
            assert!(refs.allowance(key).is_none(), "{key}");
        }
    }

    #[test]
    fn shorter_audio_never_refunds_expanded_input() -> Reply<()> {
        let bytes =
            include_bytes!("../../../../../crates/verifier-core/tests/fixtures/empty-vorbis.ogg");
        let mut assets = Assets {
            bytes: MAX - bytes.len(),
            ..Assets::default()
        };
        assets.insert("normal-hitnormal.ogg".into(), bytes.to_vec(), 1 << 20)?;
        assert!(assets.files.contains_key("normal-hitnormal.ogg"));
        assert_eq!(assets.bytes, MAX);
        assert_eq!(assets.insert("skin.ini".into(), vec![0], 1), Err(LARGE));
        Ok(())
    }

    #[test]
    fn invalid_media_falls_back() -> Reply<()> {
        let mut assets = Assets::default();
        assets.insert("cursor.png".into(), b"\x89PNG\r\n\x1a\nacTL".to_vec(), 64)?;
        assets.insert(
            "normal-hitnormal.wav".into(),
            b"not a waveform".to_vec(),
            64,
        )?;
        assert!(assets.files.is_empty());
        Ok(())
    }
}
