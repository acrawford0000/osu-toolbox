//! Worker-owned Score Map. Play indices always refer to the full history,
//! including while a search hides most of its points. No Slint handles cross
//! threads. The host creates its Image only once a frame is current.

mod layout;
mod paint;

use super::Play;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{collections::HashMap, sync::Arc};

const WIDTH: f32 = 1100.;
const HEIGHT: f32 = 620.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            x: WIDTH / 2.,
            y: HEIGHT / 2.,
            zoom: 1.,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    group: usize,
    tone: usize,
    attempt: usize,
}

struct Group {
    mode: usize,
    x: f32,
    y: f32,
    count: usize,
}

struct District {
    path: tiny_skia::Path,
    group: usize,
    tone: usize,
}

pub(super) struct Atlas {
    points: Vec<Point>,
    groups: Vec<Group>,
    districts: Vec<District>,
    visible: Vec<usize>,
    present: Vec<bool>,
    camera: Camera,
    selected: Option<usize>,
    width: u32,
    height: u32,
}

impl Atlas {
    /// Compute once per library on the score worker, independently of queries.
    pub(super) fn new(plays: &[Arc<Play>]) -> Self {
        let mut points = vec![Point::default(); plays.len()];
        let mut groups = Vec::new();
        let mut districts = Vec::new();
        layout::populate(plays, &mut points, &mut groups, &mut districts);
        // Keep only an integer representative. This borrowed revision/player
        // index and its references to history are released before first paint.
        let mut attempts = HashMap::new();
        for (i, play) in plays.iter().enumerate() {
            points[i].attempt = if play.map_hash.is_empty() {
                i
            } else {
                *attempts.entry(play.map_key()).or_insert(i)
            };
        }
        Self {
            points,
            groups,
            districts,
            visible: (0..plays.len()).collect(),
            present: vec![true; plays.len()],
            camera: Camera::default(),
            selected: None,
            width: 0,
            height: 0,
        }
    }

    pub(super) fn filter(&mut self, matches: &[usize]) {
        self.visible.clear();
        self.present.fill(false);
        for g in &mut self.groups {
            g.count = 0;
        }
        for &index in matches {
            if let Some(present) = self.present.get_mut(index)
                && !*present
            {
                *present = true;
                self.visible.push(index);
                self.groups[self.points[index].group].count += 1;
            }
        }
    }

    pub(super) fn count(&self) -> usize {
        self.visible.len()
    }

    pub(super) fn camera(&self) -> Camera {
        self.camera
    }

    pub(super) fn set_camera(&mut self, camera: Camera) {
        if camera.x.is_finite() && camera.y.is_finite() && camera.zoom.is_finite() {
            self.camera = Camera {
                x: camera.x.clamp(0., WIDTH),
                y: camera.y.clamp(0., HEIGHT),
                zoom: camera.zoom.clamp(1., 96.),
            };
        }
    }

    pub(super) fn reset(&mut self) {
        self.camera = Camera::default();
    }

    pub(super) fn zoom_level(&self) -> f32 {
        self.camera.zoom
    }

    fn scale(&self) -> f32 {
        ((self.width as f32 - 22.) / WIDTH)
            .min((self.height as f32 - 16.) / HEIGHT)
            .max(0.001)
            * self.camera.zoom
    }

    pub(super) fn pan(&mut self, dx: f32, dy: f32) {
        let scale = self.scale();
        self.set_camera(Camera {
            x: self.camera.x - dx / scale,
            y: self.camera.y - dy / scale,
            ..self.camera
        });
    }

    /// Keep the same world location under the pointer while changing magnification.
    pub(super) fn zoom(&mut self, factor: f32, x: f32, y: f32) {
        let zoom = (self.camera.zoom * factor).clamp(1., 96.);
        if zoom <= 1. && factor < 1. {
            self.reset();
            return;
        }
        let change = (1. - self.camera.zoom / zoom) / self.scale();
        self.set_camera(Camera {
            x: self.camera.x + (x - self.width as f32 / 2.) * change,
            y: self.camera.y + (y - self.height as f32 / 2.) * change,
            zoom,
        });
    }

    pub(super) fn focus(&mut self, index: usize, zoom: f32) {
        if let Some(point) = self.points.get(index).filter(|_| self.present[index]) {
            self.set_camera(Camera {
                x: point.x,
                y: point.y,
                zoom,
            });
        }
    }

    fn project(&self, x: f32, y: f32) -> (f32, f32) {
        let scale = self.scale();
        (
            (x - self.camera.x) * scale + self.width as f32 / 2.,
            (y - self.camera.y) * scale + self.height as f32 / 2.,
        )
    }

