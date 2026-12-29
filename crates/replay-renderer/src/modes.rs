//! Native non-standard playfields. Input and geometry share an absolute chart
//! clock. These are visual projections, not judgements or score simulation.
use super::{Frame, RenderOptions, circle_rgba, paint, recorded};
use osu_replay::{Beatmap, HitObject};
use tiny_skia::{LineCap, PathBuilder, PixmapMut, Stroke, Transform};

mod drum;
mod fruit;
pub use fruit::ViewerFruit;
mod feedback;
mod mania;
use super::skin::Skin;
use std::collections::BTreeMap;
use std::sync::Arc;

const PLAIN: Tint = [255; 3];

#[derive(Clone, Copy)]
struct Image {
    index: usize,
    w: f32,
    h: f32,
}

impl Image {
    fn scaled(self, scale: f32) -> Pixel {
        (self.w * scale, self.h * scale)
    }
}

#[derive(Clone, Default)]
struct Clip {
    frames: Arc<[Image]>,
    fps: f32,
}

impl Clip {
    fn at(&self, time: f64) -> Option<Image> {
        if self.frames.is_empty() {
            return None;
        }
        let frame = (time.max(0.) * f64::from(self.fps) / 1000.) as usize;
        Some(self.frames[frame % self.frames.len()])
    }
}

/// Pre-resolved logical sizes and indices in the shared skin image table.
/// Never retain decoded pixels or rebuild file names while painting notes.
#[derive(Clone, Default)]
pub(super) struct ModeArt {
    clips: Arc<BTreeMap<String, Clip>>,
    stages: Arc<BTreeMap<usize, mania::Stage>>,
    combo_digits: [Option<Image>; 10],
    combo_overlap: f32,
    colors: Arc<[Tint]>,
    hyper_dash: Option<Tint>,
}

impl ModeArt {
    pub(super) fn new(skin: &Skin) -> Self {
        let mut clips = BTreeMap::new();
        let mut animations = BTreeMap::<&str, Vec<(usize, Image)>>::new();
        for (index, (name, image)) in skin.images.iter().enumerate() {
            if image.width == 0 || image.height == 0 {
                continue;
            }
            let density = f32::from(image.density.max(1));
            let img = Image {
                index,
                w: image.width as f32 / density,
                h: image.height as f32 / density,
            };
            clips.insert(
                name.clone(),
                Clip {
                    frames: Arc::from([img]),
                    fps: 0.,
                },
            );
            if let Some((stem, number)) = name.rsplit_once('-')
                && let Ok(n) = number.parse::<usize>()
            {
                animations.entry(stem).or_default().push((n, img));
            }
        }
        for (name, mut frames) in animations {
            frames.sort_unstable_by_key(|f| f.0);
            if RESULTS.contains(&name) {
                frames.dedup_by_key(|f| f.0);
                let count = frames
                    .iter()
                    .enumerate()
                    .take_while(|(i, (n, _))| i == n)
                    .count();
                if count == 0 {
                    continue;
                }
                frames.truncate(count);
            }
            let fps = if skin.frame_rate > 0. {
                skin.frame_rate
            } else {
                frames.len() as f32
            };
            clips.insert(
                name.into(),
                Clip {
                    frames: frames.into_iter().map(|(_, img)| img).collect(),
                    fps,
                },
            );
        }
        let mut art = Self {
            combo_digits: std::array::from_fn(|n| {
                let prefix = skin.combo_prefix.as_deref().unwrap_or("score");
                clips.get(&format!("{prefix}-{n}"))?.at(0.)
            }),
            combo_overlap: skin.combo_overlap,
            clips: Arc::new(clips),
            colors: Arc::from(skin.colors.as_slice()),
            hyper_dash: skin.hyper_dash,
            ..Self::default()
        };
        let mut stages = BTreeMap::new();
        for n in 1..=18 {
            if let Some(stage) = mania::Stage::new(&art, skin.mania.get(&(n as u8)), n) {
                stages.insert(n, stage);
            }
        }
        art.stages = Arc::new(stages);
        art
    }

    fn get(&self, name: &str, time: f64) -> Option<Image> {
        self.clips.get(name)?.at(time)
    }
}

const RESULTS: [&str; 4] = ["hit0", "hit50", "hit100", "hit300"];

