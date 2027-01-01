//! Portable mapset diagnostics. No file system, launches, or score imports.
//! Reference behavior and attribution are tracked in docs/mapset-verifier.md.
#![cfg_attr(test, allow(clippy::unwrap_used))]

use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
mod parse;
use parse::{Map, Object, Point, parse};
mod general;
pub use general::{skin_sound_wave, valid_skin_sample, waveform, waveform_peaks};
mod hitsounds;
mod modes;
#[cfg(test)]
mod regression;
mod tiers;
mod timing;

/// A logical filename and optional bounded, read-only content from one set.
#[derive(Clone, Default)]
pub struct Asset {
    /// The logical filename including any relative subfolders.
    pub name: String,
    /// Original byte length, also when only a prefix is available.
    pub size: u64,
    /// Unavailable data must never be treated as a zero-length file.
    pub bytes: Option<Arc<[u8]>>,
    /// Content identity when supplied by the client.
    pub hash: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Eq, PartialEq, Ord, PartialOrd)]
enum Level {
    Error,
    Problem,
    Warning,
    Minor,
    Info,
}

#[derive(Debug, Serialize)]
struct Issue {
    file: Option<String>,
    check: &'static str,
    map: Option<usize>,
    level: Level,
    time: Option<f64>,
    message: String,
    evidence: Vec<[String; 3]>,
}
#[derive(Debug, Default)]
struct Output {
    media: BTreeMap<String, String>,
    references: BTreeMap<String, References>,
    references_complete: bool,
    spectra: BTreeMap<String, general::Spectrum>,
    videos: BTreeMap<String, general::Video>,
    stars: BTreeMap<usize, f64>,
    issues: Vec<Issue>,
    states: BTreeMap<(&'static str, Option<usize>), Option<String>>,
    partial: bool,
    truncated: bool,
}
impl Output {
    fn target(&mut self, index: usize, file: &str) {
        if let Some(issue) = self.issues.get_mut(index) {
            issue.file = Some(file.to_owned())
        }
    }
    fn ran(&mut self, check: &'static str, map: Option<usize>) {
        self.states.entry((check, map)).or_default();
    }
    fn skip(&mut self, check: &'static str, map: Option<usize>, reason: impl Into<String>) {
        self.states.insert((check, map), Some(reason.into()));
    }
    fn issue(
        &mut self,
        check: &'static str,
        map: Option<usize>,
        level: Level,
        time: Option<f64>,
        message: impl Into<String>,
    ) {
        self.ran(check, map);
        if self.issues.len() >= 8_000 {
            self.truncated = true;
            return;
        }
        let mut message = message.into();
        message.truncate(message.floor_char_boundary(640));
        self.issues.push(Issue {
            file: None,
            check,
            map,
            level,
            time: time.filter(|t| t.is_finite()),
            message,
            evidence: vec![],
        });
    }
}

// Start (ms), end (ms), x, y, type flags, hitsound flags, span count, pixel length.
type HitRecord = (f64, f64, f64, f64, u32, u32, u32, f64);
// Offset (ms), beat length, red point flag, meter, sample bank, sample index, volume, effects.
type TimingRecord = (f64, f64, bool, i32, i32, i32, i32, i32);

// Omit an entire difficulty when the set budget is exhausted, so an absent
// tail never looks like removed objects.
#[derive(Serialize)]
struct Records {
    // Aligned with hits. Null means defaults, an absent array means unavailable.
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<Vec<Option<HitDetail>>>,
    hits: Vec<HitRecord>,
    points: Vec<TimingRecord>,
}

// Curve (including segment markers), sample settings, edge sounds and edge banks.
type HitDetail = [String; 4];

fn hit_detail(o: &parse::Object, budget: &mut usize) -> Option<Option<HitDetail>> {
    let columns = match o.kind & 139 {
        2 => 11,
        8 => 7,
        _ => 6,
    };
    if o.raw.len() > 16_384 {
        return None;
    }
    let mut fields = o.raw.splitn(columns, ',').skip(5);
    let mut next = || fields.next().map(str::trim);
    let (mut path, mut sounds, mut banks) = ("", "", "");
    let sample = match o.kind & 139 {
        2 => {
            path = next()?;
            next();
            next();
            sounds = next().unwrap_or(if o.sound == 0 { "" } else { "inherit" });
            banks = next().unwrap_or_default();
            next()
        }
        8 => {
            next();
            next()
        }
        128 => next()?.split_once(':').map(|(_, s)| s),
        _ => next(),
    }
    .unwrap_or_default();
    *budget = budget.checked_sub(path.len() + sample.len() + sounds.len() + banks.len())?;
    if o.kind & 2 != 0 && !matches!(path.split('|').next()?, "L" | "B" | "P" | "C") {
        return None;
    }
    let mut parts = sample.splitn(5, ':');
    let mut settings = [0; 4];
    for value in &mut settings {
        if let Some(field) = parts.next().filter(|v| !v.trim().is_empty()) {
            *value = field.trim().parse::<i32>().ok()?;
        }
    }
    let file = parts
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches('"')
        .replace('\\', "/");
    let file = file.trim_start_matches("./");
    if !file.is_empty() && !general::safe(file) {
        return None;
    }
    let sample = if settings == [0; 4] && file.is_empty() {
        String::new()
    } else {
        let [normal, addition, index, volume] = settings;
        format!("{normal}:{addition}:{index}:{volume}:{file}")
    };
    if path.is_empty() && sample.is_empty() {
        return Some(None);
    }
    if (sounds != "inherit" && !sounds.bytes().all(|b| b.is_ascii_digit() || b == b'|'))
        || !banks
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b':' | b'|'))
    {
        return None;
    }
    let sounds = sounds.trim_end_matches("|0");
    let banks = banks.trim_end_matches("|0:0");
    Some(Some([
        path.to_owned(),
        sample,
        if sounds == "0" { "" } else { sounds }.to_owned(),
        if banks == "0:0" { "" } else { banks }.to_owned(),
    ]))
}

