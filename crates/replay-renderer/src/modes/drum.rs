use super::*;
mod timeline;
pub(super) use timeline::Timeline;

impl Modes {
    pub(super) fn taiko(&self, s: &mut Scene<'_>) -> Option<()> {
        let map = s.map;
        let aspect = s.w / s.h;
        let unit = (s.h / 768. * aspect / aspect.clamp(1.25, 16. / 9.)).min(s.h / 600.);
        let height = 200. * unit;
        let y = s.h * 135. / 480. + height * 0.5;
        let target = 256. * unit;
        let span = (s.w / s.h).clamp(1.25, 16. / 9.) * 480. - 160.;
        let speed = f64::from((s.w - target) * 0.14 / span) * map.slider_multiplier;
        let auto = !s.viewer && s.frames.is_empty();
        let auto_count = auto.then(|| self.drum.auto_count(map, s.time));
        let hits = self.drum.hits(map, &s.reactions.grades, s.time, auto_count);
        let combo = if s.viewer {
            self.viewer_drum_combo
        } else if let Some(count) = auto_count {
            u32::try_from(count).unwrap_or(u32::MAX)
        } else {
            s.reactions
                .mode_hud
                .as_ref()
                .map_or(0, |hud| hud.combo_at(s.time))
        };
        // The viewer paints its skinned lane and grade behind this transparent note layer.
        if !s.viewer {
            s.drum_lane(&self.drum, unit, y, target, speed)?;
            if let Some((at, _, grade)) = hits.clone().next_back()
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
        let results = self.outcomes(s.options.recording);
        let range = f64::from(s.w - target + height * 0.5) / speed;
        for i in self.drum.candidates(map, s.time, range) {
            let o = &map.objects[i];
            if results
                .get(i)
                .and_then(|t| t.head)
                .is_some_and(|j| j.time <= s.time)
            {
                continue;
            }
            let long = matches!(o.kind.as_str(), "slider" | "spinner");
            if auto && o.time <= s.time {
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
            let v = self.drum.rate(i);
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
                pulse: self.drum.pulse(map, i, s.time, combo),
                alpha: (opacity * 255.).round() as u8,
            };
            count += 1;
            if count == VISIBLE {
                break;
            }
        }
        for &note in notes[..count].iter().rev() {
            s.drum_note(note, y)?;
        }
        // The viewer draws the drum with its legacy skin offsets and strike history.
        if s.viewer {
            return Some(());
        }
        s.drum_reactions(target, y, height, hits)?;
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
}

#[derive(Clone, Copy, Default)]
pub(super) struct Note {
    pub(super) x: f32,
    pub(super) tail: f32,
    pub(super) r: f32,
    pub(super) sound: u8,
    pub(super) long: bool,
    pub(super) spin: bool,
    pub(super) pulse: bool,
    pub(super) alpha: u8,
}

impl Scene<'_> {
    pub(super) fn drum_lane(
        &mut self,
        timeline: &Timeline,
        u: f32,
        y: f32,
        target: f32,
        speed: f64,
    ) -> Option<()> {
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
            let barline = self.art.get("taiko-barline", self.time);
            for (t, rate) in timeline.bars(self.map, self.time) {
                let x = target + ((t - self.time) * speed * rate) as f32;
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

    pub(super) fn drum_note(&mut self, note: Note, y: f32) -> Option<()> {
        let Note {
            x,
            tail,
            r,
            sound,
            long,
            spin,
            pulse,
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
