//! Bounded native beatmap decoding using rosu-map's section and curve APIs.

mod convert;
use crate::Error;
use rosu_map::{
    DecodeBeatmap, DecodeState,
    section::{
        Section,
        difficulty::{Difficulty, DifficultyState},
        general::GameMode,
        hit_objects::{
            BorrowedCurve, CurveBuffers, HitObjectKind, HitObjectSlider, HitObjects,
            HitObjectsState, SliderEvent, SliderEventType, SliderEventsIter,
            hit_samples::{HitSampleDefaultName, HitSampleInfo, HitSampleInfoName},
        },
        timing_points::{ControlPoints, TimingPoints, TimingPointsState},
    },
    util::{Pos, StrExt},
};
use serde::Serialize;
use std::num::NonZeroU32;

const MAX_TIME: f64 = 21_600_000.0;

/// One native difficulty without media paths or embedded storyboard data.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize))]
#[non_exhaustive]
pub struct Beatmap {
    /// Song title.
    pub title: String,
    /// Artist name.
    pub artist: String,
    /// Difficulty label.
    pub version: String,
    /// Mapper name.
    pub creator: String,
    /// Source title supplied by the mapper.
    #[serde(skip_serializing_if = "str::is_empty")]
    #[cfg_attr(target_arch = "wasm32", serde(default))]
    pub source: String,
    /// Published beatmap set identifier from the difficulty metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beatmap_set_id: Option<NonZeroU32>,
    /// Native ruleset ID.
    pub mode: u8,
    /// Base circle size or mania column count.
    pub cs: f64,
    /// Base approach rate.
    pub ar: f64,
    /// Base overall difficulty.
    pub od: f64,
    /// Original difficulty HP drain value when the field is present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp: Option<f64>,
    /// Break intervals in chart milliseconds, before expansion to object boundaries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(target_arch = "wasm32", serde(default))]
    pub breaks: Vec<(f64, f64)>,
    /// ScoreV1 stars calculated before applying mods or map conversion.
    pub legacy_stars: u8,
    /// Drum roll subdivisions use the original chart tick rate.
    pub slider_tick_rate: f64,
    /// Source format version for legacy tick spacing.
    pub format: i32,
    /// Base slider multiplier, also used by the taiko scroll range.
    pub slider_multiplier: f64,
    /// Milliseconds to add to chart time when seeking audio on pre-v5 maps.
    pub offset: f64,
    /// Time window factor for stacks.
    pub stack_leniency: f64,
    /// Tempo and speed changes on the chart clock.
    pub timing: Vec<TimingPoint>,
    /// Objects in chronological order, retaining source order for ties.
    pub objects: Vec<HitObject>,
}

/// Effective tempo and inherited speed at a change boundary.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize))]
#[non_exhaustive]
pub struct TimingPoint {
    /// Start in milliseconds.
    pub time: f64,
    /// Milliseconds per beat.
    pub beat_length: f64,
    /// Scroll multiplier for taiko and mania or slider multiplier otherwise.
    pub velocity: f64,
    /// Start of the current uninherited tempo section in milliseconds.
    pub tempo_start: f64,
    /// Beats per measure.
    pub meter: u32,
    /// Suppress the bar line at the start of the section.
    pub omit_first_bar_line: bool,
    /// Whether kiai effects are enabled.
    pub kiai: bool,
    /// Effective legacy sample bank (1 normal, 2 soft, 3 drum).
    pub bank: u8,
    /// Effective sample volume as a percentage.
    pub volume: u8,
}

