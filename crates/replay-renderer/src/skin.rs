//! Worker-side projection of a granted local skin. No paths leave this module.
#![forbid(unsafe_code)]

use base64::{Engine, engine::general_purpose::STANDARD};
use image::{
    DynamicImage, ImageDecoder, Limits,
    codecs::{jpeg::JpegDecoder, png::PngDecoder, webp::WebPDecoder},
};
use serde::de::{Deserializer, MapAccess, Visitor};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const BAD: &str = "Could not read the selected skin. Refresh the skin list.";
const LARGE: &str = "Too many files in this skin.";
const ENTRIES: usize = 4096;
const CONFIG: usize = 256 << 10;
const IMAGE: usize = 8 << 20;
const SOUND: usize = 1 << 20;
const EMPTY_PCM_WAV: &[u8; 44] =
    b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\0\0\0";
const PIXELS: u64 = 32_000_000;
/// Red, green and blue channels in the range 0–255.
pub type Rgb = [u8; 3];
/// A skin result with a displayable error that omits local paths.
pub type Reply<T> = Result<T, &'static str>;

/// A decoded still image or one animation frame.
pub struct Sprite {
    /// Horizontal pixel count.
    pub width: u32,
    /// Vertical pixel count.
    pub height: u32,
    /// Pixels per skin unit, either one or two.
    pub density: u8,
    /// Row-major RGBA8 pixels with straight alpha.
    pub rgba: Vec<u8>,
}

/// Origin of the skin selection, independent of individual asset fallbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Built-in renderer defaults.
    Toolbox,
    /// Selected stable skin directory.
    Stable,
    /// Installed lazer skin or extracted lazer snapshot.
    Lazer,
}

/// Origin of the selected combo colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    /// Toolbox default colors.
    Toolbox,
    /// Explicit combo colors from skin.ini.
    Ini,
    /// Recognized lazer base skin from skininfo.json.
    LazerBase,
}

/// Reason a requested skin asset was unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// No matching entry.
    Missing,
    /// An inaccessible, damaged or unsupported asset.
    Unreadable,
    /// A file or decode budget was exceeded.
    Limit,
}

/// Native legacy counter coordinates in 768-high HUD space.
/// Score and accuracy are top right. Combo uses the bottom left origin.
#[derive(Clone, Copy, Debug)]
pub struct CounterPlacement {
    /// Offset from the counter's anchor.
    pub offset: [f32; 2],
    /// Sprite scaling after density correction.
    pub scale: [f32; 2],
}

impl CounterPlacement {
    fn new(y: f32, scale: f32) -> Self {
        Self {
            offset: [0., y],
            scale: [scale; 2],
        }
    }
}

/// Gameplay assets prepared for rendering and playback on either host.
pub struct Skin {
    /// Origin of the selected skin.
    pub source: Source,
    /// Display name from metadata, configuration or a generic fallback.
    pub name: String,
    /// Up to eight combo colors in numeric order.
    pub colors: Vec<Rgb>,
    /// Where the combo colors came from.
    pub palette: Palette,
    /// Legacy catch hyperdash outline.
    pub hyper_dash: Option<Rgb>,
    /// Optional slider outline color.
    pub slider_border: Option<Rgb>,
    /// Optional slider body color override.
    pub slider_track: Option<Rgb>,
    /// Optional slider ball color.
    pub slider_ball: Option<Rgb>,
    /// Whether the ball may take the combo tint.
    pub slider_ball_tint: bool,
    /// Whether the ball flips on direction changes.
    pub slider_ball_flip: bool,
    /// Whether the overlay draws over the hit circle number.
    pub overlay_above_number: bool,
    /// Normalized asset stem before the hit circle digit suffix.
    pub hit_circle_prefix: String,
    /// Signed overlap between adjacent digits in logical skin units.
    pub hit_circle_overlap: f32,
    /// Legacy score and combo artwork, including custom mania stage digits.
    pub score_prefix: String,
    /// Override for the stage combo font. Defaults to the literal prefix “score”.
    pub combo_prefix: Option<String>,
    /// Logical spacing adjustments for the score and combo counters.
    pub score_overlap: f32,
    /// Logical spacing adjustment for the combo counter.
    pub combo_overlap: f32,
    /// Standard legacy score, accuracy and combo anchors, in that order.
    pub counters: [CounterPlacement; 3],
    /// Whether to anchor the cursor at its center.
    pub cursor_centre: bool,
    /// Whether the cursor grows on a press.
    pub cursor_expand: bool,
    /// Whether to rotate the cursor.
    pub cursor_rotate: bool,
    /// Whether additions also play the normal hit sample.
    pub layered_sounds: bool,
    /// Animation frames per second, with zero selecting automatic timing.
    pub frame_rate: f32,
    /// Legacy Mania settings by key count, with lowercase fields and trimmed values.
    pub mania: BTreeMap<u8, BTreeMap<String, String>>,
    /// Sprites keyed by lowercase stem without density suffix or extension.
    pub images: BTreeMap<String, Sprite>,
    /// PCM WAV samples keyed by lowercase stem.
    pub sounds: BTreeMap<String, Vec<u8>>,
    /// Rejected filenames, including failed HD candidates when SD succeeded.
    pub rejected: BTreeMap<String, Fallback>,
}
impl Default for Skin {
    fn default() -> Self {
        Self {
            source: Source::Toolbox,
            name: "Toolbox Default".into(),
            colors: vec![
                [100, 205, 233],
                [245, 136, 188],
                [147, 121, 233],
                [249, 187, 99],
            ],
            palette: Palette::Toolbox,
            hyper_dash: None,
            slider_border: None,
            slider_track: None,
            slider_ball: None,
            slider_ball_tint: false,
            slider_ball_flip: true,
            overlay_above_number: true,
            hit_circle_prefix: "default".into(),
            hit_circle_overlap: -2.,
            counters: [
                CounterPlacement::new(0., 0.96),
                CounterPlacement::new(38., 0.576),
                CounterPlacement::new(0., 1.28),
            ],
            score_prefix: "score".into(),
            combo_prefix: None,
            score_overlap: 0.,
            combo_overlap: 0.,
            cursor_centre: true,
            cursor_expand: true,
            cursor_rotate: true,
            layered_sounds: true,
            frame_rate: 0.,
            mania: BTreeMap::new(),
            images: BTreeMap::new(),
            sounds: BTreeMap::new(),
            rejected: BTreeMap::new(),
        }
    }
}