pub(super) fn result_sprite(name: &str) -> bool {
    let base = name
        .rsplit_once('-')
        .filter(|(_, n)| (1..=4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(name, |(base, _)| base);
    RESULTS.contains(&base)
}

pub(super) struct Popup {
    pub(super) image: Option<usize>,
    grade: u8,
    pub(super) center: Pixel,
    pub(super) scale: f32,
    pub(super) opacity: f64,
}

pub(super) const RESULT_SIZE: u32 = 384;

impl Popup {
    /// Readable vector fallback for skins without a result image, including
    /// partial atlas uploads. Both native renderers consume the same strokes.
    pub(super) fn fallback(&self, mut emit: impl FnMut(Primitive) -> Option<()>) -> Option<()> {
        let (tint, digits): (_, &[u8]) = match self.grade {
            0 => ([255, 82, 116], &[]),
            1 => ([253, 215, 120], b"50"),
            2 => ([156, 220, 130], b"100"),
            _ => return Some(()),
        };
        let (x, y) = self.center;
        let size = self.scale * 38.;
        let pos = |a: f32, b: f32| (x + a * size, y + b * size);
        let mut line = |a, b| {
            emit(Primitive {
                sprite: None,
                additive: false,
                rotation: 0.,
                a,
                b,
                outer: size * 0.09,
                inner: -1.,
                tint,
                alpha: (self.opacity * 255.).round() as u8,
            })
        };
        if digits.is_empty() {
            line(pos(-0.54, -0.54), pos(0.54, 0.54))?;
            return line(pos(-0.54, 0.54), pos(0.54, -0.54));
        }
        for (i, digit) in digits.iter().enumerate() {
            let dx = (i as f32 - (digits.len() - 1) as f32 * 0.5) * 0.76;
            let points: &[(f32, f32)] = match digit {
                b'1' => &[(-0.2, -0.3), (0., -0.45), (0., 0.45)],
                b'5' => &[
                    (0.22, -0.45),
                    (-0.22, -0.45),
                    (-0.22, 0.),
                    (0.22, 0.),
                    (0.22, 0.45),
                    (-0.22, 0.45),
                ],
                _ => &[
                    (-0.22, -0.45),
                    (0.22, -0.45),
                    (0.22, 0.45),
                    (-0.22, 0.45),
                    (-0.22, -0.45),
                ],
            };
            for segment in points.windows(2) {
                line(
                    pos(dx + segment[0].0, segment[0].1),
                    pos(dx + segment[1].0, segment[1].1),
                )?;
            }
        }
        Some(())
    }
}

impl ModeArt {
    /// Incomplete uploads keep the original clock and hold the last
    /// contiguous frame. Absent art uses the same fallback as a missing skin.
    pub(super) fn uploaded_results(&mut self, has: impl Fn(usize) -> bool) {
        for name in RESULTS {
            if let Some(clip) = Arc::make_mut(&mut self.clips).get_mut(name)
                && let Some(n) = clip.frames.iter().position(|img| !has(img.index))
            {
                clip.frames = Arc::from(&clip.frames[..n]);
            }
        }
    }

    /// Match the viewer's non-looping hit sprites on an absolute chart clock.
    pub(super) fn popup(
        &self,
        o: &HitObject,
        result: super::live_hud::HitResult,
        now: f64,
        field: &super::Field,
    ) -> Option<Popup> {
        let age = now - result.time;
        if !(0.0..500.).contains(&age) {
            return None;
        }
        let label = *RESULTS.get(usize::from(result.grade))?;
        let image = self.clips.get(label).and_then(|clip| {
            let frame = (age * f64::from(clip.fps) / 1000.) as usize;
            clip.frames
                .get(frame)
                .or_else(|| clip.frames.last())
                .map(|image| image.index)
        });
        if image.is_none() && result.grade == 3 {
            return None;
        }
        let head = (o.x, o.y);
        let point = if o.kind == "spinner" {
            (256., 192.)
        } else if result.tail && o.spans % 2 == 1 {
            o.path.last().copied().unwrap_or(head)
        } else {
            head
        };
        let mut center = field.screen(point);
        if result.grade == 0 {
            center.1 += 22. * field.scale * (age as f32 / 500.).powi(2);
        }
        let scale = field.radius / 64. * (1. + 0.22 * (1. - (age as f32 / 110.).min(1.)).powi(2));
        Some(Popup {
            image,
            grade: result.grade,
            center,
            scale,
            opacity: ((500. - age) / 180.).min(1.),
        })
    }
}

type Pixel = (f32, f32);
type Tint = [u8; 3];
const WHITE: Tint = [255, 249, 236];
const BLUE: Tint = [72, 189, 232];
const RED: Tint = [244, 83, 64];
const GOLD: Tint = [255, 199, 67];
const EDGE: Tint = [66, 70, 89];
const DARK: Tint = [26, 28, 39];
const VISIBLE: usize = 1024;

/// Pixel-space round stroke. Equal endpoints denote a filled disc (inner
/// negative) or a ring. Emit in painter's order on either backend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Primitive {
    pub(super) additive: bool,
    pub(super) rotation: f32,
    /// Sprite index, with a = pixel center and b = signed pixel size (negative mirrors that axis).
    pub(super) sprite: Option<usize>,
    pub(super) a: Pixel,
    pub(super) b: Pixel,
    pub(super) outer: f32,
    pub(super) inner: f32,
    pub(super) tint: Tint,
    pub(super) alpha: u8,
}

impl Primitive {
    pub(super) fn raster(self, canvas: &mut PixmapMut<'_>) -> Option<()> {
        if self.a == self.b {
            let (r, stroke) = if self.inner > 0. {
                (
                    (self.outer + self.inner) * 0.5,
                    Some(self.outer - self.inner),
                )
            } else {
                (self.outer, None)
            };
            let [red, green, blue] = self.tint;
            circle_rgba(canvas, self.a, r, stroke, [red, green, blue, self.alpha]);
        } else {
            let [r, g, b] = self.tint;
            let mut brush = paint(self.tint);
            brush.set_color_rgba8(r, g, b, self.alpha);
            let mut path = PathBuilder::new();
            path.move_to(self.a.0, self.a.1);
            path.line_to(self.b.0, self.b.1);
            canvas.stroke_path(
                &path.finish()?,
                &brush,
                &Stroke {
                    width: self.outer * 2.,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
        Some(())
    }
}

// Fixed chart-time samples keep paused frames and backwards seeks deterministic.
pub(super) fn trail(
    time: f64,
    scale: f32,
    tint: Tint,
    sample: impl Fn(f64) -> Option<Pixel>,
    mut emit: impl FnMut(Primitive) -> Option<()>,
) -> Option<()> {
    let mut previous = sample(time - 180.);
    for i in 1..=18 {
        let next = sample(time - f64::from(18 - i) * 10.);
        if let (Some(a), Some(b)) = (previous, next)
            && a != b
        {
            let weight = i as f32 / 18.;
            emit(Primitive {
                additive: false,
                rotation: 0.,
                sprite: None,
                a,
                b,
                tint,
                inner: -1.,
                outer: 1.45 * (0.7 + weight * 0.55) * scale,
                alpha: ((0.11 + weight * 0.64) * 255.).round() as u8,
            })?;
        }
        previous = next;
    }
    Some(())
}

struct Scene<'a> {
    reactions: &'a feedback::Track,
    additive: bool,
    viewer: bool,
    rotation: f32,
    line_alpha: u8,
    art: &'a ModeArt,
    options: RenderOptions,
    map: &'a Beatmap,
    time: f64,
    frames: &'a [Frame],
    w: f32,
    h: f32,
    emit: &'a mut dyn FnMut(Primitive) -> Option<()>,
}

impl Scene<'_> {
    fn sprite(&mut self, image: Image, a: Pixel, b: Pixel, tint: Tint, alpha: u8) -> Option<()> {
        (self.emit)(Primitive {
            additive: self.additive,
            rotation: self.rotation,
            sprite: Some(image.index),
            a,
            b,
            tint,
            alpha,
            outer: 0.,
            inner: -1.,
        })
    }
    fn line(&mut self, a: Pixel, b: Pixel, r: f32, tint: Tint) -> Option<()> {
        (self.emit)(Primitive {
            additive: false,
            rotation: 0.,
            sprite: None,
            a,
            b,
            outer: r,
            inner: -1.,
            tint,
            alpha: self.line_alpha,
        })
    }
    fn disc(&mut self, p: Pixel, r: f32, tint: Tint) -> Option<()> {
        self.line(p, p, r, tint)
    }
    fn ring(&mut self, p: Pixel, r: f32, width: f32, tint: Tint) -> Option<()> {
        (self.emit)(Primitive {
            additive: false,
            rotation: 0.,
            sprite: None,
            a: p,
            b: p,
            outer: r,
            inner: r - width,
            tint,
            alpha: self.line_alpha,
        })
    }
    fn input(&self) -> Option<Frame> {
        let i = self.frames.partition_point(|f| f.0 <= self.time);
        self.frames.get(i.checked_sub(1)?).copied()
    }
}

/// Built once per decoded map. Only the selected ruleset allocates data.
/// Decoder limits are 40k objects and 40k timing points. Keep the short
/// visible list on the stack even for pathological overlapping holds.
#[derive(Default)]
pub(super) struct Modes {
    recordings: [feedback::Track; 4],
    pub(super) hidden: bool,
    pub(super) standard: Option<(f32, f64)>,
    pub(super) viewer_scroll: Option<(f64, bool)>,
    pub(super) drum_pulse: bool,
    pub(super) timings: Vec<super::ViewerTiming>,
    ends: Vec<f64>,
    drum_rates: Vec<f64>,
    slowest: f64,
    scroll: Vec<(f64, f64)>,
    dominant: f64,
    drops: Vec<Drop>,
    viewer_catch: Option<fruit::CatchField>,
}

impl Modes {
    pub(super) fn outcomes(&self, slot: usize) -> &[super::ViewerTiming] {
        if self.timings.is_empty() {
            let input = &self.recordings[slot];
            input
                .standard
                .as_ref()
                .map_or(&input.timings, super::live_hud::LiveHud::timings)
        } else {
            &self.timings
        }
    }
    pub(super) fn standard_results(&self, slot: usize) -> &[Option<super::live_hud::HitResult>] {
        if !self.timings.is_empty() {
            return &[];
        }
        self.recordings[slot]
            .standard
            .as_ref()
            .map_or(&[], super::live_hud::LiveHud::results)
    }

    pub(super) fn new(map: &Beatmap) -> Self {
        let mut data = Self::default();
        if map.mode == 2 {
            data.drops = catch_objects(map);
        }
        if matches!(map.mode, 1 | 3) {
            let mut end = f64::NEG_INFINITY;
            data.ends = map
                .objects
                .iter()
                .map(|o| {
                    end = end.max(o.end);
                    end
                })
                .collect();
        }
        if map.mode == 1 {
            data.drum_rates = map
                .objects
                .iter()
                .map(|o| {
                    let j = map.timing.partition_point(|p| p.time <= o.time);
                    map.timing
                        .get(j.saturating_sub(1))
                        .filter(|p| p.beat_length > 0. && p.velocity > 0.)
                        .map_or(1., |p| 1000. * p.velocity / p.beat_length)
                })
                .collect();
            data.slowest = data
                .drum_rates
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
        }
        if map.mode == 3 {
            let mut durations = BTreeMap::new();
            let end = data.ends.last().copied().unwrap_or_default();
            for (i, p) in map.timing.iter().enumerate() {
                let distance = if i == 0 {
                    p.time
                } else {
                    let (base, speed) = data.scroll[i - 1];
                    base + (p.time - map.timing[i - 1].time) * speed
                };
                data.scroll.push((
                    distance,
                    (500. * p.velocity / p.beat_length.max(1.)).clamp(0.1, 10.),
                ));
                let stop = map.timing.get(i + 1).map_or(end, |n| n.time.min(end));
                let start = if i == 0 { 0. } else { p.time };
                if stop > start && p.beat_length > 0. {
                    let key = (p.beat_length * 1000.).round() as u64;
                    let entry = durations.entry(key).or_insert((0_f64, i));
                    entry.0 += stop - start;
                }
            }
            data.dominant = durations
                .into_iter()
                .max_by(|(_, a), (_, b)| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
                .map_or(500., |(beat, _)| beat.max(1) as f64 / 1000.);
        }
        data
    }

    pub(super) fn draw(
        &self,
        map: &Beatmap,
        time: f64,
        frames: &[Frame],
        (width, height): (u32, u32),
        options: RenderOptions,
        emit: impl FnMut(Primitive) -> Option<()>,
    ) -> Option<()> {
        self.draw_skinned(
            map,
            time,
            frames,
            (width, height),
            options,
            &ModeArt::default(),
            emit,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_skinned(
        &self,
        map: &Beatmap,
        time: f64,
        frames: &[Frame],
        (width, height): (u32, u32),
        options: RenderOptions,
        art: &ModeArt,
        mut emit: impl FnMut(Primitive) -> Option<()>,
    ) -> Option<()> {
        if !time.is_finite() || width == 0 || height == 0 {
            return None;
        }
        let mut scene = Scene {
            reactions: &self.recordings[options.recording],
            additive: false,
            viewer: !self.timings.is_empty(),
            rotation: 0.,
            line_alpha: 255,
            art,
            options,
            map,
            time,
            frames,
            w: width as f32,
            h: height as f32,
            emit: &mut emit,
        };
        match map.mode {
            1 => self.taiko(&mut scene),
            2 => self.catch(&mut scene),
            3 => self.mania(&mut scene),
            _ => None,
        }
    }

    pub(super) fn raster(
        &self,
        map: &Beatmap,
        time: f64,
        frames: &[Frame],
        options: RenderOptions,
        canvas: &mut PixmapMut<'_>,
    ) -> bool {
        self.draw(
            map,
            time,
            frames,
            (canvas.width(), canvas.height()),
            options,
            |p| p.raster(canvas),
        )
        .is_some()
    }

    fn taiko(&self, s: &mut Scene<'_>) -> Option<()> {
        let map = s.map;
        let aspect = s.w / s.h;
        let unit = (s.h / 768. * aspect / aspect.clamp(1.25, 16. / 9.)).min(s.h / 600.);
        let height = 200. * unit;
        let y = s.h * 135. / 480. + height * 0.5;
        let target = 256. * unit;
        let span = (s.w / s.h).clamp(1.25, 16. / 9.) * 480. - 160.;
        let speed = f64::from((s.w - target) * 0.14 / span) * map.slider_multiplier;
        // The viewer paints its skinned lane and grade behind this transparent note layer.
        if self.timings.is_empty() {
            s.drum_lane(unit, y, target, speed)?;
            let grades = &s.reactions.grades;
            let count = grades.partition_point(|e| e.0 <= s.time);
            if let Some(&(at, _, grade)) = grades[..count].last()
                && s.time - at < 250.
            {
                let key = match grade {
                    3 => "taiko-hit300",
                    2 => "taiko-hit100",
                    _ => "taiko-hit0",
                };
                if let Some(clip) = s.art.clips.get(key) {
                    let age = s.time - at;
                    let index =
                        (age * if clip.fps > 0. {
                            f64::from(clip.fps)
                        } else {
                            20.
                        } / 1000.) as usize;
                    if let Some(&img) = clip.frames.get(index).or_else(|| clip.frames.last()) {
                        s.sprite(
                            img,
                            (target, y),
                            (150. * unit, 150. * unit * img.h / img.w),
                            PLAIN,
                            (255. * (1. - age / 250.)).round() as u8,
                        )?;
                    }
                }
            }
        }
        let mut keys = s.input().map_or(0, |f| f.3);
        let mut notes = [drum::Note::default(); VISIBLE];
        let mut count = 0;
        let first = self.ends.partition_point(|&end| end + 90. < s.time);
        // A slow object can enter before an earlier, faster one.
        let last = s.time + f64::from(s.w - target + height * 0.5) / (speed * self.slowest);
        for (i, o) in map.objects.iter().enumerate().skip(first) {
            if o.time > last {
                break;
            }
            if o.end + 90. < s.time
                || self
                    .outcomes(s.options.recording)
                    .get(i)
                    .and_then(|t| t.head)
                    .is_some_and(|j| j.time <= s.time)
            {
                continue;
            }
            let long = matches!(o.kind.as_str(), "slider" | "spinner");
            if self.timings.is_empty() && s.frames.is_empty() && o.time <= s.time {
                let beat = ((s.time - o.time) / 70.) as usize;
                let hand = if o.sound & 4 != 0 {
                    5
                } else if (i + beat).is_multiple_of(2) {
                    1
                } else {
                    4
                };
                if (!long && beat == 0) || (long && s.time <= o.end) {
                    keys |= if o.sound & 10 != 0 || (long && beat % 2 == 1) {
                        hand << 1
                    } else {
                        hand
                    };
                }
                if !long {
                    continue;
                }
            }
            let v = self.drum_rates[i];
            let r = height * 0.2375 / if o.sound & 4 != 0 { 0.65 } else { 1. };
            let mut x = target + ((o.time - s.time) * speed * v) as f32;
            if long {
                x = x.max(target);
            }
            if x > s.w + r || x < target - r {
                continue;
            }
            let tail = (target + ((o.end - s.time) * speed * v) as f32).min(s.w + r);
            let mut opacity = (1. + (o.end - s.time) / 90.).clamp(0., 1.);
            if self.hidden {
                opacity *= f64::from(((x - target - 30. * unit) / (125. * unit)).clamp(0., 1.));
            }
            notes[count] = drum::Note {
                x,
                tail,
                r,
                sound: o.sound,
                long,
                spin: o.kind == "spinner",
                alpha: (opacity * 255.).round() as u8,
            };
            count += 1;
            if count == VISIBLE {
                break;
            }
        }
        for &note in notes[..count].iter().rev() {
            s.drum_note(note, y, self.drum_pulse)?;
        }
        // The viewer draws the drum with its legacy skin offsets and strike history.
        if !self.timings.is_empty() {
            return Some(());
        }
        s.drum_reactions(target, y, height)?;
        if let Some(bar) = s.art.get("taiko-bar-left", s.time) {
            s.sprite(bar, (90. * unit, y), (180. * unit, height), PLAIN, 255)?;
            return s.strikes(keys, unit, y);
        }
        let center = 80. * unit;
        s.disc((center, y), 70. * unit, WHITE)?;
        s.disc((center, y), 65. * unit, EDGE)?;
        for (sign, don, rim) in [(-1., 1, 2), (1., 4, 8)] {
            let x = center + sign * 26. * unit;
            s.disc((x, y), 28. * unit, if keys & don != 0 { RED } else { DARK })?;
            for side in [-1., 1.] {
                s.disc(
                    (x, y + side * 43. * unit),
                    11. * unit,
                    if keys & rim != 0 { BLUE } else { DARK },
                )?;
            }
        }
        Some(())
    }

    fn scroll_at(&self, map: &Beatmap, t: f64) -> f64 {
        let n = map.timing.partition_point(|p| p.time <= t);
        if n == 0 {
            return t;
        }
        let (base, speed) = self.scroll[n - 1];
        base + (t - map.timing[n - 1].time) * speed
    }

    fn mania(&self, s: &mut Scene<'_>) -> Option<()> {
        let map = s.map;
        let lanes = (map.cs.round_ties_even() as usize).clamp(1, 18);
        let unit = s.h / 480.;
        let stage = s.art.stages.get(&lanes);
        let width = (56. * unit).min(s.w / lanes as f32);
        let start = (s.w - width * lanes as f32) * 0.5;
        let line = stage.map_or(402., |a| a.line) * unit;
        let x = |i: usize| start + (i as f32 + 0.5) * width;
        let color = |i: usize| {
            if 2 * i + 1 == lanes {
                GOLD
            } else if i.min(lanes - 1 - i) % 2 == 1 {
                BLUE
            } else {
                WHITE
            }
        };
        let mut keys = s
            .input()
            .filter(|_| {
                self.outcomes(s.options.recording).is_empty()
                    || s.frames.last().is_some_and(|f| s.time <= f.0)
            })
            .map_or(0, |f| f.1 as u32);
        let recorded_speed = s.input().map_or(0., |f| {
            (f64::from(f.2) * 6000. / self.dominant).round() / 10.
        });
        let speed = s
            .options
            .mania_speed
            .unwrap_or(if (1.0..=40.0).contains(&recorded_speed) {
                recorded_speed
            } else {
                8.
            });
        let (units, constant) = self
            .viewer_scroll
            .unwrap_or((402. * speed * self.dominant / (11485. * 500.), false));
        let scale = units * f64::from(unit);
        let scroll = |t| if constant { t } else { self.scroll_at(map, t) };
        let now = scroll(s.time);
        let y = |t| line - ((scroll(t) - now) * scale) as f32;
        let mut flashes = [None; 18];
        let mut notes = [(0_usize, 0., 0., false, 255); VISIBLE];
        let mut count = 0;
        let first = self.ends.partition_point(|&end| end + 320. < s.time);
        for (i, o) in map.objects.iter().enumerate().skip(first) {
            if o.end + 320. < s.time {
                continue;
            }
            let lane = ((o.x * lanes as f64 / 512.) as usize).min(lanes - 1);
            if s.frames.is_empty() && o.time <= s.time && s.time <= o.end.max(o.time + 70.) {
                keys |= 1 << lane;
            }
            let hold = o.end > o.time;
            let (head, alpha) = if let Some(timing) = self.outcomes(s.options.recording).get(i) {
                let judged = timing.head.filter(|j| j.time <= s.time);
                let outcome = if hold { timing.tail } else { timing.head };
                let held = hold
                    && judged.is_some_and(|j| j.hit)
                    && keys & (1 << lane) != 0
                    && s.time <= o.end;
                if !s.viewer
                    && let Some(j) = timing.tail.filter(|t| t.time <= s.time).or(judged)
                    && j.hit
                    && (held || s.time - j.time < 160.)
                    && flashes[lane].is_none_or(|(at, _)| at < j.time)
                {
                    flashes[lane] = Some((j.time, held));
                }
                if o.end + 120. < s.time || outcome.is_some_and(|j| j.hit && j.time <= s.time) {
                    continue;
                }
                let mut opacity = (1. + (o.end - s.time) / 120.).clamp(0., 1.)
                    * if hold && judged.is_some() && !held {
                        0.46
                    } else {
                        1.
                    };
                if self.hidden {
                    opacity *= f64::from((((line - y(o.end)) / unit - 36.) / 108.).clamp(0., 1.));
                }
                (
                    if held { line } else { y(o.time) },
                    (opacity * 255.).round() as u8,
                )
            } else {
                if o.end < s.time {
                    continue;
                }
                (y(o.time).min(line), 255)
            };
            if head < -width {
                break;
            }
            notes[count] = (
                lane,
                head,
                if stage.is_some() {
                    y(o.end)
                } else {
                    y(o.end).max(-width)
                },
                hold,
                alpha,
            );
            count += 1;
            if count == VISIBLE {
                break;
            }
        }
        if let Some(stage) = stage {
            return stage.paint(s, keys, &notes[..count], y, &flashes);
        }
        for i in 0..lanes {
            let pressed = keys & (1 << i) != 0;
            s.line(
                (x(i), 0.),
                (x(i), s.h),
                width * 0.5,
                if pressed { [37, 58, 83] } else { [9, 19, 42] },
            )?;
            let left = x(i) - width * 0.5;
            s.line((left, 0.), (left, s.h), unit * 0.5, EDGE)?;
            if !s.viewer {
                s.line(
                    (x(i), line + width * 0.43),
                    (x(i), s.h),
                    width * 0.44,
                    if pressed { color(i) } else { EDGE },
                )?;
            }
        }
        s.line((start, line), (s.w - start, line), 1.5 * unit, WHITE)?;
        for &(lane, head, tail, _, alpha) in notes[..count].iter().rev() {
            s.line_alpha = alpha;
            let cx = x(lane);
            let tint = color(lane);
            if tail < head {
                s.line((cx, tail), (cx, head), width * 0.28, tint.map(|c| c / 2))?;
                s.line(
                    (cx - width * 0.32, tail),
                    (cx + width * 0.32, tail),
                    width * 0.10,
                    tint,
                )?;
            }
            if s.viewer {
                s.mania_bar(cx, head - 7. * unit, width - 2. * unit, 7. * unit, tint)?;
            } else {
                s.line(
                    (cx - width * 0.34, head),
                    (cx + width * 0.34, head),
                    width * 0.12,
                    tint,
                )?;
            }
        }
        Some(())
    }

    fn catch(&self, s: &mut Scene<'_>) -> Option<()> {
        if let Some(field) = &self.viewer_catch {
            return field.draw(s, self.hidden);
        }
        let scale = (s.w / 640.).min(s.h / 480.);
        let line = s.h * 0.86;
        let r = (54.4 - 4.48 * s.map.cs.clamp(0., 10.)) as f32;
        let half = 106.75 * r / 64.;
        let centre = s.w * 0.5;
        let x = |v: f64| centre + (v.clamp(0., 512.) as f32 - 256.) * scale;
        let ar = s.map.ar.clamp(0., 10.);
        let preempt = 1200. + (5. - ar) * if ar > 5. { 150. } else { 120. };
        let first = self.drops.partition_point(|o| o.time < s.time - 250.);
        if s.art.clips.is_empty() {
            s.line(
                (x(0.) - 8. * scale, line),
                (x(512.) + 8. * scale, line),
                scale,
                EDGE,
            )?;
        }
        let [red, green, blue] = s.art.hyper_dash.unwrap_or([252, 95, 120]);
        for (i, o) in self.drops[first..].iter().take(VISIBLE).enumerate() {
            if o.time >= s.time + preempt {
                break;
            }
            if o.time <= s.time
                && s.reactions
                    .contacts
                    .get(first + i)
                    .copied()
                    .unwrap_or_else(|| {
                        s.frames.is_empty()
                            || recorded(s.frames, o.time).is_some_and(|p| {
                                (p.0.clamp(0., 512.) - o.x).abs() <= f64::from(half * 0.8)
                            })
                    })
            {
                continue;
            }
            let y = line - ((o.time - s.time) / preempt) as f32 * s.h * (440. / 480.);
            let alpha = ((1. + (o.time - s.time) / 250.).clamp(0., 1.) * 255.) as u8;
            s.rotation = o.tilt(s.time);
            s.line_alpha = alpha;
            s.fruit(
                o,
                (x(o.x), y),
                r * scale,
                alpha,
                o.dash.then_some(([red, green, blue, 255], scale)),
            )?;
        }
        s.rotation = 0.;
        s.line_alpha = 255;
        let pos = if s.frames.is_empty() {
            self.auto_x(s.time)
        } else {
            recorded(s.frames, s.time).map_or(256., |p| p.0)
        };
        if self.catcher(s, scale, line, r, half, x(pos))? {
            return Some(());
        }
        if s.options.trails {
            let frames = s.frames;
            trail(
                s.time,
                scale * s.options.cursor_size,
                BLUE,
                |t| {
                    let v = if frames.is_empty() {
                        self.auto_x(t)
                    } else {
                        recorded(frames, t)?.0
                    };
                    Some((x(v), line + 5. * scale))
                },
                &mut *s.emit,
            )?;
        }
        let cx = x(pos);
        let reach = half * scale;
        let tint = if s.input().is_some_and(|f| f.3 == 1) {
            GOLD
        } else {
            BLUE
        };
        s.line(
            (cx - reach * 0.55, line + 10. * scale),
            (cx + reach * 0.55, line + 10. * scale),
            8. * scale,
            tint,
        )?;
        s.line((cx - reach, line), (cx + reach, line), 4. * scale, WHITE)?;
        Some(())
    }

    fn auto_x(&self, t: f64) -> f64 {
        let i = self.drops.partition_point(|d| d.time <= t);
        let Some(prev) = i.checked_sub(1).map(|j| self.drops[j]) else {
            return self.drops.first().map_or(256., |o| o.x);
        };
        let Some(next) = self.drops.get(i) else {
            return prev.x;
        };
        let start = prev.time.max(next.time - 400.);
        prev.x + (next.x - prev.x) * ((t - start) / (next.time - start)).clamp(0., 1.)
    }
}

#[derive(Clone, Copy)]
struct Drop {
    angle: f32,
    dash: bool,
    index: usize,
    combo: Option<usize>,
    time: f64,
    x: f64,
    size: f32,
    tint: Tint,
}

// Stable placement sequence from the released viewer's catch.ts. Rotation
// uses a separate stream there and must not affect the scoring positions.
struct Placement([u32; 4]);
impl Placement {
    fn next(&mut self) -> f64 {
        let [x, y, z, w] = self.0;
        let t = x ^ (x << 11);
        let value = w ^ (w >> 19) ^ t ^ (t >> 8);
        self.0 = [y, z, w, value];
        f64::from(value & 0x7fff_ffff) / 2147483648.
    }
}

const MAX_DROPS: usize = 400_000;

fn catch_objects(map: &Beatmap) -> Vec<Drop> {
    let mut drops = Vec::with_capacity(map.objects.len().min(MAX_DROPS));
    let mut random = Placement([1337, 842502087, 3579807591, 273326509]);
    let mut rotation = Placement(random.0);
    let mut lengths = Vec::new();
    let mut combo = 0;
    for (index, o) in map.objects.iter().enumerate() {
        combo += usize::from(index != 0 && o.combo);
        let tint = [RED, BLUE, [178, 137, 255], [113, 213, 154]][index % 4];
        let mut add = |time: f64, x: f64, size: f32, tint: Tint| {
            if drops.len() >= MAX_DROPS {
                return None;
            }
            let limit = if size >= 1. {
                std::f64::consts::PI / 9.
            } else {
                std::f64::consts::PI
            };
            drops.push(Drop {
                angle: ((rotation.next() * 2. - 1.) * limit) as f32,
                dash: false,
                index,
                combo: Some(combo),
                time,
                x: x.clamp(0., 512.),
                size,
                tint,
            });
            Some(())
        };
        if matches!(o.kind.as_str(), "spinner" | "hold") {
            let mut step = (o.end - o.time) as f32;
            if step <= 0. || !step.is_finite() {
                continue;
            }
            while step > 100. {
                step *= 0.5;
            }
            let mut t = o.time.trunc() as f32;
            while f64::from(t) <= o.end.trunc() {
                if add(
                    f64::from(t),
                    f64::from((random.next() * 512.) as f32),
                    0.6,
                    GOLD,
                )
                .is_none()
                {
                    break;
                }
                for _ in 0..3 {
                    random.next();
                }
                if t + step <= t {
                    break;
                }
                t += step;
            }
        } else {
            if add(o.time, o.x, 1.1, tint).is_none() {
                break;
            }
            if o.kind == "slider" && stream(o, &mut lengths, &mut random, tint, &mut add).is_none()
            {
                break;
            }
        }
        if drops.len() == MAX_DROPS {
            break;
        }
    }
    drops.sort_by(|a, b| a.time.total_cmp(&b.time));
    fruit::mark_dashes(&mut drops, fruit::half_plate(map));
    drops
}

fn stream(
    o: &HitObject,
    lengths: &mut Vec<f64>,
    random: &mut Placement,
    tint: Tint,
    mut add: impl FnMut(f64, f64, f32, Tint) -> Option<()>,
) -> Option<()> {
    // Compute lengths once per path, not once per tiny droplet.
    lengths.clear();
    let mut total = 0.;
    lengths.push(total);
    for p in o.path.windows(2) {
        total += (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
        lengths.push(total);
    }
    let at = |fraction: f64| {
        if total <= 0. {
            return o.x;
        }
        let distance = fraction.clamp(0., 1.) * total;
        let i = lengths.partition_point(|&d| d < distance);
        if i == 0 {
            return o.path[0].0;
        }
        let a = o.path[i - 1].0;
        a + (o.path[i].0 - a) * (distance - lengths[i - 1]) / (lengths[i] - lengths[i - 1])
    };
    let mut time = o.time;
    let mut progress = 0.;
    let mut advance = |next: f64, position: f64, size: f32| {
        let gap = next.trunc() - time.trunc();
        let mut step = gap;
        while step > 100. {
            step *= 0.5;
        }
        let mut delta = step;
        while delta < gap {
            let x = at(progress + (position - progress) * delta / gap);
            add(
                time + delta,
                x + (random.next() * 40. - 20.).trunc(),
                0.125,
                WHITE,
            )?;
            delta += step;
        }
        time = next;
        progress = position;
        if size > 0. {
            if size < 1. {
                random.next();
            }
            add(next, at(position), size, tint)?;
        }
        Some(())
    };
    let spans = o.spans.max(1);
    let span = (o.end - o.time) / f64::from(spans);
    for i in 0..spans {
        let reverse = i % 2 == 1;
        let start = o.time + f64::from(i) * span;
        for j in 0..o.ticks.len() {
            let pos = o.ticks[if reverse { o.ticks.len() - 1 - j } else { j }];
            advance(
                start + span * if reverse { 1. - pos } else { pos },
                pos,
                0.25,
            )?;
        }
        if i + 1 == spans && span > 0. {
            let last = ((o.time + o.end) * 0.5).max(start + span - 36.);
            let u = (last - start) / span;
            advance(last, if reverse { 1. - u } else { u }, 0.)?;
        }
        advance(start + span, if reverse { 0. } else { 1. }, 1.1)?;
    }
    Some(())
}

#[cfg(test)]
mod skinned_tests;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn chart(mode: u8, objects: &str) -> Beatmap {
        let text = format!(
            "osu file format v14\n[General]\nMode:{mode}\n[Difficulty]\nCircleSize:4\nSliderMultiplier:1.4\nSliderTickRate:1\n[TimingPoints]\n0,500,4,2,1,50,1,0\n1500,250,4,2,1,50,1,0\n[HitObjects]\n{objects}\n"
        );
        osu_replay::beatmap(text.as_bytes()).expect("valid synthetic difficulty")
    }

    fn scene(data: &Modes, map: &Beatmap, time: f64, frames: &[Frame]) -> Vec<Primitive> {
        let mut result = Vec::new();
        data.draw(
            map,
            time,
            frames,
            (640, 480),
            RenderOptions::default(),
            |p| {
                assert!(
                    p.a.0.is_finite()
                        && p.a.1.is_finite()
                        && p.b.0.is_finite()
                        && p.b.1.is_finite()
                );
                assert!(p.outer > 0.);
                result.push(p);
                Some(())
            },
        )
        .expect("scene");
        result
    }

    #[test]
    fn viewer_hold_dims_when_dropped_and_disappears_on_release() {
        use crate::{Judgement, ViewerTiming};
        let map = chart(3, "64,192,1000,128,0,2000:0:0:0:0:");
        let mut data = Modes::new(&map);
        let hit = |time| Some(Judgement { time, hit: true });
        data.timings = vec![ViewerTiming {
            head: hit(980.),
            tail: hit(1960.),
        }];
        let frames = [(980., 1., 0., 0), (1550., 0., 0., 0), (1800., 1., 0., 0)];
        let held = scene(&data, &map, 1100., &frames);
        assert!(held.iter().any(|p| p.a.1 < p.b.1 && p.b.1 == 402.));
        let dropped = scene(&data, &map, 1550., &frames);
        assert!(dropped.iter().any(|p| p.alpha == 117 && p.b.1 > 402.));
        assert!(
            !scene(&data, &map, 1801., &frames)
                .iter()
                .any(|p| p.tint == [37, 58, 83])
        );
        assert_eq!(
            scene(&data, &map, 1960., &frames),
            scene(&data, &map, 2200., &frames)
        );
        assert_eq!(scene(&data, &map, 1100., &frames), held);
        data.hidden = true;
        let late = scene(&data, &map, 1950., &frames);
        assert!(late.iter().any(|p| p.alpha == 0));
    }

    #[test]
    fn mania_holds_integrate_tempo_and_read_last_equal_time_x_mask() {
        let map = chart(3, "64,192,1000,128,0,2000:0:0:0:0:");
        let data = Modes::new(&map);
        assert_eq!(
            data.scroll_at(&map, 2000.) - data.scroll_at(&map, 1000.),
            1500.
        );
        let frames = [(1100., 1., 0., 0), (1100., 2., 0., 1)];
        let auto = scene(&data, &map, 1100., &[]);
        let replay = scene(&data, &map, 1100., &frames);
        let pressed = |p: &&Primitive| p.tint == [37, 58, 83];
        assert_eq!(auto.iter().find(pressed).expect("first lane").a.0, 236.);
        assert_eq!(replay.iter().find(pressed).expect("second lane").a.0, 292.);
        assert!(replay.iter().any(|p| p.a.1 < p.b.1 && p.b.1 == 402.));
        assert!(
            !scene(&data, &map, 1099., &frames)
                .iter()
                .any(|p| p.tint == [37, 58, 83])
        );
        assert_eq!(replay, scene(&data, &map, 1100., &frames));
    }

    #[test]
    fn viewer_mania_scroll_uses_chart_time_for_constant_speed() {
        let map = chart(3, "64,192,2000,1,0");
        let mut renderer = crate::ReplayRenderer::for_viewer(map).expect("mania");
        assert!(renderer.set_viewer_scroll(f64::NAN, false).is_err());
        let mut sample = |units, constant| {
            renderer.set_viewer_scroll(units, constant).expect("scale");
            let notes = scene(&renderer.modes, &renderer.map, 1000., &[(1000., 0., 0., 0)]);
            notes.last().expect("head").a.1
        };
        let variable = sample(0.1, false);
        let fixed = sample(0.1, true);
        assert!((fixed - variable - 50.).abs() < 0.01);
        assert!((fixed - sample(0.2, true) - 100.).abs() < 0.01);
        assert_eq!(sample(0.1, false), variable);
    }

    #[test]
    fn mania_override_moves_notes_and_reset_follows_recorded_speed() {
        let map = chart(3, "64,192,1000,1,0");
        let data = Modes::new(&map);
        let head = |speed, recorded| {
            let frames = [(700., 0., recorded, 0)];
            let mut y = None;
            data.draw(
                &map,
                800.,
                &frames,
                (640, 480),
                RenderOptions::new(1., true, speed),
                |p| {
                    y = Some(p.a.1);
                    Some(())
                },
            )
            .expect("scene");
            y.expect("note")
        };
        assert!(head(12, 5.) < head(0, 5.));
        assert_eq!(head(12, 5.), head(12, 10.));
        assert!(head(0, 10.) < head(0, 5.));
        assert_eq!(head(0, 0.), head(8, 10.));
    }

    #[test]
    fn taiko_keeps_head_tempo_and_separates_rim_and_centre() {
        let map = chart(1, "256,192,1000,1,6\n256,192,1800,1,0");
        let data = Modes::new(&map);
        assert_eq!(data.drum_rates, [2., 4.]);
        let auto = scene(&data, &map, 1000., &[]);
        assert_eq!(auto.iter().filter(|p| p.tint == BLUE).count(), 4);
        let recorded = scene(&data, &map, 1000., &[(999., 0., 0., 1)]);
        assert!(recorded.iter().any(|p| p.tint == RED && p.a.0 < 100.));
        assert!(
            recorded
                .iter()
                .any(|p| p.tint == BLUE && (p.outer - 39.735_577).abs() < 0.001)
        );
    }

    #[test]
    fn catch_expands_repeats_and_tracks_interpolated_dash() {
        let map = chart(2, "64,192,1000,2,0,L|204:192,2,140\n256,192,3000,8,0,3300");
        let data = Modes::new(&map);
        let fruit: Vec<_> = data
            .drops
            .iter()
            .filter(|d| d.size > 1.)
            .map(|d| d.x.round())
            .collect();
        assert_eq!(fruit, [64., 204., 64.]);
        assert!(data.drops.iter().any(|d| d.size == 0.125));
        assert!(data.drops.iter().any(|d| d.tint == GOLD));
        let frames = [(900., 100., 0., 1), (1100., 200., 0., 0)];
        let replay = scene(&data, &map, 1000., &frames);
        let plate = replay.last().expect("plate");
        assert!(((plate.a.0 + plate.b.0) * 0.5 - 214.).abs() < 0.01);
        assert_eq!(replay[replay.len() - 2].tint, GOLD);
        assert_eq!(data.auto_x(1000.), 64.);
    }

    #[test]
    fn bounded_output_and_failed_sink() {
        let mut map = chart(1, "256,192,1000,1,0");
        map.objects.resize(VISIBLE * 2, map.objects[0].clone());
        let data = Modes::new(&map);
        assert!(scene(&data, &map, 980., &[]).len() <= 4 * VISIBLE + 24);
        assert!(
            data.draw(
                &map,
                980.,
                &[],
                (640, 480),
                RenderOptions::default(),
                |_| None
            )
            .is_none()
        );
        assert!(
            data.draw(
                &map,
                f64::NAN,
                &[],
                (640, 480),
                RenderOptions::default(),
                |_| panic!()
            )
            .is_none()
        );
    }

    #[test]
    fn software_draws_all_three_modes() {
        for mode in 1..=3 {
            let map = chart(mode, "256,192,1000,1,0");
            let data = Modes::new(&map);
            let mut pixmap = tiny_skia::Pixmap::new(160, 120).expect("small render target");
            assert!(data.raster(
                &map,
                950.,
                &[],
                RenderOptions::default(),
                &mut pixmap.as_mut()
            ));
            assert!(pixmap.data().iter().any(|&v| v != 0));
        }
    }
}