/// Renderable object with coordinates in the unmodified 512 by 384 playfield.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize))]
#[non_exhaustive]
pub struct HitObject {
    /// Horizontal coordinate of the head.
    pub x: f64,
    /// Vertical coordinate of the head.
    pub y: f64,
    /// Start in chart milliseconds.
    pub time: f64,
    /// End in chart milliseconds, including all spans.
    pub end: f64,
    /// One of circle, slider, spinner or hold.
    pub kind: String,
    /// Absolute polyline for one span, including head and tail.
    pub path: Vec<(f64, f64)>,
    /// Fractions of the path length for one span's ticks.
    pub ticks: Vec<f64>,
    /// Number of traversals, one for non-sliders.
    pub spans: u32,
    /// Original hitsound flags.
    pub sound: u8,
    /// Whether this starts a new combo.
    pub combo: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(target_arch = "wasm32", serde(skip_deserializing))]
    samples: Option<Box<ObjectSamples>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct SampleSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    bank: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    addition_bank: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ObjectSamples {
    #[serde(flatten)]
    settings: SampleSettings,
    /// Sparse edge overrides. Node zero is the head and the last node is the tail.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    edges: Box<[EdgeSample]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
struct EdgeSample {
    node: u16,
    sound: u8,
    // The edge's unset fields inherit timing, even if the object specifies a bank.
    #[serde(flatten)]
    settings: SampleSettings,
}

fn sample_settings(samples: &[HitSampleInfo]) -> (u8, SampleSettings) {
    let mut sound = 0;
    let mut settings = SampleSettings {
        // rosu-map applies the same volume to every layer. Zero means inherit.
        volume: samples
            .first()
            .filter(|sample| sample.volume > 0)
            .and_then(|sample| u8::try_from(sample.volume.min(100)).ok()),
        ..SampleSettings::default()
    };
    for sample in samples {
        let bank = sample.bank_specified.then_some(sample.bank as u8);
        match sample.name {
            HitSampleInfoName::Default(HitSampleDefaultName::Normal) => {
                settings.bank = bank;
                if !sample.is_layered {
                    sound |= 1;
                }
            }
            HitSampleInfoName::Default(name) => {
                settings.addition_bank = bank;
                sound |= match name {
                    HitSampleDefaultName::Whistle => 2,
                    HitSampleDefaultName::Finish => 4,
                    HitSampleDefaultName::Clap => 8,
                    HitSampleDefaultName::Normal => 0,
                };
            }
            HitSampleInfoName::File(_) => sound |= 1,
        }
    }
    if settings.addition_bank == settings.bank {
        settings.addition_bank = None;
    }
    (normalise_sound(sound), settings)
}

fn normalise_sound(sound: u8) -> u8 {
    // Zero and explicit Normal are equivalent when there are no additions.
    if sound & 0x0e == 0 { 0 } else { sound & 0x0f }
}

fn object_samples(
    raw: &rosu_map::section::hit_objects::HitObject,
    sound: u8,
) -> Result<Option<Box<ObjectSamples>>, Error> {
    let (_, settings) = sample_settings(&raw.samples);
    let mut edges = Vec::new();
    if let HitObjectKind::Slider(slider) = &raw.kind {
        let default_sound = normalise_sound(sound);
        for (node, samples) in slider.node_samples.iter().enumerate() {
            let (sound, edge) = sample_settings(samples);
            if sound != default_sound || edge != settings {
                let node = u16::try_from(node).map_err(|_| Error::Limit)?;
                edges.push(EdgeSample {
                    node,
                    sound,
                    settings: edge,
                });
            }
        }
    }
    Ok(
        (settings != SampleSettings::default() || !edges.is_empty()).then(|| {
            Box::new(ObjectSamples {
                settings,
                edges: edges.into_boxed_slice(),
            })
        }),
    )
}

/// Decode native hit objects and slider geometry from an in-memory .osu file.
///
/// # Examples
/// ```
/// let data = b"osu file format v14\n[HitObjects]\n123,45,1000,1,0";
/// let map = osu_replay::beatmap(data)?;
/// assert_eq!(map.objects[0].time, 1000.0);
/// # Ok::<(), osu_replay::Error>(())
/// ```
///
/// # Errors
/// Returns [`Error::Beatmap`] for missing or invalid gameplay data and
/// [`Error::Limit`] for oversized files or excessive nested work.
pub fn beatmap(bytes: &[u8]) -> Result<Beatmap, Error> {
    beatmap_with_cancel(bytes, || false)
}

/// Decode with cancellation checks during parsing and curve generation.
///
/// # Errors
/// Fails like [`beatmap`] and returns [`Error::Cancelled`] for superseded work.
pub fn beatmap_with_cancel(bytes: &[u8], cancelled: impl Fn() -> bool) -> Result<Beatmap, Error> {
    if bytes.len() > 8 << 20 {
        return Err(Error::Limit);
    }
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| Error::Beatmap)?;
    if text.contains('\0') {
        return Err(Error::Beatmap);
    }
    // Charge every raw line, including comments before the format header.
    let mut lines = text.lines().enumerate().filter_map(|(index, raw)| {
        if index % 256 == 0 && cancelled() {
            return Some(Err(Error::Cancelled));
        }
        if index >= 160_000 || raw.len() > 64 << 10 {
            return Some(Err(Error::Limit));
        }
        let line = raw.trim();
        (!line.is_empty() && !line.starts_with("//")).then_some(Ok(line))
    });
    let format = lines
        .next()
        .transpose()?
        .and_then(|line| line.strip_prefix("osu file format v"))
        .and_then(|v| v.split("//").next()?.trim().parse::<i32>().ok())
        .filter(|v| matches!(v, 1..=14 | 128))
        .ok_or(Error::Beatmap)?;
    let mut points = TimingPointsState::create(format);
    let mut difficulty = DifficultyState::create(format);
    let mut section = None;
    let mut labels = [""; 7];
    let mut beatmap_set_id = None;
    let mut break_ms = 0.;
    let mut breaks = Vec::new();
    let mut has_hp = false;
    let mut changes = Vec::new();
    let mut objects = Vec::new();
    let mut mode = None;
    for line in lines {
        let line = line?;
        if line.starts_with('[') && line.ends_with(']') {
            section = Section::try_from_line(line);
            continue;
        }
        match section {
            Some(Section::Events) => {
                let mut fields = line.split(',').map(str::trim);
                if matches!(fields.next(), Some("2" | "Break"))
                    && let (Some(start), Some(end)) = (fields.next(), fields.next())
                    && let (Ok(start), Ok(end)) = (start.parse::<f64>(), end.parse::<f64>())
                    && (0.0..=MAX_TIME).contains(&start)
                    && (start..=MAX_TIME).contains(&end)
                {
                    if end > start {
                        if breaks.len() >= 20_000 {
                            return Err(Error::Limit);
                        }
                        breaks.push((start, end));
                    }
                    break_ms += end.round_ties_even() - start.round_ties_even();
                }
            }
            Some(Section::Metadata) => {
                // Keep colons in song titles. Generic key/value parsing can truncate them.
                if let Some((key, value)) = line.split_once(':') {
                    let index = match key.trim() {
                        "Title" => 0,
                        "Artist" => 1,
                        "Version" => 2,
                        "Creator" => 3,
                        "TitleUnicode" => 4,
                        "ArtistUnicode" => 5,
                        "Source" => 6,
                        "BeatmapSetID" => {
                            beatmap_set_id = value.trim_comment().trim().parse::<NonZeroU32>().ok();
                            continue;
                        }
                        _ => continue,
                    };
                    if value.len() > 4096 {
                        return Err(Error::Limit);
                    }
                    labels[index] = value.trim();
                }
            }
            Some(Section::General) => {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                match key.trim() {
                    "Mode" => {
                        let value = value
                            .split("//")
                            .next()
                            .ok_or(Error::Beatmap)?
                            .trim()
                            .parse::<u8>()
                            .map_err(|_| Error::Beatmap)?;
                        if value > 3 || mode.replace(value).is_some_and(|m| m != value) {
                            return Err(Error::Beatmap);
                        }
                    }
                    "StackLeniency" | "SampleSet" | "SampleVolume" => (),
                    _ => continue,
                }
                TimingPoints::parse_general(&mut points, line).map_err(|_| Error::Beatmap)?;
            }
            Some(Section::Difficulty) => {
                Difficulty::parse_difficulty(&mut difficulty, line).map_err(|_| Error::Beatmap)?;
                has_hp |= line
                    .split_once(':')
                    .is_some_and(|(key, _)| key.trim() == "HPDrainRate");
            }
            Some(Section::TimingPoints) => {
                if changes.len() >= 40_000 {
                    return Err(Error::Limit);
                }
                let time = line
                    .split_once(',')
                    .ok_or(Error::Beatmap)?
                    .0
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| Error::Beatmap)?;
                if !(-MAX_TIME..=MAX_TIME).contains(&time)
                    || changes.last().is_some_and(|t| *t > time)
                {
                    return Err(Error::Beatmap);
                }
                changes.push(time);
                TimingPoints::parse_timing_points(&mut points, line).map_err(|_| Error::Beatmap)?;
            }
            Some(Section::HitObjects) => {
                if objects.len() >= 40_000 {
                    return Err(Error::Limit);
                }
                objects.push(line);
            }
            _ => (),
        }
    }
    let points = TimingPoints::from(points);
    let difficulty = Difficulty::from(difficulty);
    if objects.is_empty()
        || points.mode as u8 != mode.unwrap_or(0)
        || !(-10.0..=20.0).contains(&difficulty.circle_size)
        || !(-10.0..=20.0).contains(&difficulty.approach_rate)
        || !(-10.0..=20.0).contains(&difficulty.overall_difficulty)
        || !(0.0..=10.0).contains(&points.stack_leniency)
    {
        return Err(Error::Beatmap);
    }
    let mut geometry = Geometry::new(&points, &difficulty, format);
    let mut rendered = Vec::with_capacity(objects.len());
    let mut state = HitObjectsState::create(format);
    for line in objects {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        rendered.push(geometry.object(&mut state, line)?);
    }
    rendered.sort_by(|a, b| a.time.total_cmp(&b.time));
    changes.dedup();
    let timing = changes
        .into_iter()
        .map(|time| tempo(&points, time))
        .collect();
    let [
        title,
        artist,
        version,
        creator,
        unicode_title,
        unicode_artist,
        source,
    ] = labels;
    let display = |plain: &str, unicode: &str| {
        if unicode.is_empty() {
            plain.to_owned()
        } else {
            unicode.to_owned()
        }
    };
    // LegacyRulesetExtensions.CalculateDifficultyPeppyStars uses whole drain
    // seconds and a single-precision density term even on double-precision clocks.
    let first = rendered
        .first()
        .ok_or(Error::Beatmap)?
        .time
        .round_ties_even();
    let last = rendered
        .last()
        .ok_or(Error::Beatmap)?
        .time
        .round_ties_even();
    let seconds = ((last - first - break_ms) / 1000.).trunc();
    let density = if seconds > 0. {
        (rendered.len() as f64 / seconds * 8.) as f32
    } else {
        16.
    };
    let cs = if points.mode as u8 == 1 {
        2.
    } else {
        difficulty.circle_size
    };
    let sum = f64::from(difficulty.hp_drain_rate)
        + f64::from(difficulty.overall_difficulty)
        + f64::from(cs)
        + f64::from(density.min(16.));
    breaks.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Beatmap {
        breaks,
        legacy_stars: (sum / 38. * 5.).round_ties_even().clamp(0., 10.) as u8,
        slider_tick_rate: difficulty.slider_tick_rate,
        format,
        title: display(title, unicode_title),
        artist: display(artist, unicode_artist),
        version: version.to_owned(),
        creator: creator.to_owned(),
        source: source.to_owned(),
        beatmap_set_id,
        mode: points.mode as u8,
        cs: difficulty.circle_size.into(),
        ar: difficulty.approach_rate.into(),
        od: difficulty.overall_difficulty.into(),
        hp: (has_hp && difficulty.hp_drain_rate.is_finite())
            .then(|| f64::from(difficulty.hp_drain_rate)),
        slider_multiplier: difficulty.slider_multiplier,
        offset: if format < 5 { 24.0 } else { 0.0 },
        stack_leniency: points.stack_leniency.into(),
        timing,
        objects: rendered,
    })
}

