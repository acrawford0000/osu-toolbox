use super::{
    Assets, Level, Map, Origin, Output, base_name, label, path_key, safe, split_extension,
};
use std::collections::{BTreeMap, BTreeSet};

const BG: &str = "CheckBgPresence";
const BACKGROUND: &str = "CheckBgResolution";
const SPRITE: &str = "CheckSpriteResolution";
const FORMAT: &str = "CheckImageFileFormat";
const VIDEO: &str = "CheckVideoResolution";
const SOUND: &str = "CheckAudioInVideo";
const OFFSET: &str = "CheckVideoOffset";
const MULTIPLE: &str = "CheckMultipleVideo";
const OVERLAY: &str = "CheckOverlayLayer";
const EVENT_RULES: [&str; 8] = [
    BG, BACKGROUND, SPRITE, VIDEO, SOUND, OFFSET, MULTIPLE, OVERLAY,
];

#[derive(Default)]
pub(super) struct Events {
    pub(super) visual: BTreeSet<usize>,
    pub(super) shared: bool,
    backgrounds: BTreeSet<String>,
    sprites: BTreeSet<String>,
    shared_sprites: BTreeSet<String>,
    videos: BTreeSet<String>,
    referenced: usize,
    budget: usize,
    unresolved: bool,
}

#[derive(Default)]
struct Local {
    source: Origin,
    background: bool,
    video: Option<(String, i32)>,
    visual: bool,
    used: bool,
}

pub(super) fn check(
    maps: &[Map],
    first: &Map,
    assets: &mut Assets<'_>,
    out: &mut Output,
    cancelled: &dyn Fn() -> bool,
) -> Events {
    let mut events = Events::default();
    for id in EVENT_RULES.into_iter().chain([FORMAT]) {
        out.ran(id, None);
    }
    let osb = path_key(&format!("{}.osb", base_name(first)));
    let mut global = Local::default();
    if let Some(&file) = assets.by_name.get(&osb) {
        if !assets.ambiguous.contains(&osb) {
            global.source = Origin::Shared;
        }
        if let Some(text) = file
            .bytes
            .as_deref()
            .filter(|b| b.len() as u64 == file.size && b.len() <= 20_000_000)
            .and_then(|b| std::str::from_utf8(b).ok())
        {
            let mut in_events = false;
            for (i, line) in text.lines().enumerate() {
                if i % 512 == 0 && cancelled() {
                    return events;
                }
                let line = line.trim_start_matches('\u{feff}').trim();
                if line.starts_with('[') {
                    in_events = line == "[Events]";
                    continue;
                }
                if in_events {
                    events.record(line, &file.name, &mut global, assets, out);
                }
            }
            if global.used {
                assets.mark(&osb, Origin::Unknown);
            }
            events.shared_sprites = std::mem::take(&mut events.sprites);
            events.shared = global.visual;
        } else {
            events.unresolved = true;
        }
    }
    let mut no_background = Vec::new();
    let mut offsets = BTreeMap::<i32, Vec<&str>>::new();
    let mut videos = BTreeMap::<u8, BTreeMap<String, Vec<&str>>>::new();
    for map in maps {
        let mut local = Local {
            source: Origin::Difficulty(map.index),
            ..Local::default()
        };
        for (i, line) in map.events.iter().enumerate() {
            if i % 512 == 0 && cancelled() {
                return events;
            }
            events.record(line, &map.file, &mut local, assets, out);
        }
        if !local.background {
            no_background.push(label(map));
        }
        if local.visual {
            events.visual.insert(map.index);
        }
        if let Some((_, offset)) = &local.video {
            offsets.entry(*offset).or_default().push(label(map));
        }
        let mode = videos.entry(map.mode).or_default();
        if let Some((video, _)) = local.video {
            mode.entry(video).or_default().push(label(map));
        } else if global.video.is_none() {
            mode.entry("No video".to_owned())
                .or_default()
                .push(label(map));
        }
        if let Some((name, _)) = &global.video {
            mode.entry(name.clone())
                .or_default()
                .push("shared storyboard");
        }
    }
    if events.unresolved {
        assets.complete = false;
        for id in EVENT_RULES {
            out.skip(
                id,
                None,
                "Some storyboard references could not be resolved within the event limits.",
            );
        }
    } else if no_background.len() == maps.len() {
        out.issue(
            BG,
            None,
            Level::Problem,
            None,
            "Add a background image to the mapset.",
        );
    } else {
        for name in no_background {
            out.issue(
                BG,
                None,
                Level::Problem,
                None,
                format!("Add a background to {name}."),
            );
        }
    }
    if offsets.len() > 1 {
        for (offset, names) in offsets {
            out.issue(
                OFFSET,
                None,
                Level::Problem,
                None,
                format!(
                    "Video offsets differ. {} starts at {offset} ms.",
                    names.join(", ")
                ),
            );
        }
    }
    for (&mode, groups) in &videos {
        if groups.len() > 1 {
            for (name, members) in groups {
                out.issue(
                    MULTIPLE,
                    None,
                    Level::Warning,
                    None,
                    format!(
                        "Video choices differ. {name} applies to {}.",
                        members.join(", ")
                    ),
                );
            }
        }
        for (&other, others) in videos.range(..mode) {
            if other != 1 && mode != 1 && (groups.len() > 1 || !groups.keys().eq(others.keys())) {
                let names = ["osu!", "taiko", "catch", "mania"];
                if let (Some(a), Some(b)) =
                    (names.get(usize::from(mode)), names.get(usize::from(other)))
                {
                    out.issue(
                        MULTIPLE,
                        None,
                        Level::Warning,
                        None,
                        format!("Check the different video choices in {a} and {b}."),
                    );
                }
            }
        }
    }
    for (key, file) in &assets.by_name {
        if cancelled() {
            return events;
        }
        compare_format(key, file.bytes.as_deref(), out);
    }
    for (id, paths, shared) in [
        (BACKGROUND, &events.backgrounds, false),
        (SPRITE, &events.sprites, false),
        (SPRITE, &events.shared_sprites, true),
        (VIDEO, &events.videos, false),
    ] {
        for path in paths {
            if cancelled() {
                break;
            }
            if !shared || !events.sprites.contains(path) {
                inspect(id, path, assets, shared, out);
            }
        }
    }
    events
}

