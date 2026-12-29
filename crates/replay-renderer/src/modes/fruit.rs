use super::*;
use crate::live_hud::LiveHud;

// A rounded lazer timestamp may straddle a plate edge. Use estimated
// microseconds only around constrained samples, preserving raw playback X.
fn contact_x(frames: &[Frame], offsets: &[i16], t: f64, lazer: bool) -> Option<f64> {
    let n = frames.partition_point(|f| f.0 <= t);
    let &(time, ..) = frames.get(n.checked_sub(1)?)?;
    if t > frames.last()?.0 {
        return None;
    }
    if !lazer {
        let sample = if t + 0.5 <= frames.last()?.0 {
            t + 0.5
        } else {
            t
        };
        return recorded(frames, sample).map(|p| p.0);
    }
    let next = frames.get(n);
    if offsets.len() == frames.len()
        && (offsets[n - 1] != 0 || offsets.get(n).is_some_and(|&v| v != 0))
    {
        let at = |i: usize| frames[i].0 + f64::from(offsets[i]) / 1000.;
        let target = t + 0.25;
        let (mut lo, mut hi) = (0, frames.len());
        while lo < hi {
            let i = lo + (hi - lo) / 2;
            if at(i) <= target {
                lo = i + 1;
            } else {
                hi = i;
            }
        }
        if lo > 0 && lo < frames.len() && at(lo) > at(lo - 1) {
            let left = f64::from(frames[lo - 1].1);
            return Some(
                left + (f64::from(frames[lo].1) - left)
                    * ((target - at(lo - 1)) / (at(lo) - at(lo - 1))),
            );
        }
    }
    if time != t
        && let Some(f) = next
        && f.0 - t <= 1.
    {
        return Some(f64::from(f.1));
    }
    recorded(frames, t).map(|p| p.0)
}

pub(super) fn half_plate(map: &Beatmap) -> f64 {
    106.75 * (54.4 - 4.48 * map.cs.clamp(0., 10.)) / 64.
}

impl feedback::Track {
    pub(super) fn catch_input(
        &mut self,
        map: &Beatmap,
        drops: &[Drop],
        frames: &[Frame],
        offsets: &[i16],
    ) {
        let half = 0.8 * half_plate(map);
        let lazer = self.lazer;
        let last = frames[frames.len() - 1].0;
        self.contacts = drops
            .iter()
            .map(|o| {
                contact_x(frames, offsets, o.time, lazer)
                    .is_some_and(|x| (x.clamp(0., 512.) - o.x).abs() <= half)
            })
            .collect();
        if drops.len() > crate::judgments::MAX_EVENTS {
            return;
        }
        let results = drops
            .iter()
            .zip(&self.contacts)
            .filter(|(d, _)| d.time >= frames[0].0 && d.time <= last && d.size != 0.6)
            .map(|(d, &hit)| (d.time, hit, d.size == 0.125));
        self.mode_hud = Some(LiveHud::catch_events(
            map.objects.first().map_or(0., |o| o.time),
            lazer,
            frames,
            results,
        ));
    }
}

impl Drop {
    pub(super) fn tilt(&self, time: f64) -> f32 {
        if self.size >= 1. {
            self.angle
        } else {
            self.angle + (time - self.time) as f32 * std::f32::consts::PI / 720.
        }
    }
}

pub(super) fn mark_dashes(drops: &mut [Drop], half: f64) {
    let mut previous: Option<usize> = None;
    let mut excess = half;
    let mut direction = 0;
    for i in 0..drops.len() {
        let next = drops[i];
        if next.size < 1. && next.size != 0.25 {
            continue;
        }
        if let Some(j) = previous {
            let current = &mut drops[j];
            let next_direction = if next.x > current.x { 1 } else { -1 };
            let gap = next.time.trunc() - current.time.trunc() - 1000. / 240.;
            let margin = gap - (next.x - current.x).abs()
                + if direction == next_direction {
                    excess
                } else {
                    half
                };
            current.dash = margin < 0.;
            direction = next_direction;
            excess = if current.dash {
                half
            } else {
                margin.clamp(0., half)
            };
        }
        previous = Some(i);
    }
}