fn beat_length(points: &ControlPoints, time: f64) -> f64 {
    points.timing_point_at(time).map_or(1000.0, |p| p.beat_len)
}

fn tempo(map: &TimingPoints, time: f64) -> TimingPoint {
    let points = &map.control_points;
    let timing = points.timing_point_at(time);
    let effect = points.effect_point_at(time);
    let sample = points.sample_point_at(time);
    let velocity = if matches!(map.mode, GameMode::Taiko | GameMode::Mania) {
        effect.map_or(1.0, |p| p.scroll_speed)
    } else {
        points
            .difficulty_point_at(time)
            .map_or(1.0, |p| p.slider_velocity)
    };
    TimingPoint {
        time,
        beat_length: beat_length(points, time),
        velocity,
        tempo_start: timing.map_or(0.0, |point| point.time),
        meter: timing.map_or(4, |point| point.time_signature.numerator.get()),
        omit_first_bar_line: timing.is_some_and(|point| point.omit_first_bar_line),
        kiai: effect.is_some_and(|point| point.kiai),
        bank: sample.map_or(map.default_sample_bank, |point| point.sample_bank) as u8,
        volume: u8::try_from(
            sample
                .map_or(map.default_sample_volume, |point| point.sample_volume)
                .clamp(0, 100),
        )
        .unwrap_or(100),
    }
}

