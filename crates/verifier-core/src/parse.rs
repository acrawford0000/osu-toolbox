//! Lossless verification records beside rosu-map's normalized difficulty settings.
//! Duplicate lines, raw hit samples and malformed input cannot be recovered from
//! the normal gameplay projection. Keep their original, one-based source locations.
use rosu_map::section::difficulty::Difficulty;
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone)]
pub(crate) struct Point {
    pub time: f64,
    pub beat: f64,
    pub red: bool,
    pub volume: i32,
    pub sample: i32,
    pub index: i32,
    pub meter: i32,
    pub effects: i32,
    pub line: usize,
}
impl Point {
    pub(crate) fn sv(&self) -> f64 {
        self.velocity().clamp(0.1, 10.)
    }
    fn velocity(&self) -> f64 {
        if self.red || self.beat >= 0. {
            1.
        } else {
            -100. / self.beat
        }
    }
}
#[derive(Default, Debug, Clone)]
pub(crate) struct Object {
    pub x: f64,
    pub y: f64,
    pub time: f64,
    pub end: f64,
    pub kind: u32,
    pub sound: u32,
    pub raw: String,
    pub line: usize,
    pub number: usize,
    pub repeats: u32,
    pub span: f64,
    pub length: f64,
    pub anchors: Vec<(f64, f64)>,
}
#[derive(Default, Debug, Clone)]
pub(crate) struct Map {
    pub index: usize,
    pub file: String,
    pub mode: u8,
    pub tier: u8,
    pub timing: Vec<Point>,
    pub objects: Vec<Object>,
    pub events: Vec<String>,
    pub breaks: Vec<(f64, f64)>,
    pub cs: f64,
    pub ar: f64,
    pub od: f64,
    pub hp: f64,
    pub slider_multiplier: f64,
    pub tick_rate: f64,
    pub fields: BTreeMap<String, String>,
    pub invalid_sliders: Vec<(usize, f64, &'static str)>,
    pub red_indices: Vec<usize>,
    pub incomplete: bool,
    pub dropped_objects: bool,
    pub combo_colours: Vec<String>,
}
impl Map {
    pub fn get(&self, key: &str) -> &str {
        self.fields.get(key).map_or("", String::as_str)
    }
    pub fn red_at(&self, t: f64) -> Option<&Point> {
        let i = self
            .red_indices
            .partition_point(|&i| self.timing[i].time <= t)
            .saturating_sub(1);
        self.red_indices.get(i).map(|&i| &self.timing[i])
    }
    pub fn beat_at(&self, t: f64) -> f64 {
        self.red_at(t).map_or(1000., |p| p.beat)
    }
    pub fn sv_at(&self, t: f64) -> f64 {
        let i = self.timing.partition_point(|p| p.time <= t);
        i.checked_sub(1).map_or(1., |i| self.timing[i].sv())
    }
    fn slider_span(&self, o: &Object) -> f64 {
        // The decoder reads length and multiplier as floats, then computes speed
        // in double precision. Reassociating the terms can move a truncated edge by 1 ms.
        let i = self.timing.partition_point(|p| p.time.floor() <= o.time);
        let sv = self.timing.get(i.saturating_sub(1)).map_or(1., |p| {
            if matches!(self.mode, 0 | 2) {
                p.sv()
            } else {
                p.velocity()
            }
        });
        let speed = 100. * sv * f64::from(self.slider_multiplier as f32) / self.beat_at(o.time);
        f64::from(o.length as f32) / speed
    }
}
fn number(raw: &str) -> Option<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.abs() <= 86_400_000.)
}
fn point(raw: &str, line: usize) -> Option<Point> {
    let mut f = raw.split(',').map(str::trim);
    let time = number(f.next()?)?;
    let beat = number(f.next()?)?;
    let meter = f.next().unwrap_or("4").parse().ok()?;
    let sample = f.next().unwrap_or("0").parse().ok()?;
    let index = f.next().unwrap_or("0").parse().ok()?;
    let volume = f.next().unwrap_or("100").parse().ok()?;
    let red = match f.next() {
        Some("1") => true,
        Some("0") => false,
        None => beat > 0.,
        _ => return None,
    };
    let effects = f.next().unwrap_or("0").parse().ok()?;
    if !(1..=1024).contains(&meter)
        || beat.abs() < 0.001
        || red != (beat > 0.)
        || !(-10000..=10000).contains(&volume)
    {
        return None;
    }
    Some(Point {
        time,
        beat,
        meter,
        sample,
        index,
        volume,
        red,
        effects,
        line,
    })
}
fn coord(s: &str) -> Option<f64> {
    number(s).filter(|n| n.abs() <= 131072.)
}
fn object(raw: &str, line: usize) -> Option<Object> {
    let mut f = raw.split(',').map(str::trim);
    let x = coord(f.next()?)?;
    let y = coord(f.next()?)?;
    let time = number(f.next()?)?;
    let kind = f.next()?.parse::<u32>().ok()?;
    let sound = f.next()?.parse().ok()?;
    let mut obj = Object {
        x,
        y,
        time,
        kind,
        sound,
        line,
        end: time,
        raw: raw.to_owned(),
        ..Object::default()
    };
    match kind & 139 {
        1 => {}
        2 => {
            for anchor in f.next()?.split('|').skip(1) {
                if let Some((x, y)) = anchor.split_once(':') {
                    if obj.anchors.len() >= 512 {
                        return None;
                    }
                    obj.anchors.push((coord(x)?, coord(y)?));
                } else if !matches!(anchor, "L" | "B" | "C" | "P") {
                    return None;
                }
            }
            obj.repeats = f.next()?.parse().ok()?;
            obj.length = number(f.next()?)?;
            if !(1..=4096).contains(&obj.repeats) || !(0.0..=131072.).contains(&obj.length) {
                return None;
            }
        }
        8 | 128 => {
            obj.end = number(f.next()?.split(':').next()?)?;
            if obj.end < time {
                return None;
            }
        }
        _ => return None,
    }
    Some(obj)
}
pub(crate) fn parse(index: usize, file: &str, text: &str) -> Map {
    let text = text.trim_start_matches('\u{feff}');
    let d = rosu_map::from_str::<Difficulty>(text).unwrap_or_default();
    let mut m = Map {
        file: file.into(),
        index,
        cs: d.circle_size.into(),
        ar: d.approach_rate.into(),
        od: d.overall_difficulty.into(),
        hp: d.hp_drain_rate.into(),
        slider_multiplier: d.slider_multiplier,
        tick_rate: d.slider_tick_rate,
        ..Map::default()
    };
    let mut section = "";
    let mut has_objects = false;
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with("//") {
            continue;
        }
        if raw.starts_with('[') && raw.ends_with(']') {
            section = raw;
            has_objects |= section == "[HitObjects]";
            continue;
        }
        match section {
            "[General]" | "[Metadata]" | "[Editor]" | "[Difficulty]" | "[Colours]" => {
                if let Some((key, value)) = raw.split_once(':') {
                    if m.fields.len() > 2048 || value.len() > 4096 {
                        m.incomplete = true;
                        continue;
                    }
                    // osu! cycles colours in declaration order, including skips.
                    if section == "[Colours]" && key.starts_with("Combo") {
                        if m.combo_colours.len() >= 256 {
                            m.incomplete = true;
                            continue;
                        }
                        m.combo_colours.push(value.trim().into());
                    } else {
                        m.fields.insert(key.trim().into(), value.trim().into());
                    }
                } else {
                    m.incomplete = true
                }
            }
            "[TimingPoints]" => {
                if let Some(p) = point(raw, line) {
                    m.timing.push(p)
                } else {
                    m.incomplete = true
                }
            }
            "[HitObjects]" => {
                if let Some(o) = object(raw, line) {
                    // A path with no nodes can still have a valid declared duration.
                    // Preserve timing evidence without manufacturing control points.
                    if o.kind & 2 != 0 && o.anchors.is_empty() {
                        m.invalid_sliders.push((line, o.time, "missing path nodes"));
                        m.incomplete = true;
                    }
                    m.objects.push(o)
                } else {
                    // Keep evidence even when gameplay geometry cannot be safely built.
                    m.incomplete = true;
                    m.dropped_objects = true;
                    let mut parts = raw.split(',');
                    if let Some(time) = parts.nth(2).and_then(number)
                        && parts
                            .next()
                            .and_then(|x| x.trim().parse::<u32>().ok())
                            .is_some_and(|k| k & 2 != 0)
                    {
                        let path = parts.nth(1).unwrap_or("");
                        let length = parts.nth(1).and_then(number);
                        if !path.contains(':') {
                            m.invalid_sliders.push((line, time, "missing path nodes"))
                        } else if length.is_some_and(|n| n < 0.) {
                            m.invalid_sliders
                                .push((line, time, "negative pixel length"))
                        }
                    }
                }
            }
            "[Events]" => {
                if raw.starts_with("2,") || raw.starts_with("Break,") {
                    let mut f = raw.split(',').skip(1);
                    if let (Some(s), Some(e)) =
                        (f.next().and_then(number), f.next().and_then(number))
                    {
                        if e > s {
                            m.breaks.push((s, e))
                        } else {
                            m.incomplete = true
                        }
                    } else {
                        m.incomplete = true
                    }
                }
                m.events.push(raw.into());
            }
            _ => {}
        }
    }
    m.mode = match m.get("Mode") {
        "" | "0" => 0,
        "1" => 1,
        "2" => 2,
        "3" => 3,
        _ => {
            m.incomplete = true;
            0
        }
    };
    m.tier = crate::tiers::classify(&m, None);
    m.dropped_objects |= !has_objects;
    m.incomplete |= !has_objects
        || !text.trim_start().starts_with("osu file format v")
        || m.get("Version").is_empty();
    m.timing
        .sort_by(|a, b| a.time.total_cmp(&b.time).then(b.red.cmp(&a.red)));
    m.red_indices = m
        .timing
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.red.then_some(i))
        .collect();
    m.incomplete |= m.red_indices.is_empty();
    m.objects.sort_by(|a, b| a.time.total_cmp(&b.time));
    for i in 0..m.objects.len() {
        let o = &m.objects[i];
        if o.kind & 2 != 0 {
            let span = m.slider_span(o);
            let duration = span * f64::from(o.repeats);
            if duration.is_finite() && (0.0..=86_400_000.).contains(&duration) {
                m.objects[i].span = span;
                m.objects[i].end += duration
            } else {
                m.incomplete = true
            }
        }
        m.objects[i].number = i + 1;
    }
    m
}