impl Scene<'_> {
    pub(super) fn fruit(
        &mut self,
        o: &Drop,
        (x, y): Pixel,
        r: f32,
        alpha: u8,
        dash: Option<([u8; 4], f32)>,
    ) -> Option<()> {
        let (name, overlay) = if o.size < 0.5 {
            ("fruit-drop", "fruit-drop-overlay")
        } else if o.size < 1. {
            ("fruit-bananas", "fruit-bananas-overlay")
        } else {
            [
                ("fruit-pear", "fruit-pear-overlay"),
                ("fruit-grapes", "fruit-grapes-overlay"),
                ("fruit-apple", "fruit-apple-overlay"),
                ("fruit-orange", "fruit-orange-overlay"),
            ][o.index % 4]
        };
        let scale = r / 64.
            * if o.size < 0.2 {
                0.4
            } else if o.size < 0.5 {
                0.8
            } else {
                1.
            };
        let size = |img: Image| (img.w.min(160.) * scale, img.h.min(160.) * scale);
        if let Some((edge, u)) = dash {
            let half = self
                .art
                .get(name, 0.)
                .map_or(r * o.size, |img| size(img).0 * 0.5);
            let [red, green, blue, a] = edge;
            self.line_alpha = ((u16::from(alpha) * u16::from(a) + 127) / 255) as u8;
            self.ring((x, y), half + 3.5 * u, 3. * u, [red, green, blue])?;
            self.line_alpha = alpha;
        }
        let colors = &self.art.colors;
        let tint = if o.size == 0.6 {
            [255, 218, 104]
        } else {
            o.combo
                .and_then(|i| colors.get(i % colors.len().max(1)))
                .copied()
                .unwrap_or(o.tint)
        };
        if let Some(img) = self.art.get(name, 0.) {
            self.sprite(img, (x, y), size(img), tint, alpha)?;
        } else {
            let radius = r * o.size;
            self.disc(
                (x, y),
                radius,
                if o.combo.is_none() && o.size == 0.125 {
                    [242, 248, 255]
                } else if o.size == 0.125 || colors.is_empty() {
                    o.tint
                } else {
                    tint
                },
            )?;
            if o.combo.is_none() {
                if o.size != 0.125 {
                    self.ring((x, y), radius, radius * 0.1, [242, 248, 255])?;
                }
            } else if o.size >= 1. {
                self.disc((x - radius * 0.28, y - radius * 0.3), radius * 0.17, WHITE)?;
                self.line(
                    (x, y - radius * 0.86),
                    (x + radius * 0.4, y - radius * 1.1),
                    radius * 0.14,
                    [136, 222, 134],
                )?;
            }
        }
        if let Some(img) = self.art.get(overlay, 0.) {
            self.sprite(img, (x, y), size(img), PLAIN, alpha)?;
        }
        Some(())
    }
}

impl Modes {
    pub(super) fn catcher(
        &self,
        s: &mut Scene<'_>,
        scale: f32,
        line: f32,
        r: f32,
        half: f32,
        x: f32,
    ) -> Option<bool> {
        if s.art.clips.is_empty() {
            return Some(false);
        }
        let mut state = None;
        let mut placed = 0;
        let end = self.drops.partition_point(|d| d.time <= s.time);
        let linger = if s.reactions.lazer { 120. } else { 650. };
        for (index, d) in self.drops[..end].iter().enumerate().rev().take(24) {
            let pos = if s.frames.is_empty() {
                Some(d.x)
            } else {
                recorded(s.frames, d.time).map(|p| p.0.clamp(0., 512.))
            };
            let hit =
                s.reactions.contacts.get(index).copied().unwrap_or_else(|| {
                    pos.is_some_and(|v| (v - d.x).abs() <= f64::from(half * 0.8))
                });
            if state.is_none() && (hit || d.size != 0.6) {
                let n = s.map.timing.partition_point(|p| p.time <= d.time);
                let kiai = n > 0 && s.map.timing[n - 1].kiai;
                state = Some((
                    if !hit {
                        "fruit-catcher-fail"
                    } else if kiai {
                        "fruit-catcher-kiai"
                    } else {
                        "fruit-catcher-idle"
                    },
                    d.time,
                ));
            }
            if !hit && (d.size >= 1. || d.size == 0.25) {
                break;
            }
            let age = s.time - d.time;
            if hit && d.size >= 0.6 && age < linger && placed < 5 {
                s.rotation = d.tilt(s.time);
                let dx = (d.x - pos.unwrap_or(d.x)) as f32;
                s.fruit(
                    d,
                    (x + dx * scale, line - (10. + 6. * placed as f32) * scale),
                    0.5 * r * scale,
                    (510. * (1. - age / linger)) as u8,
                    None,
                )?;
                placed += 1;
            }
        }
        s.rotation = 0.;
        let (name, start) = state.unwrap_or(("fruit-catcher-idle", 0.));
        let Some(img) = [name, "fruit-catcher-idle", "fruit-ryuuta"]
            .into_iter()
            .find_map(|key| s.art.get(key, s.time - start))
        else {
            return Some(false);
        };
        let factor = 0.35 * r * scale / 32.;
        let mut size = img.scaled(factor);
        if let Some(before) = recorded(s.frames, s.time - 25.)
            && s.w / 2. + (before.0.clamp(0., 512.) as f32 - 256.) * scale > x
        {
            size.0 = -size.0;
        }
        let y = line + size.1 / 2. - 16. * factor;
        if s.options.trails && s.input().is_some_and(|f| f.3 == 1) {
            for i in (1..=6).rev() {
                let age = i * 20;
                let t = s.time - f64::from(age);
                let n = s.frames.partition_point(|f| f.0 <= t);
                if n > 0
                    && s.frames[n - 1].3 == 1
                    && let Some(p) = recorded(s.frames, t)
                {
                    let prev = s.w / 2. + (p.0.clamp(0., 512.) as f32 - 256.) * scale;
                    if (prev - x).abs() >= 2. * scale {
                        s.sprite(img, (prev, y), size, PLAIN, ((140 - age) * 255 / 320) as u8)?;
                    }
                }
            }
        }
        s.sprite(img, (x, y), size, PLAIN, 255)?;
        Some(true)
    }
}