impl Skin {
    /// Look up a lowercase stem. A missing sliderb still resolves to the first numbered frame.
    pub fn image(&self, stem: &str) -> Option<&Sprite> {
        self.images.get(stem).or_else(|| {
            if stem != "sliderb" {
                return None;
            }
            self.images
                .iter()
                .filter_map(|(key, sprite)| Some((frame(key)?, sprite)))
                .min_by_key(|(index, _)| *index)
                .map(|(_, sprite)| sprite)
        })
    }

    /// Only call for missing stems. Successful selections retain their real density.
    pub fn fallback(&self, stem: &str) -> Fallback {
        self.rejected
            .iter()
            .find_map(|(key, reason)| {
                let base = key.rsplit_once('.')?.0;
                let base = base.strip_suffix("@2x").unwrap_or(base);
                (base == stem || (stem == "sliderb" && frame(base).is_some())).then_some(*reason)
            })
            .unwrap_or(Fallback::Missing)
    }

    fn counter_layout(&mut self, text: &str) -> Option<()> {
        let layout: serde_json::Value = serde_json::from_str(text).ok()?;
        let targets = layout.get("DrawableInfo")?;
        for entry in ["global", "osu"]
            .iter()
            .filter_map(|key| targets.get(*key)?.as_array())
            .flatten()
            .take(2048)
        {
            let Some(name) = entry
                .get("Type")
                .and_then(|v| v.as_str())
                .and_then(|v| v.split(',').next()?.rsplit('.').next())
            else {
                continue;
            };
            let (counter, anchor) = match name {
                "LegacyScoreCounter" => (0, 33),
                "LegacyAccuracyCounter" => (1, 33),
                "LegacyDefaultComboCounter" => (2, 12),
                _ => continue,
            };
            if entry["Anchor"].as_i64() != Some(anchor)
                || entry["Origin"].as_i64() != Some(anchor)
                || entry["Rotation"].as_f64().unwrap_or(0.) != 0.
            {
                continue;
            }
            let offset = ["x", "y"].map(|k| entry["Position"][k].as_f64().unwrap_or(0.) as f32);
            let scale = ["x", "y"].map(|k| entry["Scale"][k].as_f64().unwrap_or(1.) as f32);
            if offset.iter().all(|x| x.abs() <= 4096.)
                && scale.iter().all(|s| (0.01..=8.).contains(s))
            {
                self.counters[counter] = CounterPlacement { offset, scale };
            }
        }
        Some(())
    }

    fn metadata(&mut self, text: &str) -> Option<()> {
        let info: serde_json::Value = serde_json::from_str(text).ok()?;
        let info = info.as_object()?;
        if let Some(name) = info
            .get("Name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.name = name.chars().take(96).collect();
        }
        let base = info
            .get("InstantiationInfo")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let values: [u32; 4] = match base.split(',').next()?.rsplit('.').next()? {
            "ArgonSkin" => [0xff86be, 0x7bccff, 0xffd681, 0xb395fd],
            "ArgonProSkin" => [0xf5b055, 0x4cd3d5, 0xf785ce, 0xa486f5],
            "TrianglesSkin" | "DefaultSkin" => [0x70e7e8, 0xfcd455, 0xa683ff, 0xf68596],
            "RetroSkin" => [0xedb136, 0xe85456, 0x79ae60, 0x57afdb],
            _ => return Some(()),
        };
        self.colors = values
            .map(|v| {
                let [_, r, g, b] = v.to_be_bytes();
                [r, g, b]
            })
            .to_vec();
        self.palette = Palette::LazerBase;
        Some(())
    }

    fn save_mania(&mut self, fields: BTreeMap<String, String>) {
        if let Some(keys) = fields.get("keys").and_then(|v| v.parse::<u8>().ok())
            && (1..=18).contains(&keys)
        {
            self.mania.insert(keys, fields);
        }
    }

