use super::*;

type Settings = BTreeMap<String, String>;
const TEXTURE: f32 = 480. / 768.;

#[derive(Clone)]
struct Lane {
    flash_width: [f32; 2],
    left: f32,
    width: f32,
    edge: f32,
    right_edge: f32,
    background: Tint,
    light: Option<Tint>,
    color: Tint,
    key: Clip,
    down: Clip,
    note: Clip,
    head: Clip,
    body: Clip,
    tail: Clip,
    style: u8,
    key_sign: [f32; 2],
    note_sign: [f32; 2],
    body_sign: f32,
    tail_sign: f32,
}

#[derive(Clone)]
pub(super) struct Stage {
    lanes: Vec<Lane>,
    width: f32,
    start: Option<f32>,
    height: f32,
    pub(super) line: f32,
    upside: bool,
    under: bool,
    edge: Tint,
    judgement: Option<Tint>,
    light: f32,
    bar: f32,
    bar_color: Tint,
    left: Clip,
    right: Clip,
    hint: Clip,
    bottom: Clip,
    beam: Clip,
    flashes: [Clip; 2],
    grades: [Clip; 6],
    score: f32,
    combo: Option<f32>,
}

fn number(input: &str) -> Option<f32> {
    input.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn color(input: &str) -> Option<Tint> {
    if let Some(hex) = input.strip_prefix('#') {
        if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        return Some([
            u8::from_str_radix(&hex[..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ]);
    }
    let mut parts = input
        .split(',')
        .map(|v| v.trim().parse::<u16>().ok().map(|n| n.min(255) as u8));
    let rgb = [parts.next()??, parts.next()??, parts.next()??];
    if let Some(a) = parts.next() {
        a?;
    }
    parts.next().is_none().then_some(rgb)
}

fn asset(value: &str) -> String {
    let value = value
        .trim()
        .trim_matches('"')
        .replace('\\', "/")
        .to_lowercase();
    let stem = [".png", ".webp", ".jpg", ".jpeg"]
        .into_iter()
        .find_map(|suffix| value.strip_suffix(suffix))
        .unwrap_or(&value);
    stem.strip_suffix("@2x").unwrap_or(stem).to_owned()
}

impl Stage {
    pub(super) fn new(art: &ModeArt, settings: Option<&Settings>, count: usize) -> Option<Self> {
        let legacy = settings.is_some()
            || art.clips.contains_key("mania-key1")
            || art.clips.contains_key("mania-note1");
        if !legacy && !art.clips.keys().any(|k| k.starts_with("mania-")) {
            return None;
        }
        let read = |key: &str| settings?.get(key).map(String::as_str);
        let field = |key: &str, i: usize| number(read(key)?.split(',').nth(i)?);
        let pos = |key: &str, default: f32| field(key, 0).unwrap_or(default).clamp(0., 480.);
        let rgb = |key: &str| read(key).and_then(color);
        let clip = |key: &str, fallback: &str| {
            read(key)
                .and_then(|v| art.clips.get(&asset(v)))
                .or_else(|| art.clips.get(fallback))
                .cloned()
                .unwrap_or_default()
        };
        let edge = |i| {
            field("columnlinewidth", i)
                .unwrap_or(if legacy { 2. } else { 1. })
                .clamp(0., 40.)
        };
        let uniform = read("columnwidth").and_then(number);
        let mut total = 0.;
        let mut min_width = 240_f32;
        let mut lanes = Vec::with_capacity(count);
        for i in 0..count {
            let width = uniform
                .or_else(|| field("columnwidth", i))
                .unwrap_or(if legacy { 30. } else { 56. })
                .clamp(2., 240.);
            min_width = min_width.min(width);
            let special = 2 * i + 1 == count
                || (count > 4
                    && count.is_multiple_of(2)
                    && match read("specialstyle") {
                        Some("1") => i == 0,
                        Some("2") => i + 1 == count,
                        _ => false,
                    });
            let variant = if special {
                "s"
            } else if i.min(count - 1 - i) % 2 == 1 {
                "2"
            } else {
                "1"
            };
            let get = |kind: &str, suffix: &str| {
                clip(
                    &format!("{kind}image{i}{suffix}"),
                    &format!("mania-{kind}{variant}{suffix}"),
                )
            };
            let light = rgb(&format!("colourlight{}", i + 1));
            let palette = match variant {
                "s" => 2,
                "2" => 1,
                _ => 0,
            };
            let color = light
                .or_else(|| art.colors.get(palette % art.colors.len().max(1)).copied())
                .unwrap_or(WHITE);
            // UpsideDown mirrors the playfield. A zero per-column setting
            // cancels the mirror for that image. Tails face away from heads.
            let sign = |kind: &str, suffix: &str| {
                let key = format!("{kind}flipwhenupsidedown");
                let value = read(&format!("{key}{i}{suffix}")).or_else(|| read(&key));
                if read("upsidedown") == Some("1") && value != Some("0") {
                    -1.
                } else {
                    1.
                }
            };
            lanes.push(Lane {
                flash_width: ["lightingnwidth", "lightinglwidth"]
                    .map(|k| field(k, i).filter(|v| *v > 0.).unwrap_or(width).min(480.)),
                key_sign: [sign("key", ""), sign("key", "d")],
                note_sign: [sign("note", ""), sign("note", "h")],
                body_sign: sign("note", "l"),
                tail_sign: -sign("note", "t"),
                left: total,
                width,
                edge: edge(i),
                right_edge: edge(i + 1),
                background: rgb(&format!("colour{}", i + 1)).unwrap_or(if legacy {
                    [0; 3]
                } else {
                    [9, 19, 42]
                }),
                light,
                color,
                key: get("key", ""),
                down: get("key", "d"),
                note: get("note", ""),
                head: get("note", "h"),
                body: get("note", "l"),
                tail: get("note", "t"),
                style: field(&format!("notebodystyle{i}"), 0)
                    .or_else(|| field("notebodystyle", 0))
                    .unwrap_or_default() as u8,
            });
            total += width;
            if i + 1 < count {
                total += field("columnspacing", i)
                    .unwrap_or(0.)
                    .clamp(1. - width, 240.);
            }
        }
        let mut beam = clip("stagelight", "mania-stage-light");
        beam.fps = field("lightframepersecond", 0)
            .filter(|v| *v != 0.)
            .unwrap_or(60.)
            .clamp(1., 240.);
        Some(Self {
            lanes,
            width: total,
            start: field("columnstart", 0),
            height: field("widthfornoteheightscale", 0)
                .filter(|v| *v > 0.)
                .unwrap_or(min_width)
                .min(240.),
            line: pos("hitposition", 402.),
            light: pos("lightposition", 413.),
            upside: read("upsidedown") == Some("1"),
            under: read("keysundernotes") == Some("1"),
            edge: rgb("colourcolumnline").unwrap_or(if legacy { PLAIN } else { EDGE }),
            judgement: (read("judgementline") != Some("0"))
                .then(|| rgb("colourjudgementline").unwrap_or(WHITE)),
            bar: field("barlineheight", 0)
                .unwrap_or(if legacy { 1.2 } else { 0. })
                .clamp(0., 40.),
            bar_color: rgb("colourbarline").unwrap_or(EDGE),
            left: clip("stageleft", "mania-stage-left"),
            right: clip("stageright", "mania-stage-right"),
            bottom: clip("stagebottom", "mania-stage-bottom"),
            hint: clip("stagehint", "mania-stage-hint"),
            beam,
            flashes: ["lightingn", "lightingl"].map(|k| clip(k, k)),
            grades: ["hit0", "hit50", "hit100", "hit300", "hit200", "hit300g"]
                .map(|k| clip(k, &format!("mania-{k}"))),
            score: pos("scoreposition", if legacy { 300. } else { 160. }),
            combo: legacy.then(|| pos("comboposition", 111.)),
        })
    }

    pub(super) fn paint(
        &self,
        s: &mut Scene<'_>,
        keys: u32,
        notes: &[(usize, f32, f32, bool, u8)],
        y: impl Fn(f64) -> f32,
        flashes: &[Option<(f64, bool)>; 18],
    ) -> Option<()> {
        let u = s.h / 480.;
        let fit = (s.w / (u * self.width)).min(1.);
        let sx = u * fit;
        let width = self.width * sx;
        let free = (s.w - width).max(0.);
        let left = self
            .start
            .map(|v| v * u)
            .filter(|v| *v >= 0. && *v <= free)
            .unwrap_or(free / 2.);
        let screen_h = s.h;
        let stage_sign = if self.upside { -1. } else { 1. };
        let flip = |v: f32| if self.upside { screen_h - v } else { v };
        let line = self.line * u;
        let cx = |lane: &Lane| left + (lane.left + lane.width / 2.) * sx;
        let mid = left + width / 2.;
        for (edge, sign, art) in [(left, -1., &self.left), (left + width, 1., &self.right)] {
            if let Some(img) = art.at(s.time) {
                let w = img.w * TEXTURE * sx;
                s.sprite(
                    img,
                    (edge + sign * w / 2., s.h / 2.),
                    (w, s.h * stage_sign),
                    PLAIN,
                    255,
                )?;
            }
        }
        for (i, lane) in self.lanes.iter().enumerate() {
            let x = cx(lane);
            let w = lane.width * sx;
            let down = keys & (1 << i) != 0;
            s.line((x, 0.), (x, s.h), w / 2., lane.background)?;
            if lane.edge > 0. {
                s.line(
                    (x - w / 2., 0.),
                    (x - w / 2., s.h),
                    lane.edge * sx / 4.,
                    self.edge,
                )?;
            }
            if lane.right_edge > 0.
                && self
                    .lanes
                    .get(i + 1)
                    .is_none_or(|next| next.left != lane.left + lane.width)
            {
                s.line(
                    (x + w / 2., 0.),
                    (x + w / 2., s.h),
                    lane.right_edge * sx / 4.,
                    self.edge,
                )?;
            }
            if down {
                if let Some(img) = self.beam.at(s.time) {
                    let h = img.h * TEXTURE * u;
                    s.sprite(
                        img,
                        (x, flip(self.light * u - h / 2.)),
                        (w, h * stage_sign),
                        lane.light.unwrap_or(PLAIN),
                        255,
                    )?;
                } else if lane.light.is_some() || lane.key.frames.is_empty() {
                    s.line(
                        (x, flip(line - 75. * u)),
                        (x, flip(line)),
                        w * 0.42,
                        lane.color.map(|v| v / 3),
                    )?;
                }
            }
        }
        if let Some(img) = self.hint.at(s.time) {
            s.sprite(
                img,
                (mid, flip(line)),
                (width, img.h * 0.9 * u * stage_sign),
                PLAIN,
                255,
            )?;
        }
        if let Some(color) = self.judgement {
            s.line(
                (left, flip(line)),
                (left + width, flip(line)),
                u / 2.,
                color,
            )?;
        }
        if self.bar > 0. {
            let points = &s.map.timing;
            let mut remaining = 128;
            let first = points
                .partition_point(|p| p.time <= s.time)
                .saturating_sub(1);
            'bars: for (i, p) in points.iter().enumerate().skip(first).take(128) {
                let period = p.beat_length * f64::from(p.meter);
                if period <= 0. {
                    continue;
                }
                let mut n = ((s.time.max(p.time) - p.tempo_start) / period).ceil();
                if p.omit_first_bar_line {
                    n = n.max(1.);
                }
                while remaining > 0 {
                    let t = p.tempo_start + n * period;
                    if points.get(i + 1).is_some_and(|next| next.time <= t) {
                        break;
                    }
                    let row = y(t);
                    if row < 0. {
                        break 'bars;
                    }
                    s.line(
                        (left, flip(row)),
                        (left + width, flip(row)),
                        self.bar * u / 2.,
                        self.bar_color,
                    )?;
                    n += 1.;
                    remaining -= 1;
                }
            }
        }
        let receptors = |s: &mut Scene<'_>| {
            for (i, lane) in self.lanes.iter().enumerate() {
                let x = cx(lane);
                let w = lane.width * sx;
                let pressed = keys & (1 << i) != 0;
                let key = if pressed { lane.down.at(s.time) } else { None }
                    .or_else(|| lane.key.at(s.time));
                if let Some(img) = key {
                    let h = img.h * TEXTURE * u;
                    s.sprite(
                        img,
                        (x, flip(s.h - h / 2.)),
                        (w, h * lane.key_sign[usize::from(pressed)]),
                        PLAIN,
                        255,
                    )?;
                } else if !s.viewer {
                    let top = (self.line + 8.).min(450.) * u;
                    s.line(
                        (x, flip(top + 6. * u)),
                        (x, flip(top + 21. * u)),
                        (w * 0.44).min(13. * u),
                        if pressed { lane.color } else { EDGE },
                    )?;
                }
            }
            Some(())
        };
        if self.under {
            receptors(s)?;
        }
        let mut tile_budget = 1024;
        for &(index, head, tail, hold, alpha) in notes.iter().rev() {
            s.line_alpha = alpha;
            let lane = &self.lanes[index];
            let x = cx(lane);
            let w = lane.width * sx;
            let face =
                if hold { lane.head.at(s.time) } else { None }.or_else(|| lane.note.at(s.time));
            let height = |img: Image| self.height * sx * img.h / img.w;
            let h = face.map_or(14. * u, height);
            if hold && head > tail {
                let end = lane.tail.at(s.time).or(face);
                let th = end.map_or(10. * u, height);
                let top = tail - th / 2.;
                let bottom = head - h / 2.;
                if bottom > top && bottom > 0. {
                    if let Some(img) = lane.body.at(s.time) {
                        let tile = (w * img.h / img.w).max(u);
                        let visible = top.max(0.);
                        let tiles = ((bottom - visible) / tile).ceil() as usize;
                        if (1..=4).contains(&lane.style) && tiles <= tile_budget {
                            tile_budget -= tiles;
                            let anchor = if lane.style >= 3 { bottom } else { top };
                            let mut at = anchor + ((visible - anchor) / tile).floor() * tile;
                            for _ in 0..=tiles {
                                let a = at.max(top);
                                let b = (at + tile).min(bottom);
                                if b > a {
                                    s.sprite(
                                        img,
                                        (x, flip((a + b) / 2.)),
                                        (w, (b - a) * lane.body_sign),
                                        PLAIN,
                                        alpha,
                                    )?;
                                }
                                at += tile;
                            }
                        } else {
                            s.sprite(
                                img,
                                (x, flip((visible + bottom) / 2.)),
                                (w, (bottom - visible) * lane.body_sign),
                                PLAIN,
                                alpha,
                            )?;
                        }
                    } else {
                        s.line(
                            (x, flip(top.max(0.))),
                            (x, flip(bottom)),
                            w * 0.28,
                            lane.color.map(|c| c / 2),
                        )?;
                    }
                }
                if tail > 0. {
                    if let Some(img) = end {
                        s.sprite(
                            img,
                            (x, flip(tail - th / 2.)),
                            (w, th * lane.tail_sign),
                            PLAIN,
                            alpha,
                        )?;
                    } else if s.viewer {
                        s.mania_bar(x, flip(tail - th / 2.), w, th / 2., lane.color)?;
                    } else {
                        s.line(
                            (x - w * 0.32, flip(tail)),
                            (x + w * 0.32, flip(tail)),
                            w * 0.1,
                            lane.color,
                        )?;
                    }
                }
            }
            if let Some(img) = face {
                s.sprite(
                    img,
                    (x, flip(head - h / 2.)),
                    (w, h * lane.note_sign[usize::from(hold)]),
                    PLAIN,
                    alpha,
                )?;
            } else if s.viewer {
                s.mania_bar(x, flip(head - h / 2.), w - 2. * sx, h / 2., lane.color)?;
            } else {
                s.line(
                    (x - w * 0.34, flip(head)),
                    (x + w * 0.34, flip(head)),
                    w * 0.12,
                    lane.color,
                )?;
            }
        }
        s.line_alpha = 255;
        if !self.under {
            receptors(s)?;
        }
        if let Some(img) = self.bottom.at(s.time) {
            let h = img.h * u;
            s.sprite(
                img,
                (mid, flip(s.h - h / 2.)),
                (img.w * sx, h * stage_sign),
                PLAIN,
                255,
            )?;
        }
        if !s.viewer {
            // The web viewer composites these layers separately on its HUD.
            s.additive = true;
            for (lane, flash) in self.lanes.iter().zip(flashes) {
                let Some((at, held)) = *flash else { continue };
                let age = (s.time - at) as f32;
                let kind = usize::from(held);
                let frames = &self.flashes[kind].frames;
                if frames.is_empty() {
                    continue;
                }
                let fps = (frames.len() as f32 / 0.17).min(60.);
                let index = (age * fps / 1000.) as usize;
                let Some(&img) = frames.get(if held { index % frames.len() } else { index }) else {
                    continue;
                };
                let scale = u * TEXTURE * lane.flash_width[kind] / 30.;
                let alpha = if held {
                    255
                } else {
                    (255. * (1. - age / 160.)).round() as u8
                };
                s.sprite(
                    img,
                    (cx(lane), flip(line)),
                    (img.w * scale * fit, img.h * scale * stage_sign),
                    PLAIN,
                    alpha,
                )?;
            }
            s.additive = false;
            // Legacy skins can use pictograms for combo digits. This layer is
            // independent of hit300/300g, and disappears on a combo reset.
            if let Some(y) = self.combo
                && let Some(hud) = &s.reactions.mode_hud
            {
                let mut count = hud.combo_at(s.time);
                let mut digits = [None; 10];
                let mut width = 0.;
                let mut height = 0_f32;
                for slot in &mut digits {
                    if count == 0 {
                        break;
                    }
                    let Some(image) = s.art.combo_digits[(count % 10) as usize] else {
                        break;
                    };
                    *slot = Some(image);
                    width += if width == 0. {
                        image.w
                    } else {
                        (image.w - s.art.combo_overlap).max(1.)
                    };
                    height = height.max(image.h);
                    count /= 10;
                }
                if count == 0 {
                    let mut x = mid - width * sx * TEXTURE * 0.5;
                    for &img in digits.iter().rev().flatten() {
                        s.sprite(
                            img,
                            (
                                x + img.w * sx * TEXTURE * 0.5,
                                flip(y * u) + (height - img.h) * u * TEXTURE * 0.5,
                            ),
                            (img.w * sx * TEXTURE, img.h * u * TEXTURE),
                            PLAIN,
                            255,
                        )?;
                        x += (img.w - s.art.combo_overlap).max(1.) * sx * TEXTURE;
                    }
                }
            }
            let grades = &s.reactions.grades;
            let count = grades.partition_point(|e| e.0 <= s.time);
            if let Some(&(at, _, result)) = grades[..count].last()
                && s.time - at < 280.
            {
                let age = (s.time - at) as f32;
                let frames = &self.grades[usize::from(result)].frames;
                if let Some(&img) = frames.get((age / 50.) as usize).or_else(|| frames.last()) {
                    let scale = u * TEXTURE * (1. + 0.15 * (1. - age / 80.).clamp(0., 1.));
                    let alpha = (255. * ((280. - age) / 110.).min(1.)).round() as u8;
                    s.sprite(
                        img,
                        (mid, flip(self.score * u)),
                        (img.w * scale * fit, img.h * scale),
                        PLAIN,
                        alpha,
                    )?;
                }
            }
        }
        Some(())
    }
}

impl Scene<'_> {
    // Canvas anchors the bottom of the note to its time, including fallback bars.
    pub(super) fn mania_bar(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        half_height: f32,
        tint: Tint,
    ) -> Option<()> {
        let half_width = width.max(1.) * 0.5;
        let radius = half_height.min(half_width);
        let dx = half_width - radius;
        let dy = half_height - radius;
        self.line((x - dx, y - dy), (x + dx, y + dy), radius, tint)
    }
}
