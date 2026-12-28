use super::*;

impl Scene<'_> {
    pub(super) fn fruit(&mut self, o: &Drop, (x, y): Pixel, r: f32, alpha: u8) -> Option<()> {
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
        let colors = &self.art.colors;
        let tint = if o.size == 0.6 {
            [255, 218, 104]
        } else {
            colors
                .get(o.combo % colors.len().max(1))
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
                if o.size == 0.125 || colors.is_empty() {
                    o.tint
                } else {
                    tint
                },
            )?;
            if o.size >= 1. {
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
        for d in self.drops[..end].iter().rev().take(24) {
            let pos = if s.frames.is_empty() {
                Some(d.x)
            } else {
                recorded(s.frames, d.time).map(|p| p.0.clamp(0., 512.))
            };
            let hit = pos.is_some_and(|v| (v - d.x).abs() <= f64::from(half * 0.8));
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
            if hit && d.size >= 0.6 && age < 650. && placed < 5 {
                let dx = (d.x - pos.unwrap_or(d.x)) as f32;
                s.fruit(
                    d,
                    (x + dx * scale, line - (10. + 6. * placed as f32) * scale),
                    0.5 * r * scale,
                    (510. * (1. - age / 650.)) as u8,
                )?;
                placed += 1;
            }
        }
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