    pub(super) fn position(&self, index: usize) -> Option<(f32, f32)> {
        let point = self.points.get(index).filter(|_| self.present[index])?;
        let (x, y) = self.project(point.x, point.y);
        (x >= 0. && y >= 0. && x < self.width as f32 && y < self.height as f32).then_some((x, y))
    }

    /// Return label centers in screen pixels. Keep clear of the region picker,
    /// zoom bar and other mode names at compact widths.
    pub(super) fn labels(&self) -> Vec<(&'static str, f32, f32)> {
        let mut labels = Vec::new();
        if self.zoom_level() >= 5. {
            return labels;
        }
        let mut active: Vec<_> = self.groups.iter().filter(|g| g.count > 0).collect();
        active.sort_by_key(|g| std::cmp::Reverse(g.count));
        let (w, h) = (self.width as f32, self.height as f32);
        let offsets: &[f32] = if w < 575. {
            &[0., 16., -16.]
        } else {
            &[18., -14., 48., -46., 78., -76.]
        };
        let mut occupied = vec![(0., 0., 300., 56.), (w - 250., h - 57., w, h)];
        if w > 575. {
            occupied.push((0., h - 48., 300., h));
        }
        let size = (w / 56.).clamp(14., 20.);
        let selected = self
            .selected
            .and_then(|i| self.position(i).map(|(x, y)| (self.points[i].group, x, y)));
        if let Some((_, x, y)) = selected {
            let above = y >= 60. && y > h - 94.;
            occupied.push((
                x - 106.,
                y - if above { 54. } else { 19. },
                x + 106.,
                y + if above { 19. } else { 54. },
            ));
        }
        let mut draw = |group: &Group, name: &'static str, size: f32, offsets: &[f32]| {
            let (x, y) = self.project(group.x, group.y);
            let a = name.len() as f32 * size * 0.265 + 7.;
            let b = size / 2. + 5.;
            if x < 10. || y < 4. || x > w - 10. || y > h - 4. || w < 2. * a + 4. {
                return;
            }
            let x = x.clamp(a + 2., w - a - 2.);
            for offset in offsets {
                let cy = y + offset;
                if cy - b < 2.
                    || cy + b > h - 2.
                    || occupied
                        .iter()
                        .any(|&(l, t, r, d)| x + a > l && cy + b > t && x - a < r && cy - b < d)
                {
                    continue;
                }
                occupied.push((x - a, cy - b, x + a, cy + b));
                labels.push((name, x, cy));
                break;
            }
        };
        if self.zoom_level() < 3. {
            for group in &active {
                if let Some(&name) =
                    ["osu!standard", "osu!taiko", "osu!catch", "osu!mania"].get(group.mode)
                {
                    draw(group, name, size, offsets);
                }
            }
        }
        // The current score snapshot has no pattern metadata. The one region
        // within each mode is therefore the released app's Untagged group.
        for group in active {
            let active = selected.is_some_and(|(i, _, _)| self.groups[i].mode == group.mode);
            if w < 575. && !active {
                continue;
            }
            let size = if active {
                (w / 51.).clamp(14., 24.)
            } else {
                (10. + (group.count as f32 / self.count() as f32).sqrt() * 32.)
                    .round()
                    .clamp(12., 25.)
            };
            let offsets: &[f32] = if w < 575. {
                &[0., -14., 14.]
            } else {
                &[0., -28., 28., -48., 48., -67.]
            };
            draw(group, "Untagged", size, offsets);
        }
        labels
    }

    pub(super) fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let mut best = 11. * 11.;
        let mut found = None;
        for &index in &self.visible {
            let Some((px, py)) = self.position(index) else {
                continue;
            };
            let d = (px - x) * (px - x) + (py - y) * (py - y);
            if d < best {
                best = d;
                found = Some(index);
            }
        }
        found
    }

    /// Penalize the component perpendicular to the requested direction. When
    /// no point lies ahead, wrap in filtered list order like keyboard navigation.
    pub(super) fn neighbor(&self, current: Option<usize>, dx: i32, dy: i32) -> Option<usize> {
        let Some(index) = current.filter(|&i| self.present.get(i) == Some(&true)) else {
            return self.visible.first().copied();
        };
        let p = self.points[index];
        let (dx, dy) = (dx.signum(), dy.signum());
        let mut best = f32::INFINITY;
        let mut found = None;
        let mut at = 0;
        for (slot, &i) in self.visible.iter().enumerate() {
            if i == index {
                at = slot;
                continue;
            }
            let x = self.points[i].x - p.x;
            let y = self.points[i].y - p.y;
            if x * dx as f32 + y * dy as f32 <= 0. {
                continue;
            }
            let perpendicular = x * dy as f32 - y * dx as f32;
            let rank = x * x + y * y + 3. * perpendicular * perpendicular;
            if rank < best {
                best = rank;
                found = Some(i);
            }
        }
        let len = self.count() as i64;
        let wrapped = (at as i64 + i64::from(dx + dy)).rem_euclid(len);
        found.or(Some(self.visible[wrapped as usize]))
    }

    /// Follow the host's logical dimensions, bounded to an 8-megapixel surface.
    pub(super) fn render(
        &mut self,
        width: u32,
        height: u32,
        selected: Option<usize>,
    ) -> SharedPixelBuffer<Rgba8Pixel> {
        self.width = width.clamp(1, 4096);
        self.height = height.clamp(1, (8_388_608 / self.width).min(4096));
        self.selected = selected;
        self.paint()
    }
}

