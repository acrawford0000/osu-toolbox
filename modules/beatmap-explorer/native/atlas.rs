//! Decode the score-engine snapshot once. Filters mask positions in the full population.
use serde::Deserialize;
use std::collections::BTreeMap;
use tiny_skia::{Paint, PathBuilder, Pixmap, Transform};

#[derive(Default, Deserialize)]
pub(super) struct Atlas {
    pub token: String,
    tags: Vec<Vec<String>>,
    #[serde(skip)]
    pub points: Vec<Point>,
    #[serde(skip)]
    regions: Vec<String>,
    #[serde(skip)]
    bounds: Vec<[f32; 4]>,
}

pub(super) struct Point {
    pub id: String,
    mode: u8,
    origin: u8,
    region: usize,
    tags: usize,
    pub x: f32,
    pub y: f32,
}

impl Atlas {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() {
            return Some(Self::default());
        }
        let (len, data) = bytes.split_first_chunk::<4>()?;
        let (head, tail) = data.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        let mut atlas: Self = serde_json::from_slice(head).ok()?;
        if tail.len() % 20 != 0 {
            return None;
        }
        for row in tail.as_chunks::<20>().0 {
            let tags = u16::from_le_bytes([row[18], row[19]]) as usize;
            atlas.tags.get(tags)?;
            atlas.points.push(Point {
                id: format!("{:032x}", u128::from_be_bytes(row.first_chunk().copied()?)),
                mode: row[16],
                origin: row[17],
                region: 0,
                tags,
                x: 0.,
                y: 0.,
            });
        }
        Some(atlas)
    }

    pub fn choices(&self) -> Vec<String> {
        let mut labels: Vec<_> = self.tags.iter().flatten().cloned().collect();
        labels.sort();
        labels.dedup();
        let mut result = vec!["All gameplay tags".into(), "Untagged".into()];
        result.extend(labels);
        result
    }

    fn labels(&self, p: &Point, estimates: bool) -> &[String] {
        if !estimates && p.origin == 2 {
            &[]
        } else {
            &self.tags[p.tags]
        }
    }

    pub fn describe(&self, p: &Point, estimates: bool) -> String {
        let labels = self.labels(p, estimates);
        if labels.is_empty() {
            return "Untagged".into();
        }
        let origin = if p.origin == 1 {
            "Community"
        } else {
            "Estimated"
        };
        format!("{origin} · {}", labels.join(", "))
    }

    // Allocate rectangular territories in mode/tag order. A golden-angle spiral
    // avoids aligned rows within a territory and preserves catalog ordering.
    pub fn layout(&mut self, estimates: bool) {
        let mut regions = BTreeMap::new();
        for (i, p) in self.points.iter().enumerate() {
            let key = (p.mode, self.labels(p, estimates).first());
            regions.entry(key).or_insert_with(Vec::new).push(i);
        }
        let names = regions
            .keys()
            .map(|(mode, tag)| {
                let mode = match mode {
                    0 => "osu!standard",
                    1 => "osu!taiko",
                    2 => "osu!catch",
                    3 => "osu!mania",
                    _ => "Unknown",
                };
                let name = tag.map_or("Untagged", |s| s.rsplit('/').next().unwrap_or(s).trim());
                format!("{mode} / {name}")
            })
            .collect();
        let groups = regions.into_values().collect::<Vec<_>>();
        self.regions = names;
        for (region, group) in groups.iter().enumerate() {
            for &i in group {
                self.points[i].region = region;
            }
        }
        self.bounds = vec![[0.; 4]; groups.len()];
        place(
            &mut self.points,
            &groups,
            &mut self.bounds,
            [0.045, 0.075, 0.91, 0.85],
        );
    }

    pub fn matching(
        &self,
        masks: &[u8],
        search: &str,
        mode: usize,
        tag: usize,
        name: &str,
        estimates: bool,
    ) -> Vec<usize> {
        let words: Vec<_> = search.split_whitespace().map(str::to_lowercase).collect();
        if words.len() > 31 {
            return vec![];
        }
        let mut matches = Vec::new();
        for (i, p) in self.points.iter().enumerate() {
            let labels = self.labels(p, estimates);
            if mode != 0 && mode != usize::from(p.mode) + 1
                || tag == 1 && !labels.is_empty()
                || tag > 1 && !labels.iter().any(|s| s == name)
            {
                continue;
            }
            if !masks.is_empty() {
                let Some(mask) = masks.get(i * 4..).and_then(|s| s.first_chunk::<4>()) else {
                    continue;
                };
                let mask = u32::from_le_bytes(*mask);
                if mask >> 31 == 0
                    || words.iter().enumerate().any(|(b, w)| {
                        mask & (1 << b) == 0 && !labels.iter().any(|s| s.to_lowercase().contains(w))
                    })
                {
                    continue;
                }
            }
            matches.push(i);
        }
        matches
    }

    pub fn regions(&self, matches: &[usize]) -> Vec<(String, f32, f32, i32)> {
        let mut sums = vec![(0_f32, 0_f32, 0_i32); self.regions.len()];
        for &i in matches {
            let p = &self.points[i];
            let (x, y, count) = &mut sums[p.region];
            *x += p.x;
            *y += p.y;
            *count += 1;
        }
        let mut result = Vec::new();
        for (name, (x, y, n)) in self.regions.iter().zip(sums) {
            if n > 0 {
                result.push((name.clone(), x / n as f32, y / n as f32, n));
            }
        }
        result.sort_by_key(|r| std::cmp::Reverse(r.3));
        result
    }

    pub fn draw(&self, matches: &[usize]) -> Option<Vec<u8>> {
        let mut canvas = Pixmap::new(1440, 800)?;
        let mut paint = Paint::default();
        let radius = (205. / (self.points.len() as f32).sqrt()).clamp(1.2, 7.);
        let colors = [
            (105, 168, 255),
            (165, 134, 255),
            (69, 205, 222),
            (95, 137, 251),
            (105, 195, 255),
            (149, 154, 247),
        ];
        // Draw the complete geography once per mask. Selection is a separate Slint overlay.
        for (region, &[x, y, w, h]) in self.bounds.iter().enumerate() {
            let (cx, cy) = ((x + w * 0.5) * 1440., (y + h * 0.5) * 800.);
            let (r, g, b) = colors[region % colors.len()];
            let mut coast = PathBuilder::new();
            let size = 0.5;
            for step in 0..144 {
                let angle = step as f32 * std::f32::consts::TAU / 144.;
                let shift = region as f32;
                let scale = size
                    * (1.
                        + 0.08 * (angle * 7. + shift).sin()
                        + 0.05 * (angle * 13.).cos()
                        + 0.03 * (angle * 41. + shift).sin());
                let x = cx + scale * angle.cos() * w * 1440.;
                let y = cy + scale * angle.sin() * h * 800.;
                if step == 0 {
                    coast.move_to(x, y);
                } else {
                    coast.line_to(x, y);
                }
            }
            coast.close();
            paint.set_color_rgba8(r / 3, g / 3, b / 2, 175);
            canvas.fill_path(
                &coast.finish()?,
                &paint,
                tiny_skia::FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        for &i in matches {
            let p = &self.points[i];
            let (r, g, b) = colors[p.region % colors.len()];
            let x = p.x * 1440.;
            let y = p.y * 800.;
            if radius < 2. {
                // Dense atlases avoid hundreds of thousands of tiny path allocations.
                let offset = (y as usize * 1440 + x as usize) * 4;
                for delta in [0, 4, 5760, 5764] {
                    canvas
                        .data_mut()
                        .get_mut(offset + delta..offset + delta + 4)?
                        .copy_from_slice(&[r, g, b, 255]);
                }
            } else {
                paint.set_color_rgba8(r, g, b, 235);
                let path = PathBuilder::from_circle(x, y, radius)?;
                canvas.fill_path(
                    &path,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        Some(canvas.take())
    }
}

fn place(points: &mut [Point], groups: &[Vec<usize>], bounds: &mut [[f32; 4]], area: [f32; 4]) {
    let [x, y, w, h] = area;
    if groups.is_empty() {
        return;
    }
    if let [group] = groups {
        bounds[points[group[0]].region] = area;
        for (n, &id) in group.iter().enumerate() {
            let a = n as f32 * 2.399_963;
            let r = 0.46 * (n as f32 / group.len() as f32).sqrt();
            points[id].x = x + w * (0.5 + r * a.cos());
            points[id].y = y + h * (0.5 + r * a.sin());
        }
        return;
    }
    let total: usize = groups.iter().map(Vec::len).sum();
    let mut count = 0;
    let mut mid = 0;
    while mid < groups.len() - 1 && count * 2 < total {
        count += groups[mid].len();
        mid += 1;
    }
    let ratio = count as f32 / total as f32;
    let (left, right) = groups.split_at(mid);
    if w * 1.8 > h {
        place(points, left, bounds, [x, y, w * ratio, h]);
        place(
            points,
            right,
            bounds,
            [x + w * ratio, y, w * (1. - ratio), h],
        );
    } else {
        place(points, left, bounds, [x, y, w, h * ratio]);
        place(
            points,
            right,
            bounds,
            [x, y + h * ratio, w, h * (1. - ratio)],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_keeps_exact_ids_and_respects_estimates() -> Result<(), &'static str> {
        let head = br#"{"token":"test","tags":[["Flow"]]}"#;
        let mut data = (head.len() as u32).to_le_bytes().to_vec();
        data.extend(head);
        data.extend([1; 16]);
        data.extend([0, 2, 0, 0]);
        let mut atlas = Atlas::decode(&data).ok_or("decode")?;
        atlas.layout(true);
        assert_eq!(atlas.points[0].id, "01".repeat(16));
        assert_eq!(atlas.regions(&[0])[0].0, "osu!standard / Flow");
        assert!(atlas.regions(&[]).is_empty());
        let mask = (1u32 << 31).to_le_bytes();
        assert_eq!(atlas.matching(&mask, "flow", 1, 0, "", true), vec![0]);
        assert!(atlas.matching(&mask, "flow", 1, 0, "", false).is_empty());
        assert_eq!(atlas.matching(&[], "", 1, 1, "", false), vec![0]);
        assert!(Atlas::decode(&data[..data.len() - 1]).is_none());
        Ok(())
    }
}