impl Events {
    // Read only asset declarations. Transform commands and nested loops reuse the
    // parent sprite, so there is no reason to expand them in memory.
    fn record(
        &mut self,
        line: &str,
        source: &str,
        local: &mut Local,
        assets: &mut Assets<'_>,
        out: &mut Output,
    ) {
        let line = line.trim();
        let Some((event, _)) = line.split_once(',') else {
            return;
        };
        let index = match event.trim() {
            "0" | "Background" | "1" | "Video" => 2,
            "4" | "Sprite" | "5" | "Sample" | "6" | "Animation" => 3,
            "2" | "Break" => {
                local.used = true;
                return;
            }
            _ => return,
        };
        if line.len() > 4096 || self.referenced >= 65_536 || self.budget >= 8 * 1024 * 1024 {
            self.unresolved = true;
            return;
        }
        let mut parts = line.splitn(index + 1, ',');
        let _ = parts.next();
        let second = parts.next().unwrap_or_default().trim();
        if index == 3 {
            let _ = parts.next();
        }
        let Some(rest) = parts.next().map(str::trim) else {
            self.unresolved = true;
            return;
        };
        let (name, args) = if let Some(quote) = rest.strip_prefix('"') {
            let Some((name, rest)) = quote.split_once('"') else {
                self.unresolved = true;
                return;
            };
            (name, rest.trim_start().trim_start_matches(','))
        } else {
            rest.split_once(',').unwrap_or((rest, ""))
        };
        if name.is_empty() || name.contains('$') {
            self.unresolved = true;
            return;
        }
        let mut key = path_key(name);
        if split_extension(&key).1.is_empty() && !assets.by_name.contains_key(&key) {
            let prefix = format!("{key}.");
            let mut candidates = assets
                .by_name
                .range(prefix.clone()..)
                .map(|(name, _)| name)
                .take_while(|name| name.starts_with(&prefix));
            if let Some(chosen) = candidates.next() {
                if candidates.next().is_some() {
                    self.unresolved = true;
                    return;
                }
                key.clone_from(chosen);
            }
        }
        self.budget += key.len();
        self.referenced += 1;
        local.used = true;
        // Animation base names expand to numbered frames. The base itself is not displayed.
        let origin = if matches!(event.trim(), "Animation" | "6") {
            Origin::Unknown
        } else {
            local.source
        };
        let is_present = assets.mark(&key, origin);
        match event.trim() {
            "0" | "Background" => {
                local.background = true;
                if !is_present && assets.complete {
                    out.issue(
                        BG,
                        None,
                        Level::Problem,
                        None,
                        format!("{source} refers to a missing background ({name})."),
                    );
                }
                self.backgrounds.insert(key);
            }
            "1" | "Video" => {
                local.visual = true;
                if let Ok(offset) = second.parse() {
                    local.video.get_or_insert_with(|| (key.clone(), offset));
                } else {
                    self.unresolved = true;
                }
                self.videos.insert(key);
            }
            "5" | "Sample" => local.visual = true,
            _ => {
                local.visual = true;
                if second == "Overlay" || second == "4" {
                    let index = out.issues.len();
                    out.issue(
                        OVERLAY,
                        None,
                        Level::Warning,
                        None,
                        format!(
                            "{name} in {source} uses the overlay layer. Check playfield visibility."
                        ),
                    );
                    if split_extension(source).1.eq_ignore_ascii_case("osu") {
                        out.target(index, source);
                    }
                }
                if matches!(event.trim(), "Animation" | "6") {
                    let Some(count) = args
                        .split(',')
                        .nth(2)
                        .and_then(|s| s.trim().parse::<usize>().ok())
                    else {
                        self.unresolved = true;
                        return;
                    };
                    let (stem, ext) = split_extension(&key);
                    let bytes = count.saturating_mul(key.len() + 8);
                    if count == 0
                        || count > 4096
                        || ext.is_empty()
                        || bytes > (8 * 1024 * 1024_usize).saturating_sub(self.budget)
                        || self.referenced + count > 65_536
                    {
                        self.unresolved = true;
                        return;
                    }
                    self.budget += bytes;
                    self.referenced += count;
                    for index in 0..count {
                        let frame = format!("{stem}{index}.{ext}");
                        assets.mark(&frame, local.source);
                        self.sprites.insert(frame);
                    }
                } else {
                    self.sprites.insert(key);
                }
            }
        }
    }
}