    fn ini(&mut self, text: &str) {
        let mut colors = BTreeMap::new();
        let mut mania = None;
        for line in text.lines().map(str::trim) {
            if let Some((header, _)) = line.strip_prefix('[').and_then(|v| v.split_once(']')) {
                if let Some(fields) = mania.take() {
                    self.save_mania(fields);
                }
                mania = header.eq_ignore_ascii_case("mania").then(BTreeMap::new);
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.split_once(" //").map_or(value, |v| v.0);
            let value = value.split_once("\t//").map_or(value, |v| v.0).trim();
            if let Some(fields) = &mut mania {
                if !key.is_empty() && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                    fields.insert(key, value.to_owned());
                }
                continue;
            }
            match key.as_str() {
                "name" if self.name == "Custom skin" && !value.is_empty() => {
                    self.name = value.chars().take(96).collect()
                }
                "hyperdashfruit" => self.hyper_dash = rgb(value),
                "sliderborder" => self.slider_border = rgb(value),
                "slidertrackoverride" => self.slider_track = rgb(value),
                "sliderball" => self.slider_ball = rgb(value),
                "allowsliderballtint" => self.slider_ball_tint = value == "1",
                "sliderballflip" => self.slider_ball_flip = value != "0",
                "hitcircleoverlayabovenumber" | "hitcircleoverlayabovenumer" => {
                    self.overlay_above_number = value != "0"
                }
                "scoreprefix" => {
                    self.score_prefix = asset_stem(value).unwrap_or_else(|| "score".into())
                }
                "comboprefix" => self.combo_prefix = asset_stem(value),
                "combooverlap" | "scoreoverlap" => {
                    let overlap = value
                        .parse::<f32>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .unwrap_or(0.)
                        .clamp(-128., 128.);
                    if key == "combooverlap" {
                        self.combo_overlap = overlap;
                    } else {
                        self.score_overlap = overlap;
                    }
                }
                "hitcircleprefix" => {
                    self.hit_circle_prefix = asset_stem(value).unwrap_or_else(|| "default".into());
                }
                "hitcircleoverlap" => {
                    self.hit_circle_overlap = value
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .unwrap_or(-2.)
                        .clamp(-512., 512.);
                }
                "cursorcentre" => self.cursor_centre = value != "0",
                "cursorexpand" => self.cursor_expand = value != "0",
                "cursorrotate" => self.cursor_rotate = value != "0",
                "layeredhitsounds" => self.layered_sounds = value != "0",
                "animationframerate" => {
                    self.frame_rate = value
                        .parse()
                        .ok()
                        .filter(|&v| v > 0. && v <= 240.)
                        .unwrap_or_default()
                }
                key => {
                    if let Some(index) = key
                        .strip_prefix("combo")
                        .and_then(|v| v.parse::<u32>().ok())
                        && let Some(color) = rgb(value)
                    {
                        colors.insert(index, color);
                        if colors.len() > 8 {
                            colors.pop_last();
                        }
                    }
                }
            }
        }
        if let Some(fields) = mania {
            self.save_mania(fields);
        }
        if !colors.is_empty() {
            self.colors = colors.into_values().collect();
            self.palette = Palette::Ini;
        }
    }
}

fn rgb(value: &str) -> Option<Rgb> {
    let mut channels = value
        .split(',')
        .map(|s| s.trim().parse::<u32>().ok().map(|v| v.min(255) as u8));
    Some([channels.next()??, channels.next()??, channels.next()??])
}

fn config_text(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        let (units, remainder) = bytes[2..].as_chunks::<2>();
        if !remainder.is_empty() {
            return None;
        }
        let decode = if bytes[0] == 255 {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        return char::decode_utf16(units.iter().copied().map(decode))
            .collect::<Result<_, _>>()
            .ok();
    }
    Some(
        String::from_utf8_lossy(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)).into_owned(),
    )
}

fn frame(stem: &str) -> Option<u16> {
    let n = stem.strip_prefix("sliderb")?;
    (n.len() <= 4 && n.bytes().all(|c| c.is_ascii_digit())).then(|| n.parse().ok())?
}

fn sample(stem: &str) -> bool {
    let sample = ["normal-", "soft-", "drum-"]
        .iter()
        .find_map(|s| stem.strip_prefix(*s))
        .unwrap_or(stem);
    matches!(
        sample,
        "hitnormal" | "hitwhistle" | "hitfinish" | "hitclap" | "slidertick"
    )
}

enum File<'a> {
    Local(&'a Path, PathBuf),
    Store(&'a Path, String),
    Inline(Cow<'a, str>),
}

// The original 48 MiB projection expands to 64 MiB in base64. Allow
// additional space for keys, padding, and formatting in the JSON envelope.
const SNAPSHOT_BYTES: usize = 72 << 20;

// Unescaped base64 borrows the original input. Some JSON writers escape slashes.
#[derive(serde::Deserialize)]
struct Payload<'a>(#[serde(borrow)] Cow<'a, str>);

struct Dictionary;

impl<'de> Visitor<'de> for Dictionary {
    type Value = Vec<(String, File<'de>)>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a skin filename to base64 dictionary")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let mut files = Vec::new();
        // Borrow the payloads and count every entry, even duplicate or unused names.
        while let Some(name) = map.next_key::<String>()? {
            if files.len() == ENTRIES || name.len() > 1024 {
                return Err(serde::de::Error::custom(LARGE));
            }
            files.push((name, File::Inline(map.next_value::<Payload<'de>>()?.0)));
        }
        Ok(files)
    }
}

/// Load a selected historical lazer skin dictionary without consulting an installation.
///
/// Keys are filenames and values are plain standard base64 strings. Individual
/// asset failures appear in [Skin::rejected]. Names are never resolved as paths.
///
/// # Errors
/// Returns an error for an unreadable or oversized file, malformed dictionary,
/// conflicting gameplay filenames or a selection without supported entries.
pub fn snapshot(path: &Path) -> Reply<Skin> {
    const INVALID: &str = "Choose a readable skin snapshot within the viewer limits.";
    let bytes = osu_media::read_file(path, SNAPSHOT_BYTES).map_err(|_| INVALID)?;
    snapshot_bytes(&bytes)
}

/// Decode a bounded in-memory skin dictionary, without accessing disk.
///
/// # Errors
/// Rejects the same oversized or invalid input as [snapshot].
pub fn snapshot_bytes(bytes: &[u8]) -> Reply<Skin> {
    const INVALID: &str = "Choose a readable skin snapshot within the viewer limits.";
    if bytes.len() > SNAPSHOT_BYTES {
        return Err(INVALID);
    }
    let mut json =
        serde_json::Deserializer::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes));
    let files = (&mut json)
        .deserialize_map(Dictionary)
        .map_err(|_| INVALID)?;
    json.end().map_err(|_| INVALID)?;
    load(Source::Lazer, files)
}

/// Load a selected, pinned stable skin directory on a worker thread.
///
/// # Errors
/// Returns an error for stale or unreadable folders and invalid asset inventories.
pub fn stable(folder: &Path) -> Reply<Skin> {
    if !osu_media::pinned_directory(folder) {
        return Err(BAD);
    }
    let mut files = Vec::new();
    for item in fs::read_dir(folder).map_err(|_| BAD)?.take(ENTRIES + 1) {
        let entry = item.map_err(|_| BAD)?;
        files.push((
            entry.file_name().to_string_lossy().into_owned(),
            File::Local(folder, entry.path()),
        ));
    }
    load(Source::Stable, files)
}

/// Load a skin by manifest key from a pinned lazer installation on a worker thread.
///
/// # Errors
/// Returns an error for stale roots, unavailable manifests or invalid asset inventories.
pub fn lazer(root: &Path, key: &str) -> Reply<Skin> {
    if !osu_media::pinned_directory(root) {
        return Err(BAD);
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let manifest = osu_lazer::skin_manifest(root, key, || Instant::now() >= deadline)
        .map_err(|_| BAD)?
        .ok_or(BAD)?;
    if manifest.len() > ENTRIES {
        return Err(LARGE);
    }
    let files = manifest
        .into_iter()
        .map(|file| (file.name, File::Store(root, file.hash.unwrap_or_default())))
        .collect();
    load(Source::Lazer, files)
}

impl File<'_> {
    fn read(&self, limit: usize, remaining: &mut usize) -> Result<Vec<u8>, Fallback> {
        let limit = limit.min(*remaining);
        let bytes = match self {
            Self::Inline(encoded) => {
                if encoded.len() > limit.div_ceil(3) * 4 {
                    return Err(Fallback::Limit);
                }
                let data = STANDARD
                    .decode(encoded.as_bytes())
                    .map_err(|_| Fallback::Unreadable)?;
                if data.len() > limit {
                    return Err(Fallback::Limit);
                }
                data
            }
            Self::Local(root, path) => {
                if !osu_media::pinned_directory(root) {
                    return Err(Fallback::Unreadable);
                }
                read_asset(osu_media::safe_file(root, path), limit)?
            }
            Self::Store(root, hash) => {
                if !osu_media::pinned_directory(root) {
                    return Err(Fallback::Unreadable);
                }
                read_asset(osu_lazer::store_file(root, hash), limit)?
            }
        };
        *remaining -= bytes.len();
        if let Self::Store(_, hash) = self
            && !hash.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(&bytes)))
        {
            return Err(Fallback::Unreadable);
        }
        Ok(bytes)
    }
}