#[cfg(test)]
mod tests {
    use super::super::preview;
    use super::*;

    #[test]
    fn synthetic_layout_matches_released_score_queries() -> serde_json::Result<()> {
        let mut plays = preview()?;
        let atlas = Atlas::new(&plays);
        // buildAtlas(preview, undefined, false), from packages/score-queries.
        assert_eq!(atlas.count(), 123);
        assert_eq!(
            atlas.groups.iter().map(|g| g.count).collect::<Vec<_>>(),
            [2, 2, 117, 2]
        );
        for (i, x, y, tone) in [
            (0, 137.21933, 215.58418, 3),
            (1, 190.7209, 178.76414, 0),
            (2, 343.2835, 74.700615, 0),
            (122, 954.8613, 493.51053, 7),
        ] {
            let p = atlas.points[i];
            assert!(
                (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001,
                "play {i} at {}, {}",
                p.x,
                p.y
            );
            assert_eq!(p.tone, tone);
        }
        plays.reverse();
        let reversed = Atlas::new(&plays);
        for (a, b) in atlas.points.iter().zip(reversed.points.iter().rev()) {
            assert_eq!((a.x, a.y, a.tone), (b.x, b.y, b.tone));
        }
        Ok(())
    }

    #[test]
    fn filtered_clicks_keyboard_navigation_and_camera_use_library_indices() -> serde_json::Result<()>
    {
        let mut atlas = Atlas::new(&preview()?);
        let image = atlas.render(454, 350, Some(0));
        assert_eq!(image.width(), 454);
        let (pixels, remaining) = image.as_bytes().as_chunks::<4>();
        assert!(remaining.is_empty());
        assert!(pixels.iter().all(|px| px[3] == 255));
        assert!(pixels.contains(&[7, 72, 128, 255]));
        let (x, y) = atlas.position(0).expect("fixture point visible at fit");
        assert!((x - 65.).abs() < 1. && (y - 138.).abs() < 1.);
        assert_eq!(atlas.hit(x, y), Some(0));
        assert!(
            atlas
                .labels()
                .iter()
                .any(|&(name, _, _)| name == "osu!standard")
        );
        atlas.zoom(4., x, y);
        assert_eq!(atlas.hit(x, y), Some(0));
        atlas.pan(20., -10.);
        assert_eq!(atlas.hit(x + 20., y - 10.), Some(0));
        let saved = atlas.camera();
        atlas.reset();
        atlas.set_camera(saved);
        assert_eq!(atlas.hit(x + 20., y - 10.), Some(0));
        atlas.reset();
        atlas.filter(&[1, 0, 0, usize::MAX]);
        assert_eq!(atlas.count(), 2);
        assert_eq!(atlas.neighbor(None, 1, 0), Some(1));
        assert_eq!(atlas.neighbor(Some(1), 1, 0), Some(0));
        assert_eq!(atlas.neighbor(Some(0), 1, 0), Some(1));
        atlas.filter(&[1]);
        assert_eq!(atlas.hit(x, y), None);
        assert_eq!(atlas.position(0), None);
        atlas.focus(1, 500.);
        assert_eq!(atlas.position(1), Some((227., 175.)));
        assert!((atlas.zoom_level() - 96.).abs() < f32::EPSILON);
        atlas.filter(&[]);
        assert_eq!(atlas.neighbor(None, 0, 1), None);
        assert!(atlas.labels().is_empty());
        Ok(())
    }

    #[test]
    fn empty_library_and_invalid_camera_are_bounded() {
        let mut empty = Atlas::new(&[]);
        empty.set_camera(Camera {
            x: f32::NAN,
            y: 0.,
            zoom: 5.,
        });
        assert_eq!(empty.camera(), Camera::default());
        assert_eq!(empty.hit(0., 0.), None);
        let frame = empty.render(0, 0, Some(usize::MAX));
        assert_eq!(frame.as_bytes(), [11, 13, 20, 255]);
    }
}
