use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Note {
    pub(super) x: f32,
    pub(super) tail: f32,
    pub(super) r: f32,
    pub(super) sound: u8,
    pub(super) long: bool,
    pub(super) spin: bool,
    pub(super) alpha: u8,
}

impl Scene<'_> {
    pub(super) fn drum_lane(&mut self, u: f32, y: f32, target: f32, speed: f64) -> Option<()> {
        let h = 200. * u;
        let center = (self.w / 2., y);
        if let Some(img) = self.art.get("taiko-bar-right", self.time) {
            self.sprite(img, center, (self.w, h), PLAIN, 255)?;
        } else {
            self.line((0., y), (self.w, y), h / 2., DARK)?;
            for edge in [y - h / 2., y + h / 2.] {
                self.line((0., edge), (self.w, edge), u, EDGE)?;
            }
        }
        let points = &self.map.timing;
        if let Some(point) = points.get(
            points
                .partition_point(|p| p.time <= self.time)
                .saturating_sub(1),
        ) {
            if point.kiai
                && let Some(img) = self.art.get("taiko-bar-right-glow", self.time)
            {
                self.sprite(img, center, (self.w, h), PLAIN, 255)?;
            }
            let period = point.beat_length * f64::from(point.meter);
            if period > 0. {
                let barline = self.art.get("taiko-barline", self.time);
                let next = ((self.time - point.tempo_start) / period)
                    .ceil()
                    .max(if point.omit_first_bar_line { 1. } else { 0. });
                for i in 0..32 {
                    let t = point.tempo_start + (next + f64::from(i)) * period;
                    let p = &points[points.partition_point(|p| p.time <= t).saturating_sub(1)];
                    let x = target
                        + ((t - self.time) * speed * 1000. * p.velocity / p.beat_length) as f32;
                    if x <= self.w {
                        if let Some(img) = barline {
                            self.sprite(img, (x, y), (2. * u, h), PLAIN, 255)?;
                        } else {
                            let r = (1.5 * u).max(1.) * 0.5;
                            let half = h * 0.5 - 12. * u;
                            let previous = self.line_alpha;
                            self.line_alpha = 140;
                            self.line((x + r, y - half), (x + r, y + half), r, WHITE)?;
                            self.line_alpha = previous;
                        }
                    }
                }
            }
        }
        if let Some(img) = self.art.get("taikobigcircle", 0.) {
            self.sprite(img, (target, y), img.scaled(0.8 * u), PLAIN, 56)?;
        }
        if let Some(img) = self.art.get("approachcircle", 0.) {
            self.sprite(img, (target, y), img.scaled(0.83 * u), PLAIN, 120)?;
        } else {
            self.ring((target, y), h * 0.32, 3. * u, WHITE)?;
            self.ring((target, y), h * 0.235, 2. * u, EDGE)?;
        }
        Some(())
    }

    pub(super) fn drum_note(&mut self, note: Note, y: f32, pulse: bool) -> Option<()> {
        let Note {
            x,
            tail,
            r,
            sound,
            long,
            spin,
            alpha,
        } = note;
        self.line_alpha = alpha;
        if long && !spin && tail > x {
            if let Some(img) = self.art.get("taiko-roll-middle", 0.) {
                self.sprite(
                    img,
                    ((tail + x) / 2., y),
                    (tail - x, 1.34 * r),
                    PLAIN,
                    alpha,
                )?;
            } else {
                self.line((x, y), (tail, y), r * 0.64, [213, 175, 67])?;
            }
        }
        let strong = sound & 4 != 0;
        let rim = sound & 10 != 0;
        let base = if spin {
            self.art.get("spinner-circle", 0.)
        } else {
            strong
                .then(|| self.art.get("taikobigcircle", 0.))
                .flatten()
                .or_else(|| self.art.get("taikohitcircle", 0.))
        };
        let face = |name: &str| {
            let clip = self.art.clips.get(name)?;
            clip.frames
                .get(usize::from(pulse))
                .or_else(|| clip.frames.first())
                .copied()
        };
        let overlay = strong
            .then(|| face("taikobigcircleoverlay"))
            .flatten()
            .or_else(|| face("taikohitcircleoverlay"));
        let size = (2. * r, 2. * r);
        if let Some(img) = base {
            let tint = if long {
                [255, 191, 79]
            } else if rim {
                [67, 142, 172]
            } else {
                [235, 69, 44]
            };
            self.sprite(img, (x, y), size, tint, alpha)?;
        } else {
            self.disc((x, y), r, WHITE)?;
            self.disc(
                (x, y),
                r * 0.87,
                if long {
                    GOLD
                } else if rim {
                    BLUE
                } else {
                    RED
                },
            )?;
            if overlay.is_none() {
                for d in [-1., 1.] {
                    self.disc((x + d * r * 0.3, y - r * 0.12), r * 0.09, DARK)?;
                }
            }
        }
        if let Some(img) = overlay {
            self.sprite(img, (x, y), size, PLAIN, alpha)?;
        }
        self.line_alpha = 255;
        Some(())
    }

    pub(super) fn strikes(&mut self, keys: u32, u: f32, y: f32) -> Option<()> {
        let mut seen = 0;
        let end = self.frames.partition_point(|f| f.0 <= self.time);
        for i in (end.saturating_sub(256)..end).rev() {
            let age = self.time - self.frames[i].0;
            if age >= 150. || seen == 15 {
                break;
            }
            let previous = i.checked_sub(1).map_or(0, |j| self.frames[j].3);
            let pressed = self.frames[i].3 & !previous & !seen;
            seen |= pressed & 15;
            let alpha =
                (255. * (1. - (1. - (age / 80.).min(1.)).powi(3)).min((150. - age) / 50.)) as u8;
            self.strike_layer(pressed, u, y, alpha)?;
        }
        if self.frames.is_empty() {
            self.strike_layer(keys, u, y, 255)?;
        }
        Some(())
    }

    fn strike_layer(&mut self, keys: u32, u: f32, y: f32, alpha: u8) -> Option<()> {
        for i in 0..4 {
            if keys & (1 << i) == 0 {
                continue;
            }
            let right = i >= 2;
            let rim = i % 2 != 0;
            let name = if rim {
                "taiko-drum-outer"
            } else {
                "taiko-drum-inner"
            };
            if let Some(img) = self.art.get(name, 0.) {
                let (w, h) = img.scaled(u);
                let left = if right { 89.6 * u } else { 0. };
                self.sprite(
                    img,
                    (left + w / 2., y - 100. * u + h / 2.),
                    (if right != rim { -w } else { w }, h),
                    PLAIN,
                    alpha,
                )?;
            } else {
                self.disc(
                    (if right { 116. * u } else { 64. * u }, y),
                    20. * u,
                    if rim { BLUE } else { RED },
                )?;
            }
        }
        Some(())
    }
}