fn read_asset(path: Option<PathBuf>, limit: usize) -> Result<Vec<u8>, Fallback> {
    osu_media::read_file(&path.ok_or(Fallback::Unreadable)?, limit).map_err(|err| {
        match err.kind() {
            std::io::ErrorKind::FileTooLarge => Fallback::Limit,
            _ => Fallback::Unreadable,
        }
    })
}

// Dictionary key only. Never join it to a filesystem path.
fn asset_stem(value: &str) -> Option<String> {
    if value.len() > 240 || value.contains(':') || value.chars().any(char::is_control) {
        return None;
    }
    let key = value.replace('\\', "/").to_lowercase();
    for (depth, part) in key.split('/').enumerate() {
        if depth >= 8 || part.trim().is_empty() || part.trim_end().ends_with('.') {
            return None;
        }
    }
    Some(key)
}

pub(super) fn mania_references(skin: &Skin) -> BTreeSet<String> {
    // Root lighting sprites are implicit even without a LightingN/L key
    // in skin.ini. This also admits their numbered animation frames.
    let mut references = BTreeSet::from(["lightingn".to_owned(), "lightingl".to_owned()]);
    {
        for prefix in [
            skin.score_prefix.as_str(),
            skin.combo_prefix.as_deref().unwrap_or("score"),
        ] {
            references.extend((0..10).map(|n| format!("{prefix}-{n}")));
        }
        references.insert(format!(
            "{}-x",
            skin.combo_prefix.as_deref().unwrap_or("score")
        ));
        for suffix in ["dot", "percent"] {
            references.insert(format!("{}-{suffix}", skin.score_prefix));
        }
    }
    for (field, value) in skin.mania.values().flatten() {
        if !(field.starts_with("noteimage")
            || field.starts_with("keyimage")
            || matches!(
                field.as_str(),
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
            ))
        {
            continue;
        }
        let Some(name) = asset_stem(value.trim_matches('"')) else {
            continue;
        };
        let raw = match name.rsplit_once('.') {
            Some((base, "png" | "webp" | "jpg" | "jpeg")) => base,
            _ => &name,
        };
        references.insert(raw.strip_suffix("@2x").unwrap_or(raw).to_owned());
    }
    references
}