/// One precomputed viewer drop, in replay time and logical playfield coordinates.
pub struct ViewerFruit {
    time: f64,
    x: f64,
    index: usize,
    kind: FruitKind,
    angle: f32,
    caught: bool,
    dash: bool,
    color: u32,
}

impl TryFrom<[f64; 8]> for ViewerFruit {
    type Error = &'static str;

    fn try_from(
        [time, x, index, kind, angle, contact, dash, color]: [f64; 8],
    ) -> Result<Self, Self::Error> {
        if !time.is_finite()
            || !(0.0..=512.).contains(&x)
            || !(0.0..100_000.).contains(&index)
            || index.fract() != 0.
            || !(-std::f64::consts::PI..=std::f64::consts::PI).contains(&angle)
            || !matches!(contact, 0. | 1.)
            || !matches!(dash, 0. | 1.)
            || !(0.0..=16777215.).contains(&color)
            || color.fract() != 0.
        {
            return Err("Invalid viewer drop");
        }
        let kind = match kind {
            0. => FruitKind::Fruit,
            1. => FruitKind::Droplet,
            2. => FruitKind::Tiny,
            3. => FruitKind::Banana,
            _ => return Err("Invalid fruit kind"),
        };
        Ok(Self {
            time,
            x,
            index: index as usize,
            kind,
            angle: angle as f32,
            caught: contact == 1.,
            dash: dash == 1.,
            color: color as u32,
        })
    }
}

enum FruitKind {
    Fruit,
    Droplet,
    Tiny,
    Banana,
}

pub(super) struct CatchField {
    objects: Vec<ViewerFruit>,
    radius: f32,
    preempt: f64,
    edge: [u8; 4],
}

fn rgb(color: u32) -> Tint {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

impl crate::ReplayRenderer {
    /// Use the viewer's converted fruit stream, including modded geometry and plate contacts.
    ///
    /// # Errors
    /// Rejects invalid, unordered or oversized streams and incompatible chart geometry.
    pub fn set_viewer_catch(
        &mut self,
        objects: Vec<ViewerFruit>,
        radius: f32,
        preempt: f64,
        edge: u32,
    ) -> Result<(), &'static str> {
        if self.map.mode != 2
            || objects.len() > MAX_DROPS
            || !(1.0..=64.).contains(&radius)
            || !(1.0..=3000.).contains(&preempt)
            || !objects.is_sorted_by(|a, b| a.time <= b.time)
            || objects.iter().any(|o| o.index >= self.map.objects.len())
        {
            return Err("Invalid catch field");
        }
        self.modes.drops = Vec::new();
        self.modes.viewer_catch = Some(CatchField {
            objects,
            radius,
            preempt,
            edge: edge.to_be_bytes(),
        });
        Ok(())
    }
}

impl CatchField {
    pub(super) fn draw(&self, s: &mut Scene<'_>, hidden: bool) -> Option<()> {
        let scale = (s.w / 640.).min(s.h / 480.);
        let r = self.radius * scale;
        let first = self.objects.partition_point(|o| o.time < s.time - 250.);
        for o in self.objects[first..].iter().take(VISIBLE) {
            if o.time >= s.time + self.preempt {
                break;
            }
            if o.caught && o.time <= s.time {
                continue;
            }
            let dt = o.time - s.time;
            let remaining = dt / self.preempt;
            let mut opacity = (1. + dt / 250.).clamp(0., 1.);
            if hidden {
                opacity *= ((remaining - 0.44) / 0.16).clamp(0., 1.);
            }
            if opacity <= 0. {
                continue;
            }
            let alpha = (255. * opacity).round() as u8;
            let pos = (
                s.w * 0.5 + (o.x as f32 - 256.) * scale,
                s.h * (0.86 - remaining as f32 * 440. / 480.),
            );
            let size = match o.kind {
                FruitKind::Fruit => 1.1,
                FruitKind::Droplet => 0.25,
                FruitKind::Tiny => 0.125,
                FruitKind::Banana => 0.6,
            };
            let drop = Drop {
                index: o.index,
                combo: None,
                time: o.time,
                x: o.x,
                size,
                tint: rgb(o.color),
                angle: o.angle,
                dash: o.dash,
            };
            s.line_alpha = alpha;
            s.rotation = drop.tilt(s.time);
            s.fruit(&drop, pos, r, alpha, o.dash.then_some((self.edge, scale)))?;
        }
        Some(())
    }
}