impl Records {
    fn capture(map: &parse::Map, remaining: &mut usize, detail_bytes: &mut usize) -> Option<Self> {
        if map.incomplete {
            return None;
        }
        *remaining = remaining.checked_sub(map.objects.len().checked_add(map.timing.len())?)?;
        let mut budget = *detail_bytes;
        let details = map
            .objects
            .iter()
            .map(|o| hit_detail(o, &mut budget))
            .collect::<Option<Vec<_>>>();
        if details.is_some() {
            *detail_bytes = budget;
        }
        Some(Self {
            details,
            hits: map
                .objects
                .iter()
                .map(|o| {
                    (
                        o.time, o.end, o.x, o.y, o.kind, o.sound, o.repeats, o.length,
                    )
                })
                .collect(),
            points: map
                .timing
                .iter()
                .map(|p| {
                    (
                        p.time, p.beat, p.red, p.meter, p.sample, p.index, p.volume, p.effects,
                    )
                })
                .collect(),
        })
    }
}

#[derive(Serialize)]
struct Difficulty {
    #[serde(skip_serializing_if = "Option::is_none")]
    records: Option<Records>,
    stars: Option<f64>,
    file: String,
    name: String,
    creator: String,
    mode: u8,
    cs: f64,
    ar: f64,
    hp: f64,
    od: f64,
    tier: u8,
    inferred: u8,
    objects: usize,
    timing: usize,
    duration: f64,
    revision: String,
    incomplete: bool,
}
#[derive(Debug, Default, Serialize)]
struct References {
    maps: BTreeSet<usize>,
    shared: bool,
}

#[derive(Serialize)]
struct Resource {
    name: String,
    size: u64,
    available: bool,
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    references: Option<References>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spectrum: Option<general::Spectrum>,
    #[serde(skip_serializing_if = "Option::is_none")]
    video: Option<general::Video>,
}
/// One immutable result for all three views. Each status belongs to one check and scope.
#[derive(Serialize)]
pub struct Report {
    artist: String,
    title: String,
    maps: Vec<Difficulty>,
    files: Vec<Resource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    references_complete: Option<bool>,
    issues: Vec<Issue>,
    states: Vec<(&'static str, Option<usize>, Option<String>)>,
    warnings: Vec<String>,
}
impl Report {
    /// Omit optional inspector evidence on hosts without an inspector or with a full reply.
    pub fn omit_inspection(&mut self) {
        self.references_complete = None;
        for file in &mut self.files {
            file.references = None;
            file.spectrum = None;
            file.video = None;
        }
    }