fn compare_format(name: &str, data: Option<&[u8]>, out: &mut Output) {
    let expected = match split_extension(name).1 {
        "jpg" | "jpeg" => "JPEG",
        "png" => "PNG",
        "gif" => "GIF",
        "bmp" => "BMP",
        _ => return,
    };
    let Some(bytes) = data else {
        out.skip(FORMAT, None, "An image header was unavailable.");
        return;
    };
    let actual = match bytes.get(..4) {
        Some([0xff, 0xd8, 0xff, _]) => "JPEG",
        Some(b"\x89PNG") => "PNG",
        Some(b"GIF8") => "GIF",
        Some([b'B', b'M', _, _]) => "BMP",
        _ => return,
    };
    if actual != expected {
        out.issue(
            FORMAT,
            None,
            Level::Warning,
            None,
            format!("{name} contains {actual} data but has a {expected} extension."),
        );
    }
}

fn inspect(id: &'static str, path: &str, assets: &Assets<'_>, shared: bool, out: &mut Output) {
    let ids = std::iter::once(id).chain((id == VIDEO).then_some(SOUND));
    if !safe(path) {
        for rule in ids {
            out.issue(
                rule,
                None,
                Level::Problem,
                None,
                "A resource reference points outside this mapset.",
            );
        }
        return;
    }
    let Some(file) = assets.by_name.get(path) else {
        for rule in ids {
            if assets.complete {
                // v2.2 reports missing embedded assets as inspection errors,
                // while the shared storyboard has its own missing-file warning.
                let level = if shared { Level::Warning } else { Level::Error };
                out.issue(
                    rule,
                    None,
                    level,
                    None,
                    format!("The referenced file {path} is missing."),
                );
            } else {
                out.skip(
                    rule,
                    None,
                    "Cannot confirm a missing reference in a partial manifest.",
                );
            }
        }
        return;
    };
    let name = &file.name;
    if id == BACKGROUND && file.size > 2_621_440 {
        out.issue(
            id,
            None,
            Level::Problem,
            None,
            format!(
                "Reduce {name} to at most 2.5 MiB. It currently uses {} bytes.",
                file.size
            ),
        );
    }
    let Some(bytes) = file.bytes.as_deref() else {
        for rule in ids {
            out.skip(rule, None, format!("Could not read {name}."));
        }
        return;
    };
    if id == VIDEO {
        if bytes.len() as u64 != file.size
            || bytes.len() > 16 * 1024 * 1024
            || bytes.get(4..8) != Some(b"ftyp")
        {
            for rule in ids {
                out.skip(
                    rule,
                    None,
                    format!("A complete MP4 file is required to inspect {name}."),
                );
            }
            return;
        }
        let inspect_tracks = out.videos.len() < 64 && !assets.ambiguous.contains(path);
        if let Some(((width, height), video)) = mp4_tracks(bytes, inspect_tracks) {
            let audio = video.audio_tracks > 0;
            if inspect_tracks {
                out.videos.insert(name.clone(), video);
            }
            let sound = if audio {
                "audio track"
            } else {
                "no audio track"
            };
            out.media
                .insert(name.clone(), format!("MP4 · {width} × {height} · {sound}"));
            if width > 1280 || height > 720 {
                out.issue(
                    id,
                    None,
                    Level::Problem,
                    None,
                    format!("Reduce {name} from {width} × {height} to at most 1280 × 720."),
                );
            }
            if audio {
                out.issue(
                    SOUND,
                    None,
                    Level::Problem,
                    None,
                    format!("Remove the audio track from {name}, even if it is silent."),
                );
            }
        } else {
            for rule in ids {
                out.issue(
                    rule,
                    None,
                    Level::Error,
                    None,
                    format!("Could not read the video tracks in {name}."),
                );
            }
        }
        return;
    }
    let Ok(size) = imagesize::blob_size(bytes) else {
        if bytes.len() as u64 == file.size {
            out.issue(
                id,
                None,
                Level::Error,
                None,
                format!("Could not read image dimensions for {name}."),
            );
        } else {
            out.skip(
                id,
                None,
                format!("The available header for {name} does not contain image dimensions."),
            );
        }
        return;
    };
    let (w, h) = (size.width, size.height);
    if w != 0 && h != 0 {
        let role = if id == BACKGROUND {
            "Background"
        } else {
            "Sprite"
        };
        out.media
            .entry(name.clone())
            .or_insert_with(|| format!("{role} · {w} × {h}"));
    }
    let advice = if w == 0 || h == 0 {
        Some((Level::Error, "Image dimensions must be positive."))
    } else if id == SPRITE {
        (w.saturating_mul(h) > 17_000_000).then_some((
            Level::Problem,
            "Reduce the sprite to at most 17 million pixels.",
        ))
    } else if w > 2560 || h > 1440 {
        Some((
            Level::Problem,
            "Reduce the background to at most 2560 × 1440.",
        ))
    } else if w < 1024 || h < 640 {
        Some((
            Level::Warning,
            "Consider a background of at least 1024 × 640.",
        ))
    } else {
        None
    };
    if let Some((level, text)) = advice {
        out.issue(
            id,
            None,
            level,
            None,
            format!("{name} measures {w} × {h}. {text}"),
        );
    }
}