// Only descend through actual entries matching a configured directory. Never
// construct local paths from INI strings. Count every visited entry, even junk.
fn stable_subfolders(
    files: &mut Vec<(String, File<'_>)>,
    references: &BTreeSet<String>,
) -> Reply<()> {
    let mut folders = BTreeSet::new();
    for name in references {
        for (index, _) in name.match_indices('/') {
            folders.insert(&name[..index]);
        }
    }
    if folders.is_empty() {
        return Ok(());
    }
    let mut index = 0;
    while index < files.len() {
        let (name, file) = &files[index];
        index += 1;
        let File::Local(root, path) = file else {
            continue;
        };
        let root = *root;
        let prefix = name.to_lowercase();
        if !folders.contains(prefix.as_str()) || !osu_media::pinned_directory(path) {
            continue;
        }
        let Ok(entries) = fs::read_dir(path) else {
            continue;
        };
        for entry in entries {
            let entry = entry.map_err(|_| BAD)?;
            if files.len() >= ENTRIES {
                return Err(LARGE);
            }
            let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
            files.push((name, File::Local(root, entry.path())));
        }
    }
    Ok(())
}

pub(super) fn mode_rank(stem: &str, references: &BTreeSet<String>) -> Option<u16> {
    if stem.len() > 1024 || stem.contains([':', '\\']) || stem.chars().any(char::is_control) {
        return None;
    }
    let family = stem
        .rsplit_once('-')
        .filter(|(_, n)| n.parse::<u32>().is_ok());
    if references.contains(stem) {
        return Some(11000);
    }
    if family.is_some_and(|(base, _)| references.contains(base)) {
        return Some(11002);
    }
    if !stem.contains('/')
        && (stem == "spinner-circle"
            || stem.starts_with("taiko")
            || stem.starts_with("fruit-")
            || stem.starts_with("mania-"))
    {
        return Some(if family.is_some() { 11003 } else { 11001 });
    }
    None
}

fn priority(name: &str, prefix: &str, references: &BTreeSet<String>) -> Option<(u16, u8, usize)> {
    let (raw, ext) = name.rsplit_once('.')?;
    if sample(raw) && matches!(ext, "wav" | "ogg" | "mp3") {
        return Some((10, 0, ["wav", "ogg", "mp3"].iter().position(|&e| e == ext)?));
    }
    let stem = raw.strip_suffix("@2x").unwrap_or(raw);
    let rank = match stem {
        "hitcircle" | "hitcircleoverlay" | "cursor" | "sliderb" | "sliderb0" => 2,
        "approachcircle"
        | "cursormiddle"
        | "cursortrail"
        | "sliderfollowcircle"
        | "reversearrow"
        | "sliderstartcircle"
        | "sliderstartcircleoverlay"
        | "sliderendcircle"
        | "sliderendcircleoverlay"
        | "sliderscorepoint" => 3,
        _ if stem.rsplit_once('-').is_some_and(|(base, digit)| {
            base == prefix && matches!(digit.as_bytes(), [b'0'..=b'9'])
        }) =>
        {
            4
        }
        // Keep skin-defined standard judgement sprites and their numbered
        // frames, without displacing mandatory playfield and sound assets.
        _ if super::modes::result_sprite(stem) => 11004,
        // The desktop HUD samples these separately from the playfield atlas.
        "inputoverlay-key" | "scorebar-bg" | "scorebar-colour" | "scorebar-colour-0"
        | "scorebar-marker" | "scorebar-ki" | "scorebar-kidanger" | "scorebar-kidanger2" => 10999,
        // Even the last standard slider frame precedes optional mode art.
        _ => match frame(stem) {
            Some(index) => 20 + index,
            None => mode_rank(stem, references)?,
        },
    };
    Some((
        rank,
        u8::from(stem == raw),
        ["png", "webp", "jpg", "jpeg"]
            .iter()
            .position(|&e| e == ext)?,
    ))
}

fn load(source: Source, mut files: Vec<(String, File<'_>)>) -> Reply<Skin> {
    if files.len() > ENTRIES {
        return Err(LARGE);
    }
    let mut skin = Skin {
        name: "Custom skin".into(),
        source,
        ..Skin::default()
    };
    let mut remaining = 48 << 20;
    // Resolve settings before selecting digits, independent of dictionary order.
    let mut configured = false;
    for key in ["skininfo.json", "skin.ini"] {
        let mut configs = files
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(key));
        let Some((_, file)) = configs.next() else {
            continue;
        };
        if configs.next().is_some() {
            return Err(BAD);
        }
        configured = true;
        let result = file.read(CONFIG, &mut remaining).and_then(|bytes| {
            let text = config_text(&bytes).ok_or(Fallback::Unreadable)?;
            if key == "skin.ini" {
                skin.ini(&text);
                Ok(())
            } else {
                skin.metadata(&text).ok_or(Fallback::Unreadable)
            }
        });
        if let Err(reason) = result {
            skin.rejected.insert(key.into(), reason);
        }
    }
    if let Some((_, file)) = files
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("mainhudcomponents.json"))
        && let Ok(bytes) = file.read(CONFIG, &mut remaining)
        && let Some(text) = config_text(&bytes)
    {
        skin.counter_layout(&text);
    }
    let references = mania_references(&skin);
    if source == Source::Stable {
        stable_subfolders(&mut files, &references)?;
    }
    let mut selected = BTreeMap::new();
    for (mut name, file) in files {
        name = name.to_lowercase();
        if source == Source::Lazer && name.contains('\\') {
            name = name.replace('\\', "/");
        }
        if let Some(rank) = priority(&name, &skin.hit_circle_prefix, &references)
            && selected.insert((rank, name), file).is_some()
        {
            return Err(BAD);
        }
    }
    if !configured && selected.is_empty() {
        return Err("No supported gameplay assets found in this skin.");
    }
    let mut pixels = PIXELS;
    let mut audio = 8_000_000;
    for ((_, name), file) in selected {
        let Some((raw, ext)) = name.rsplit_once('.') else {
            continue;
        };
        let stem = raw.strip_suffix("@2x").unwrap_or(raw);
        let sound = matches!(ext, "wav" | "ogg" | "mp3");
        if (sound && skin.sounds.contains_key(stem)) || (!sound && skin.images.contains_key(stem)) {
            continue;
        }
        let limit = if sound { SOUND } else { IMAGE };
        let result = file.read(limit, &mut remaining).and_then(|bytes| {
            match ext {
                "wav" | "ogg" | "mp3" => {
                    // A zero-byte override suppresses the bank fallback in the released mixer.
                    let bytes = if bytes.is_empty() {
                        EMPTY_PCM_WAV.to_vec()
                    } else {
                        bytes
                    };
                    let wave =
                        verifier_core::skin_sound_wave(bytes, 5.).ok_or(Fallback::Unreadable)?;
                    if wave.len() > audio {
                        return Err(Fallback::Limit);
                    }
                    audio -= wave.len();
                    skin.sounds.insert(stem.to_owned(), wave);
                }
                _ => {
                    let sprite = decode(&bytes, ext, if raw == stem { 1 } else { 2 }, pixels)?;
                    pixels -= u64::from(sprite.width) * u64::from(sprite.height);
                    skin.images.insert(stem.to_owned(), sprite);
                }
            }
            Ok(())
        });
        if let Err(reason) = result {
            skin.rejected.insert(name, reason);
        }
    }
    Ok(skin)
}

fn image_error(error: image::ImageError) -> Fallback {
    match error {
        image::ImageError::Limits(_) => Fallback::Limit,
        _ => Fallback::Unreadable,
    }
}