    /// Drop optional comparison data when the host cannot fit it in the reply.
    pub fn omit_records(&mut self) {
        for map in &mut self.maps {
            map.records = None;
        }
    }

    /// Only allow a launcher to dispatch a time present in this saved report.
    pub fn time(&self, index: usize) -> Option<String> {
        timestamp(self.issues.get(index)?.time?)
    }
}

/// Format an editor time for a timing point without an object selector.
pub fn timestamp(ms: f64) -> Option<String> {
    if !(0.0..36_000_000.0).contains(&ms) {
        return None;
    }
    let t = ms.trunc() as u64;
    Some(format!(
        "{:02}:{:02}:{:03}",
        t / 60000,
        t / 1000 % 60,
        t % 1000
    ))
}

/// Inspect one selected set. An override uses the logical filename, never its display name.
///
/// # Errors
/// Returns a path-free diagnostic if no map can be opened, a resource bound is
/// exceeded, or the caller cancelled. Partial reads remain visible in the report.
pub fn verify(
    files: &[Asset],
    warnings: Vec<String>,
    overrides: &BTreeMap<String, u8>,
    cancelled: impl Fn() -> bool,
) -> Result<Report, &'static str> {
    verify_with_ratings(files, warnings, overrides, cancelled, |_, _, calculate| {
        calculate()
    })
}