#[derive(Debug, Default, serde::Serialize)]
pub(crate) struct Video {
    video_tracks: usize,
    audio_tracks: usize,
    tracks: Vec<Track>,
}

#[derive(Debug, serde::Serialize)]
struct Track {
    // Audio tracks have no display dimensions.
    dimensions: Option<(u32, u32)>,
    duration_ms: Option<u32>,
    sample_entry: Option<String>,
}

// Read mdhd media ticks, independent of movie edits and presentation time.
fn duration_ms(data: &[u8]) -> Option<u32> {
    let (position, duration) = match data.first()? {
        0 if data.len() >= 24 => {
            let ticks = u32::from_be_bytes(data[16..20].try_into().ok()?);
            (12, u64::from((ticks != u32::MAX).then_some(ticks)?))
        }
        1 if data.len() >= 36 => {
            let ticks = u64::from_be_bytes(data[24..32].try_into().ok()?);
            (20, (ticks != u64::MAX).then_some(ticks)?)
        }
        _ => return None,
    };
    let scale = u32::from_be_bytes(data[position..position + 4].try_into().ok()?);
    let ms = (u128::from(duration) * 1000).checked_div(u128::from(scale))?;
    u32::try_from(ms).ok()
}

// Optional boxes share a separate, small budget. An unreadable description
// must never suppress a resolution or audio-track finding.
fn child<'a>(mut data: &'a [u8], name: &[u8; 4], budget: &mut u32) -> Option<&'a [u8]> {
    let mut found = None;
    while !data.is_empty() {
        let (kind, body) = next_box(&mut data, budget)?;
        if kind == name && found.replace(body).is_some() {
            return None;
        }
    }
    found
}