fn position(x: &str, y: &str) -> Result<Pos, Error> {
    let coord = |s: &str| {
        s.trim()
            .parse::<f32>()
            .ok()
            .filter(|n| (-131_072.0..=131_072.0).contains(n))
            .ok_or(Error::Beatmap)
    };
    Ok(Pos::new(coord(x)?, coord(y)?))
}

// rosu-map 0.2.1 truncates anchors before constructing path segments.
// Restore v128 positions on the retained anchors, skipping the duplicate
// points consumed as segment boundaries by the decoder.
fn restore_positions(slider: &mut HitObjectSlider, start: Pos, path: &str) -> Result<(), Error> {
    let mut raw = path.split('|').filter_map(|s| s.split_once(':'));
    for point in slider.path.control_points_mut().iter_mut().skip(1) {
        let expected = point.pos + slider.pos;
        loop {
            let (x, y) = raw.next().ok_or(Error::Beatmap)?;
            let pos = position(x, y)?;
            if (pos.x.trunc(), pos.y.trunc()) == (expected.x, expected.y) {
                point.pos = pos - start;
                break;
            }
        }
    }
    slider.pos = start;
    Ok(())
}

struct Geometry<'a> {
    points: &'a TimingPoints,
    difficulty: &'a Difficulty,
    format: i32,
    curves: CurveBuffers,
    events: Vec<SliderEvent>,
    nodes_left: usize,
    vertices_left: usize,
    work_left: usize,
}