fn decode(bytes: &[u8], ext: &str, density: u8, pixels: u64) -> Result<Sprite, Fallback> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 << 20);
    let input = Cursor::new(bytes);
    let mut decoder: Box<dyn ImageDecoder + '_> = match ext {
        "png" => {
            let decoder = PngDecoder::with_limits(input, limits.clone()).map_err(image_error)?;
            if decoder.is_apng().map_err(|_| Fallback::Unreadable)? {
                return Err(Fallback::Unreadable);
            }
            Box::new(decoder)
        }
        "webp" => {
            let decoder = WebPDecoder::new(input).map_err(|_| Fallback::Unreadable)?;
            if decoder.has_animation() {
                return Err(Fallback::Unreadable);
            }
            Box::new(decoder)
        }
        "jpg" | "jpeg" => Box::new(JpegDecoder::new(input).map_err(|_| Fallback::Unreadable)?),
        _ => return Err(Fallback::Unreadable),
    };

    let (width, height) = decoder.dimensions();
    let size = u64::from(width) * u64::from(height);
    if size == 0 || size > pixels.min(8_000_000) || decoder.total_bytes() > 64 << 20 {
        return Err(Fallback::Limit);
    }
    decoder.set_limits(limits).map_err(|_| Fallback::Limit)?;
    let rgba = DynamicImage::from_decoder(decoder)
        .map_err(image_error)?
        .into_rgba8()
        .into_raw();
    Ok(Sprite {
        width,
        height,
        density,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

    fn png() -> Vec<u8> {
        let mut data = Vec::new();
        PngEncoder::new(&mut data)
            .write_image(&[4, 5, 6, 128], 1, 1, ExtendedColorType::Rgba8)
            .expect("synthetic PNG");
        data
    }

    #[test]
    fn mania_sections_are_independent_and_last_layout_wins() {
        let mut skin = Skin::default();
        skin.ini("[mania]\nKeys: 4\nStageLeft: old\n[MANIA] // layout\nKeys:18\nColumnWidth:  8, 12 // spacing\n[mania]\nKeys:0\n[mania]\nKeys:19\n[Mania]\nNoteImage0: Mixed/Note.PNG\nKeys: 4\nCursorRotate: 0");
        assert_eq!(skin.mania.len(), 2);
        assert_eq!(skin.mania[&18]["columnwidth"], "8, 12");
        assert_eq!(skin.mania[&4]["noteimage0"], "Mixed/Note.PNG");
        assert!(!skin.mania[&4].contains_key("stageleft"));
        assert!(skin.cursor_rotate);
    }

    #[test]
    fn stable_reads_only_referenced_subfolder_art_and_mode_families() {
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("root");
        fs::create_dir_all(root.join("Art/Keys")).expect("folders");
        fs::write(
            root.join("skin.ini"),
            r#"[Mania]
Keys: 7
KeyImage0D: "art\KEYS\Down@2x.PNG"
NoteImage0H: Art/Keys/Head
StageLeft: ../escape
"#,
        )
        .expect("config");
        for name in [
            "TaikoHitCircle.png",
            "fruit-catcher-idle-0.png",
            "Mania-Note1.png",
            "Art/Keys/Down.png",
            "Art/Keys/Head-0@2x.png",
            "Art/Keys/Unused.png",
        ] {
            fs::write(root.join(name), png()).expect("sprite");
        }
        fs::write(root.join("Art/Keys/Down@2x.png"), b"bad").expect("broken");
        let skin = stable(&root).expect("stable");
        assert_eq!(skin.images.len(), 5);
        for stem in [
            "taikohitcircle",
            "fruit-catcher-idle-0",
            "mania-note1",
            "art/keys/down",
        ] {
            assert_eq!(skin.images[stem].density, 1);
        }
        assert_eq!(skin.images["art/keys/head-0"].density, 2);
        assert_eq!(skin.rejected["art/keys/down@2x.png"], Fallback::Unreadable);
    }

    #[test]
    fn snapshot_confines_mania_art_to_valid_references() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("skin.json");
        let entries = serde_json::json!({
            "skin.ini": STANDARD.encode(b"[Mania]\nKeys:4\nLightingN: fx/Glow\nStageHint: ../outside\nStageLight: C:/escape\nColour1: unrelated"),
            "FX\\GLOW@2x.png": STANDARD.encode(png()),
            "../outside.png": STANDARD.encode(png()),
            "C:/escape.png": STANDARD.encode(png()),
            "unrelated.png": STANDARD.encode(png()),
            "taiko/other.png": STANDARD.encode(png()),
            "fruit-apple-overlay.png": STANDARD.encode(png())
        });
        fs::write(&path, entries.to_string()).expect("snapshot");
        let skin = snapshot(&path).expect("load");
        assert_eq!(skin.images.len(), 2);
        assert_eq!(skin.images["fx/glow"].density, 2);
        assert!(skin.image("fruit-apple-overlay").is_some());
    }

    #[test]
    fn mode_art_follows_all_standard_frames() {
        let references = BTreeSet::from(["custom".to_owned()]);
        let rank = |name| priority(name, "default", &references).expect("supported");
        for name in [
            "custom.png",
            "taiko-bar-left.png",
            "fruit-drop.png",
            "mania-key1.png",
        ] {
            assert!(rank("sliderb9999.png") < rank(name));
        }
    }

    #[test]
    fn density_and_failed_hd_are_independent() {
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("root");
        for name in [
            "HitCircle.PNG",
            "hitcircle@2x.png",
            "Cursor.png",
            "sliderb10.png",
            "sliderb2@2x.png",
        ] {
            fs::write(root.join(name), png()).expect("sprite");
        }
        fs::write(root.join("cursor@2x.png"), b"truncated").expect("broken");
        let skin = stable(&root).expect("load");
        assert_eq!(skin.source, Source::Stable);
        assert_eq!(skin.images["hitcircle"].density, 2);
        assert_eq!(skin.images["cursor"].density, 1);
        assert_eq!(skin.images["cursor"].rgba, [4, 5, 6, 128]);
        assert_eq!(skin.image("sliderb").expect("frame").density, 2);
        assert_eq!(skin.rejected["cursor@2x.png"], Fallback::Unreadable);
        assert_eq!(skin.fallback("hitcircleoverlay"), Fallback::Missing);
    }

    #[test]
    fn ini_overrides_lazer_palette_in_numeric_order() {
        let mut skin = Skin::default();
        skin.metadata(r#"{"Name":"Test","InstantiationInfo":"Example.ArgonProSkin, example"}"#)
            .expect("base");
        assert_eq!(skin.palette, Palette::LazerBase);
        assert_eq!(skin.colors[0], [245, 176, 85]);
        let text = "\u{feff}[Colours]\r\nCombo10:255,256,0\nCombo2: 1, 2, 3 // test\nSliderBorder:4,5,6\n[Mania]\nCombo1:7,8,9";
        let raw: Vec<_> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        skin.ini(&config_text(&raw).expect("UTF16BE"));
        assert_eq!(skin.palette, Palette::Ini);
        assert_eq!(skin.colors, [[1, 2, 3], [255, 255, 0]]);
        assert_eq!(skin.slider_border, Some([4, 5, 6]));
        assert!(config_text(&[255, 254, 1]).is_none());
    }

    #[test]
    fn bounds_and_unsupported_names() {
        assert!(matches!(decode(&png(), "png", 1, 0), Err(Fallback::Limit)));
        assert!(decode(&png()[..12], "png", 1, PIXELS).is_err());
        for key in [
            "../cursor.png",
            "alt/hitcircle.png",
            "sliderb12345.png",
            "music.mp3",
            "cursor.gif",
        ] {
            assert!(priority(key, "default", &BTreeSet::new()).is_none());
        }
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("root");
        assert!(stable(&root).is_err());
        fs::File::create(root.join("cursor.png"))
            .expect("file")
            .set_len(IMAGE as u64 + 1)
            .expect("size");
        let skin = stable(&root).expect("load");
        assert_eq!(skin.fallback("cursor"), Fallback::Limit);
        assert_eq!(skin.palette, Palette::Toolbox);
    }

    #[test]
    fn store_digest_is_verified_before_use() {
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("root");
        let data = png();
        let digest = format!("{:x}", Sha256::digest(&data));
        let folder = root.join("files").join(&digest[..1]).join(&digest[..2]);
        fs::create_dir_all(&folder).expect("synthetic store");
        let path = folder.join(&digest);
        fs::write(&path, data).expect("asset");
        let read = || {
            load(
                Source::Lazer,
                vec![
                    ("cursor.png".into(), File::Store(&root, digest.clone())),
                    (
                        "Taiko-Bar-Left.png".into(),
                        File::Store(&root, digest.clone()),
                    ),
                ],
            )
            .expect("load")
        };
        assert!(read().image("cursor").is_some());
        assert!(read().image("taiko-bar-left").is_some());
        fs::write(path, b"changed").expect("replace");
        assert_eq!(read().fallback("cursor"), Fallback::Unreadable);
        assert_eq!(read().fallback("taiko-bar-left"), Fallback::Unreadable);
    }

    #[test]
    fn legacy_mute_is_preserved() {
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("root");
        let wave = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\0\0\0";
        fs::write(root.join("normal-hitnormal.wav"), wave).expect("mute");
        fs::write(root.join("drum-slidertick.wav"), []).expect("empty mute");
        let skin = stable(&root).expect("load");
        assert_eq!(&skin.sounds["normal-hitnormal"][44..], &[0, 0]);
        assert_eq!(&skin.sounds["drum-slidertick"][44..], &[0, 0]);
    }

    #[test]
    fn snapshot_mutes_win_by_extension_and_invalid_samples_do_not_become_mutes() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("skin.json");
        let json = serde_json::json!({
            "Normal-HitClap.WAV": "",
            "normal-hitclap.ogg": "%%%",
            "soft-hitfinish.wav": STANDARD.encode(b"RIFF"),
            "soft-hitfinish.ogg": "",
            "drum-hitnormal.mp3": STANDARD.encode(b"ID3"),
        });
        fs::write(&path, json.to_string()).expect("write synthetic snapshot");

        let skin = snapshot(&path).expect("load snapshot");

        assert_eq!(skin.sounds.len(), 2);
        for stem in ["normal-hitclap", "soft-hitfinish"] {
            let wave = &skin.sounds[stem];
            assert_eq!(&wave[..4], b"RIFF");
            assert_eq!(&wave[40..], &[2, 0, 0, 0, 0, 0]);
        }
        assert_eq!(skin.rejected.len(), 2);
        assert_eq!(skin.rejected["soft-hitfinish.wav"], Fallback::Unreadable);
        assert_eq!(skin.fallback("drum-hitnormal"), Fallback::Unreadable);
    }

    #[test]
    fn malformed_config_and_sprite_keep_defaults_and_valid_utf16le_settings() {
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("root");
        let ini: Vec<_> = "\u{feff}Name: Demo\nLayeredHitSounds: 0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(root.join("skin.ini"), ini).expect("settings");
        fs::write(root.join("skininfo.json"), b"{").expect("broken metadata");
        fs::write(root.join("sliderb0@2x.png"), &png()[..12]).expect("broken frame");
        fs::write(root.join("cursor.png"), png()).expect("valid cursor");

        let skin = stable(&root).expect("load remaining assets");

        assert_eq!(skin.name, "Demo");
        assert!(!skin.layered_sounds);
        assert_eq!(skin.palette, Palette::Toolbox);
        assert_eq!(skin.rejected["skininfo.json"], Fallback::Unreadable);
        assert!(skin.image("sliderb").is_none());
        assert_eq!(skin.fallback("sliderb"), Fallback::Unreadable);
        assert_eq!(skin.images["cursor"].rgba, [4, 5, 6, 128]);
    }

    #[test]
    fn hit_circle_snapshot_selects_only_configured_digits() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("synthetic.json");
        let mut entries = BTreeMap::new();
        for digit in 0..10 {
            entries.insert(
                format!("fonts/hitcircle/default-{digit}.png"),
                STANDARD.encode(png()),
            );
        }
        entries.insert(
            r"Fonts\HitCircle\Default-1@2x.PNG".into(),
            STANDARD.encode(png()),
        );
        entries.insert("fonts/hitcircle/default-2@2x.png".into(), "%%%".into());
        for key in [
            "default-1.png",
            "fonts/hitcircle/default-10.png",
            "fonts/hitcircle/cursor.png",
            "../fonts/hitcircle/default-3.png",
        ] {
            entries.insert(key.into(), "%%%".into());
        }
        entries.insert("Skin.ini".into(), STANDARD.encode(b"[Fonts]\nHitCirclePrefix: Fonts\\HitCircle\\Default\nHitCircleOverlap: 25 // test\n[Mania]\nHitCirclePrefix: other"));
        fs::write(&path, serde_json::to_vec(&entries).expect("dictionary")).expect("snapshot");
        let skin = snapshot(&path).expect("selected font");
        assert_eq!(skin.hit_circle_prefix, "fonts/hitcircle/default");
        assert_eq!(skin.hit_circle_overlap, 25.);
        assert_eq!(skin.images.len(), 10);
        assert_eq!(skin.images["fonts/hitcircle/default-1"].density, 2);
        assert_eq!(skin.images["fonts/hitcircle/default-2"].density, 1);
        assert_eq!(skin.rejected.len(), 1);
        assert_eq!(
            skin.rejected["fonts/hitcircle/default-2@2x.png"],
            Fallback::Unreadable
        );
    }

    #[test]
    fn hit_circle_defaults_and_untrusted_settings_are_bounded() {
        let mut skin = load(
            Source::Lazer,
            vec![(
                "Default-0.PNG".into(),
                File::Inline(Cow::Owned(STANDARD.encode(png()))),
            )],
        )
        .expect("default digit");
        assert_eq!(skin.images["default-0"].rgba, [4, 5, 6, 128]);
        assert_eq!(skin.hit_circle_overlap, -2.);
        for prefix in [
            "../font",
            "a/../b",
            "./font",
            "/font",
            "a//font",
            r"C:\font",
            r"\\server\font",
            "a/b/c/d/e/f/g/h/i",
        ] {
            assert!(asset_stem(prefix).is_none());
        }
        for (raw, expected) in [
            ("NaN", -2.),
            ("inf", -2.),
            ("900", 512.),
            ("-900", -512.),
            ("0", 0.),
            ("3", 3.),
        ] {
            skin.ini(&format!("HitCircleOverlap: {raw}"));
            assert_eq!(skin.hit_circle_overlap, expected);
        }
    }

    #[test]
    fn snapshot_projects_a_historical_dictionary() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("synthetic.json");
        let mut entries = BTreeMap::new();
        for index in 0..560 {
            entries.insert(format!("unused-{index}.png"), String::new());
        }
        entries.insert(
            "skin.ini".into(),
            STANDARD.encode(b"Name: Historical\nCombo1:1,2,3"),
        );
        entries.insert("hitcircle@2x.png".into(), STANDARD.encode(png()));
        entries.insert("cursor@2x.png".into(), "%%%".into());
        entries.insert("cursor.png".into(), STANDARD.encode(png()));
        entries.insert("../sliderb.png".into(), STANDARD.encode(png()));
        let json = serde_json::to_string(&entries)
            .expect("dictionary")
            .replace('/', r"\/");
        fs::write(&path, &json).expect("write synthetic input");
        let skin = snapshot(&path).expect("read snapshot");
        assert_eq!(skin.source, Source::Lazer);
        assert_eq!(skin.name, "Historical");
        assert_eq!(skin.colors, [[1, 2, 3]]);
        assert_eq!(skin.images["hitcircle"].density, 2);
        assert_eq!(skin.images["cursor"].density, 1);
        assert_eq!(skin.rejected["cursor@2x.png"], Fallback::Unreadable);
        assert_eq!(skin.images.len(), 2);
        assert_eq!(fs::read_to_string(&path).expect("unchanged"), json);
    }

    #[test]
    fn snapshot_rejects_conflicts_and_invalid_envelopes() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("synthetic.json");
        for bad in [
            r#"{"skin.ini":"","skin.ini":""}"#,
            r#"{"skin.ini":"","Skin.ini":""}"#,
            r#"{"skin.ini":4}"#,
            r#"{"skin.ini":""}{}"#,
            r#"{"skin.ini":"#,
            "[]",
        ] {
            fs::write(&path, bad).expect("synthetic input");
            assert!(snapshot(&path).is_err());
        }
        let too_many = format!(r#"{{{}"skin.ini":""}}"#, r#""unused":"","#.repeat(ENTRIES));
        fs::write(&path, too_many).expect("entry limit");
        assert!(snapshot(&path).is_err());
        fs::File::create(&path)
            .expect("file")
            .set_len(SNAPSHOT_BYTES as u64 + 1)
            .expect("size");
        assert!(snapshot(&path).is_err());
    }

    #[test]
    fn inline_budget_checks_padding_and_total() {
        let mut remaining = 2;
        let data = File::Inline(Cow::Borrowed("AQID"));
        assert_eq!(data.read(IMAGE, &mut remaining), Err(Fallback::Limit));
        assert_eq!(remaining, 2);
        let exact = File::Inline(Cow::Borrowed("AQI="));
        assert_eq!(exact.read(IMAGE, &mut remaining), Ok(vec![1, 2]));
        assert_eq!(remaining, 0);
        assert_eq!(exact.read(IMAGE, &mut remaining), Err(Fallback::Limit));
    }
}
