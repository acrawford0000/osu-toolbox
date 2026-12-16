//! Use the workspace decoder's slider path math on the already validated
//! control points. No second parse or unbounded allocation for slider events.
use super::Object;
use rosu_map::{
    section::{
        general::GameMode,
        hit_objects::{Curve, CurveBuffers, PathControlPoint, PathType},
    },
    util::Pos,
};

pub(super) const LIMIT: &str =
    "A slider exceeds the geometry budget or uses an unsupported path type.";

#[derive(Default)]
pub(super) struct Geometry {
    buffers: CurveBuffers,
    points: Vec<PathControlPoint>,
    work: usize,
    vertices: usize,
}

impl Geometry {
    pub(super) fn curve(&mut self, o: &Object, mode: GameMode) -> Option<Curve> {
        let mut raw = o.raw.split(',').nth(5)?.split('|');
        let kind = match raw.next()? {
            "L" => PathType::LINEAR,
            "B" => PathType::BEZIER,
            "C" => PathType::CATMULL,
            "P" => PathType::PERFECT_CURVE,
            _ => return None,
        };
        if raw.any(|s| !s.contains(':')) || !(1..=64).contains(&o.anchors.len()) {
            return None;
        }
        self.work = self.work.checked_add(o.anchors.len().pow(2))?;
        if self.work > 1_000_000 || self.vertices >= 1_000_000 {
            return None;
        }
        self.points.clear();
        self.points.push(PathControlPoint {
            pos: Pos::default(),
            path_type: Some(kind),
        });
        for (i, &(x, y)) in o.anchors.iter().enumerate() {
            let dx = x - o.x;
            let dy = y - o.y;
            if dx.abs() > 4096. || dy.abs() > 4096. {
                return None;
            }
            let pos = Pos {
                x: dx as f32,
                y: dy as f32,
            };
            if i + 1 < o.anchors.len()
                && kind == PathType::BEZIER
                && let Some(last) = self.points.last_mut()
                && last.pos == pos
            {
                last.path_type = Some(kind);
            } else {
                self.points.push(PathControlPoint::new(pos));
            }
        }
        if self.points.len() < 2 {
            return None;
        }
        let c = Curve::new(mode, &self.points, Some(o.length), &mut self.buffers);
        self.vertices = self.vertices.saturating_add(c.path().len());
        if self.vertices > 1_000_000 || c.path().is_empty() || !c.dist().is_finite() {
            return None;
        }
        Some(c)
    }
}