impl<'a> Geometry<'a> {
    fn new(points: &'a TimingPoints, difficulty: &'a Difficulty, format: i32) -> Self {
        Self {
            points,
            difficulty,
            format,
            curves: CurveBuffers::default(),
            events: Vec::new(),
            nodes_left: 200_000,
            vertices_left: 400_000,
            work_left: 4_000_000,
        }
    }
    fn object(&mut self, state: &mut HitObjectsState, line: &str) -> Result<HitObject, Error> {
        let line = line.split_once("//").map_or(line, |(s, _)| s.trim_end());
        let mut fields = line.split(',');
        let mut field = || fields.next().ok_or(Error::Beatmap);
        let head = position(field()?, field()?)?;
        field()?; // start time is parsed by rosu-map
        let kind = field()?.parse::<u8>().map_err(|_| Error::Beatmap)? & (1 | 2 | 8 | 128);
        let sound = field()?.parse::<u8>().map_err(|_| Error::Beatmap)?;
        if kind.count_ones() != 1 {
            return Err(Error::Beatmap);
        }
        // rosu-map allocates per-node sample vectors before returning the slider.
        // Charge spans and control-point work before it sees those counts.
        let mut path = "";
        if kind == 2 {
            path = field()?;
            let points = path.split('|').count();
            let spans = field()?.parse::<usize>().map_err(|_| Error::Beatmap)?;
            if !(2..=256).contains(&points) || !(1..=512).contains(&spans) {
                return Err(Error::Limit);
            }
            self.nodes_left = self.nodes_left.checked_sub(spans + 1).ok_or(Error::Limit)?;
            self.work_left = self
                .work_left
                .checked_sub(points * points)
                .ok_or(Error::Limit)?;
        }
        HitObjects::parse_hit_objects(state, line).map_err(|_| Error::Beatmap)?;
        // Keep only projected samples and control points for this object. Converting
        // the entire HitObjectsState in one go would cache every expanded curve.
        let raw = state.hit_objects.pop().ok_or(Error::Beatmap)?;
        let time = raw.start_time;
        if !(-MAX_TIME..=MAX_TIME).contains(&time) {
            return Err(Error::Limit);
        }
        let mut object = HitObject {
            time,
            end: time,
            x: 0.0,
            y: 0.0,
            combo: raw.new_combo(),
            sound,
            samples: object_samples(&raw, sound)?,
            path: Vec::new(),
            ticks: Vec::new(),
            spans: 1,
            kind: String::new(),
        };
        let (label, pos) = match raw.kind {
            HitObjectKind::Circle(h) => ("circle", if self.format == 128 { head } else { h.pos }),
            HitObjectKind::Hold(h) => {
                object.end += h.duration;
                (
                    "hold",
                    if self.format == 128 {
                        head
                    } else {
                        Pos::new(h.pos_x, head.y.trunc())
                    },
                )
            }
            HitObjectKind::Spinner(h) => {
                object.end += h.duration;
                ("spinner", h.pos)
            }
            HitObjectKind::Slider(mut h) => {
                if self.format == 128 {
                    restore_positions(&mut h, head, path)?;
                }
                self.slider(&mut object, &h)?;
                ("slider", h.pos)
            }
        };
        if !(time..=MAX_TIME).contains(&object.end)
            || !(-4096.0..=4096.0).contains(&pos.x)
            || !(-4096.0..=4096.0).contains(&pos.y)
        {
            return Err(Error::Limit);
        }
        object.kind = label.to_owned();
        object.x = pos.x.into();
        object.y = pos.y.into();
        Ok(object)
    }