/// Run all diagnostics with optional reuse of a map's no-mod lazer difficulty.
///
/// After validating and decoding each map, the resolver receives its exact bytes,
/// native mode and a function to calculate (stars, maximum combo) on a miss.
/// Callers must scope reuse to those inputs and the pinned calculator revision.
///
/// # Errors
/// Returns the same diagnostics as [`verify`] for unreadable, oversized or cancelled sets.
pub fn verify_with_ratings(
    files: &[Asset],
    mut warnings: Vec<String>,
    overrides: &BTreeMap<String, u8>,
    cancelled: impl Fn() -> bool,
    mut resolve: impl FnMut(&[u8], u8, &dyn Fn() -> (f64, u32)) -> (f64, u32),
) -> Result<Report, &'static str> {
    if files.len() > 8192 {
        return Err("Too many files in the selected mapset.");
    }
    let mut input: Vec<_> = files
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().ends_with(".osu"))
        .collect();
    if input.len() > 96 {
        return Err("This set exceeds the 96 difficulty limit.");
    }
    input.sort_by_key(|a| &a.name);
    let mut total = 0usize;
    let mut records = 0usize;
    let mut anchors = 0usize;
    let mut prepared = Vec::with_capacity(input.len());
    let mut diffs = Vec::with_capacity(input.len());
    let mut names = BTreeSet::new();
    for a in input {
        if cancelled() {
            return Err("Check cancelled.");
        }
        if !names.insert(&a.name) {
            return Err("Ambiguous duplicate difficulty filename.");
        }
        let Some(data) = a.bytes.as_deref().filter(|b| b.len() as u64 == a.size) else {
            warnings.push(format!("{} could not be read in full.", a.name));
            continue;
        };
        // An empty difficulty is a known file problem, not a missing manifest entry.
        if data.is_empty() {
            continue;
        }
        total = total.saturating_add(data.len());
        if total > 32 * 1024 * 1024 || data.len() > 8 * 1024 * 1024 {
            return Err("Difficulty data exceeds the verification size limit.");
        }
        let Ok(text) = std::str::from_utf8(data) else {
            warnings.push(format!("{} is not valid UTF-8.", a.name));
            continue;
        };
        // Cap work before either decoder allocates a vector for each record.
        for (i, line) in text.lines().enumerate() {
            if i % 1024 == 0 && cancelled() {
                return Err("Check cancelled.");
            }
            if line.len() > 16_384 {
                return Err("A difficulty contains an oversized line.");
            }
            records += 1;
            anchors += line.bytes().filter(|b| *b == b'|').count();
            if i >= 150_000 || records > 500_000 || anchors > 1_000_000 {
                return Err("Too many records or slider anchors to check safely.");
            }
        }
        let mut m = parse(0, &a.name, text);
        let rating = modes::rating(&m, data, &mut resolve);
        m.tier = tiers::classify(&m, rating.map(|r| r.stars));
        prepared.push((m, data, rating));
    }
    // Include all same-mode siblings when interpreting Oni, then apply manual
    // overrides before choosing the reference difficulty or assessing spread.
    let inferred: Vec<_> = prepared
        .iter()
        .map(|(m, _, rating)| {
            if m.mode == 1
                && tiers::oni_in_spread(
                    m,
                    rating.map(|r| r.stars),
                    prepared.iter().map(|(m, _, r)| (m, r.map(|x| x.stars))),
                )
            {
                4
            } else {
                m.tier
            }
        })
        .collect();
    let mut prepared: Vec<_> = prepared
        .into_iter()
        .zip(inferred)
        .map(|((mut m, data, rating), tier)| {
            m.tier = overrides
                .get(&m.file)
                .copied()
                .filter(|n| (1..=6).contains(n))
                .unwrap_or(tier);
            (m, data, rating, tier)
        })
        .collect();
    prepared.sort_by(|(a, _, ra, _), (b, _, rb, _)| {
        (a.mode, a.tier)
            .cmp(&(b.mode, b.tier))
            .then_with(|| {
                ra.map_or(0., |r| r.stars)
                    .total_cmp(&rb.map_or(0., |r| r.stars))
            })
            .then_with(|| a.get("Version").cmp(b.get("Version")))
    });
    let source_partial = !warnings.is_empty();
    let mut maps = Vec::with_capacity(prepared.len());
    let mut ratings = BTreeMap::new();
    let mut remaining = 20_000;
    let mut detail_bytes = 1024 * 1024;
    for (mut m, data, rating, inferred) in prepared {
        m.index = maps.len();
        if let Some(r) = rating {
            ratings.insert(m.index, r);
        }
        if m.incomplete {
            warnings.push(format!(
                "{} has missing or invalid records. Results are partial.",
                m.file
            ))
        }
        let name = m.get("Version");
        diffs.push(Difficulty {
            records: Records::capture(&m, &mut remaining, &mut detail_bytes),
            stars: None,
            file: m.file.clone(),
            name: if name.is_empty() {
                m.file.clone()
            } else {
                name.to_owned()
            },
            creator: m.get("Creator").to_owned(),
            mode: m.mode,
            tier: m.tier,
            inferred,
            cs: m.cs,
            ar: m.ar,
            hp: m.hp,
            od: m.od,
            duration: m.objects.iter().map(|o| o.end).fold(0., f64::max),
            objects: m.objects.len(),
            timing: m.timing.len(),
            incomplete: m.incomplete,
            revision: format!("{:x}", md5::compute(data)),
        });
        maps.push(m);
    }
    let Some(first) = maps.first() else {
        return Err("No readable .osu difficulties. Choose a saved mapset folder.");
    };
    let mut out = Output {
        partial: source_partial,
        ..Output::default()
    };
    timing::run(&maps, files, &mut out, &cancelled);
    hitsounds::run(&maps, files, &mut out, &cancelled);
    if cancelled() {
        return Err("Check cancelled.");
    }
    general::run(&maps, files, &mut out, &cancelled);
    if cancelled() {
        return Err("Check cancelled.");
    }
    modes::run_with_ratings(&maps, files, &mut out, &cancelled, &ratings);
    for (i, d) in diffs.iter_mut().enumerate() {
        d.stars = out.stars.get(&i).copied()
    }
    if cancelled() {
        return Err("Check cancelled.");
    }
    if out.truncated {
        warnings.push("Stopped listing findings at 8,000. The report is incomplete.".into())
    }
    out.issues.sort_by(|a, b| {
        a.map
            .cmp(&b.map)
            .then(a.level.cmp(&b.level))
            .then(a.check.cmp(b.check))
            .then_with(|| {
                a.time
                    .partial_cmp(&b.time)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then(a.message.cmp(&b.message))
    });
    Ok(Report {
        title: first.get("Title").into(),
        artist: first.get("Artist").into(),
        maps: diffs,
        issues: out.issues,
        states: out
            .states
            .into_iter()
            .map(|((check, map), reason)| (check, map, reason))
            .collect(),
        references_complete: Some(out.references_complete),
        files: files
            .iter()
            .map(|a| Resource {
                name: a.name.clone(),
                size: a.size,
                detail: out.media.remove(&a.name),
                references: out.references.remove(&a.name),
                spectrum: out.spectra.remove(&a.name),
                video: out.videos.remove(&a.name),
                available: a.bytes.is_some(),
            })
            .collect(),
        warnings,
    })
}