fn sample_entry(minf: &[u8], budget: &mut u32) -> Option<String> {
    let table = child(minf, b"stbl", budget)?;
    let description = child(table, b"stsd", budget)?;
    if description.get(..4)? != [0; 4] {
        return None;
    }
    let count = u32::from_be_bytes(description.get(4..8)?.try_into().ok()?);
    if !(1..=32).contains(&count) {
        return None;
    }
    let mut entries = &description[8..];
    let mut first = None;
    for _ in 0..count {
        let (kind, entry) = next_box(&mut entries, budget)?;
        if entry.len() < 8 || !kind.iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
            return None;
        }
        first.get_or_insert(kind);
    }
    if !entries.is_empty() {
        return None;
    }
    let name = std::str::from_utf8(first?).ok()?;
    (!name.trim().is_empty()).then(|| name.to_owned())
}

// The Symphonia demuxers do not expose video dimensions. Reading only the
// movie/track/media headers avoids allocating any sample tables or frame data.
fn mp4_tracks(bytes: &[u8], inspect: bool) -> Option<((u32, u32), Video)> {
    let mut top = bytes;
    let mut budget = 16_384_u32;
    let mut optional = 512_u32;
    let mut summary = None;
    let mut video = Video::default();
    while !top.is_empty() {
        let (kind, mut movie) = next_box(&mut top, &mut budget)?;
        if kind != b"moov" {
            continue;
        }
        while !movie.is_empty() {
            let (kind, mut track) = next_box(&mut movie, &mut budget)?;
            if kind != b"trak" {
                continue;
            }
            let mut dimensions = None;
            let mut handler = None;
            let mut media_header = None;
            let mut media_info = None;
            let mut saw_media = false;
            let mut ambiguous_header = false;
            let mut ambiguous_info = false;
            while !track.is_empty() {
                let (kind, mut data) = next_box(&mut track, &mut budget)?;
                match kind {
                    b"tkhd" => {
                        let pos = match data.first()? {
                            0 => 76,
                            1 => 88,
                            _ => return None,
                        };
                        let w = u32::from_be_bytes(data.get(pos..pos + 4)?.try_into().ok()?) >> 16;
                        let h =
                            u32::from_be_bytes(data.get(pos + 4..pos + 8)?.try_into().ok()?) >> 16;
                        dimensions = Some((w, h));
                    }
                    b"mdia" => {
                        // Do not join a handler from one media box to another's metadata.
                        ambiguous_header |= saw_media;
                        ambiguous_info |= saw_media;
                        saw_media = true;
                        while !data.is_empty() {
                            let (kind, body) = next_box(&mut data, &mut budget)?;
                            match kind {
                                b"hdlr" => {
                                    let duplicate = handler.replace(body.get(8..12)?).is_some();
                                    ambiguous_header |= duplicate;
                                    ambiguous_info |= duplicate;
                                }
                                b"mdhd" => ambiguous_header |= media_header.replace(body).is_some(),
                                b"minf" => ambiguous_info |= media_info.replace(body).is_some(),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            let dimensions = match handler? {
                b"soun" => {
                    video.audio_tracks += 1;
                    None
                }
                b"vide" => {
                    let (w, h) = dimensions?;
                    if w == 0 || h == 0 {
                        return None;
                    }
                    video.video_tracks += 1;
                    // Use a real track, prioritizing any rule violation. Independent
                    // width and height maxima could invent a nonexistent resolution.
                    if summary.is_none() || w > 1280 || h > 720 {
                        summary = Some((w, h));
                    }
                    Some((w, h))
                }
                _ => continue,
            };
            if inspect && video.tracks.len() < 8 {
                video.tracks.push(Track {
                    dimensions,
                    duration_ms: media_header
                        .filter(|_| !ambiguous_header)
                        .and_then(duration_ms),
                    sample_entry: media_info
                        .filter(|_| !ambiguous_info)
                        .and_then(|body| sample_entry(body, &mut optional)),
                });
            }
        }
    }
    Some((summary?, video))
}

fn next_box<'a>(input: &mut &'a [u8], budget: &mut u32) -> Option<(&'a [u8], &'a [u8])> {
    *budget = budget.checked_sub(1)?;
    let (size, header) = match u32::from_be_bytes(input.get(..4)?.try_into().ok()?) {
        0 => (input.len(), 8),
        1 => (
            usize::try_from(u64::from_be_bytes(input.get(8..16)?.try_into().ok()?)).ok()?,
            16,
        ),
        n => (usize::try_from(n).ok()?, 8),
    };
    let kind = input.get(4..8)?;
    let body = input.get(header..size)?;
    *input = input.get(size..)?;
    Some((kind, body))
}