    fn slider(&mut self, object: &mut HitObject, slider: &HitObjectSlider) -> Result<(), Error> {
        let points = slider.path.control_points();
        if points.len() < 2
            || points
                .iter()
                .any(|p| p.pos.length_squared() > 4096.0 * 4096.0)
        {
            return Err(Error::Beatmap);
        }
        let curve = BorrowedCurve::new(
            self.points.mode,
            points,
            slider.path.expected_dist(),
            &mut self.curves,
        );
        let distance = curve.dist();
        if !(0.0..=65_536.0).contains(&distance) || curve.path().len() > 16_384 {
            return Err(Error::Limit);
        }
        self.vertices_left = self
            .vertices_left
            .checked_sub(curve.path().len())
            .ok_or(Error::Limit)?;
        object.path = curve
            .path()
            .iter()
            .map(|point| {
                let pos = *point + slider.pos;
                (f64::from(pos.x), f64::from(pos.y))
            })
            .collect();
        object.spans = u32::try_from(slider.span_count()).map_err(|_| Error::Limit)?;
        let points = &self.points.control_points;
        let beat = beat_length(points, object.time);
        let change = points.difficulty_point_at(object.time);
        let sv = change.map_or(1.0, |p| p.slider_velocity);
        // Legacy slider velocity passes through a single-precision inherited
        // timing value before the client computes the span duration.
        let maximum = if matches!(self.points.mode, GameMode::Taiko | GameMode::Mania) {
            10000.0
        } else {
            1000.0
        };
        let inherited = f64::from((100.0 / sv) as f32).clamp(10.0, maximum);
        let velocity = 100.0 * self.difficulty.slider_multiplier / (beat * (inherited / 100.0));
        let span_duration = distance / velocity;
        object.end += f64::from(object.spans) * span_duration;
        if distance > 0.0 && change.is_none_or(|p| p.generate_ticks) {
            let mut tick_distance = velocity * beat / self.difficulty.slider_tick_rate;
            if self.format < 8 {
                tick_distance /= sv;
            }
            // SliderEventsIter materializes the current span's ticks. Bound both
            // that allocation and the number implied by repeating the span.
            if distance / tick_distance > 4096.0 {
                return Err(Error::Limit);
            }
            object.ticks = SliderEventsIter::new(
                object.time,
                span_duration,
                velocity,
                tick_distance,
                distance,
                1,
                &mut self.events,
            )
            .filter(|e| e.kind == SliderEventType::Tick)
            .map(|e| e.path_progress)
            .collect();
            self.nodes_left = self
                .nodes_left
                .checked_sub(object.ticks.len() * object.spans as usize)
                .ok_or(Error::Limit)?;
        }
        Ok(())
    }
}
