//! Native score-only placement from packages/score-queries/src/atlas.ts.
//! The fixed grid is shared between libraries. Filter changes never re-sort plays.

use super::{District, Group, HEIGHT, Play, Point, WIDTH};
use std::sync::{Arc, LazyLock};
use tiny_skia::{Path, PathBuilder};

const COLS: usize = WIDTH as usize / 2;
const ROWS: usize = HEIGHT as usize / 2;
const ISLANDS: &[(i32, i32, i32, i32)] = &[
    (341, 202, 91, 85),
    (415, 116, 74, 77),
    (510, 116, 92, 71),
    (581, 67, 72, 42),
    (308, 106, 52, 41),
    (267, 225, 60, 59),
    (461, 223, 110, 110),
    (577, 194, 82, 72),
    (700, 135, 84, 76),
    (722, 68, 45, 43),
    (811, 131, 60, 67),
    (623, 278, 116, 118),
    (764, 246, 83, 75),
    (705, 362, 84, 96),
    (532, 358, 115, 80),
    (410, 343, 83, 82),
    (326, 302, 82, 73),
    (282, 380, 59, 58),
    (396, 445, 70, 59),
    (499, 473, 82, 83),
    (580, 438, 66, 70),
    (552, 553, 56, 49),
    (643, 498, 48, 48),
    (511, 294, 54, 42),
    (854, 204, 54, 51),
    (891, 281, 105, 82),
    (983, 232, 64, 56),
    (985, 325, 82, 70),
    (830, 358, 90, 82),
    (923, 395, 69, 73),
    (786, 440, 59, 61),
    (832, 501, 70, 54),
    (947, 490, 51, 38),
    (1027, 430, 37, 28),
    (227, 419, 74, 77),
    (122, 404, 60, 53),
    (158, 494, 82, 69),
    (249, 517, 72, 54),
    (309, 488, 45, 47),
    (107, 550, 49, 34),
    (329, 554, 35, 30),
    (66, 475, 28, 29),
    (126, 229, 83, 61),
    (167, 163, 42, 47),
    (135, 302, 53, 46),
    (69, 275, 39, 41),
    (223, 103, 28, 25),
    (119, 117, 23, 20),
    (895, 105, 24, 23),
    (973, 135, 39, 28),
    (642, 34, 25, 22),
    (744, 561, 38, 28),
    (654, 578, 20, 18),
    (736, 511, 20, 21),
    (69, 341, 16, 15),
];

#[derive(Clone, Copy)]
struct Cell {
    index: usize,
    warped: [f32; 2],
    order: u32,
}

fn center(i: usize) -> (f32, f32) {
    ((i % COLS * 2 + 1) as f32, (i / COLS * 2 + 1) as f32)
}

// Match Math.imul's low 32 bits and the exact JS seed sequence.
fn random(mut seed: u32) -> impl FnMut() -> f64 {
    move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / 4_294_967_296.
    }
}

fn hilbert(mut x: i32, mut y: i32) -> u32 {
    let mut key = 0;
    let mut size = 512;
    while size > 0 {
        let u = i32::from(x & size != 0);
        let v = i32::from(y & size != 0);
        key += size * size * ((3 * u) ^ v);
        if v == 0 {
            if u != 0 {
                x = size - 1 - x;
                y = size - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        size >>= 1;
    }
    key as u32
}

fn coastline() -> Vec<Cell> {
    let mut next = random(4_210_773);
    let table: Vec<_> = (0..65_536).map(|_| (next() * 2. - 1.) as f32).collect();
    let smooth = |t: f64| t * t * (3. - 2. * t);
    let noise = |x: f64, y: f64, k: f64| {
        let x = x / k + 74.;
        let y = y / k + 67.;
        let a = smooth(x.fract());
        let b = smooth(y.fract());
        let n = (y as usize * 256 + x as usize) % 64_512;
        let lerp = |i| f64::from(table[i]) * (1. - a) + f64::from(table[i + 1]) * a;
        lerp(n) * (1. - b) + lerp(n + 256) * b
    };
    let warp = |x, y| {
        noise(x, y, 70.) * 28.
            + noise(x, y, 29.) * 14.
            + noise(x, y, 11.) * 6.
            + noise(x, y, 4.) * 3.
            + noise(x, y, 2.) * 1.6
    };
    let mut cells = Vec::with_capacity(COLS * ROWS / 2);
    for index in 0..COLS * ROWS {
        let (x, y) = center(index);
        let (x, y) = (f64::from(x), f64::from(y));
        let a = x + warp(x, y);
        let b = y + warp(1000. - y, x);
        let inside = ISLANDS.iter().any(|&(cx, cy, w, h)| {
            let dx = (a - f64::from(cx)) / f64::from(w);
            let dy = (b - f64::from(cy)) / f64::from(h);
            dx * dx + dy * dy < 1.
        });
        if inside {
            cells.push(Cell {
                index,
                warped: [a as f32, b as f32],
                order: hilbert((index % COLS) as i32, (index / COLS) as i32),
            });
        }
    }
    cells
}

static LAND: LazyLock<Vec<Cell>> = LazyLock::new(coastline);

/// Recursively cut the longer side by population. Reserve a cell per remaining
/// group even for one converted score among thousands of standard attempts.
fn divide(cells: &mut [Cell], weights: &[usize], visit: &mut impl FnMut(&mut [Cell])) {
    if weights.len() == 1 {
        visit(cells);
        return;
    }
    let total: usize = weights.iter().sum();
    let mut pivot = 1;
    let mut weight = weights[0];
    while pivot + 1 < weights.len() && 2 * weight + weights[pivot] < total {
        weight += weights[pivot];
        pivot += 1;
    }
    let (mut left, mut right, mut top, mut bottom) = (WIDTH, 0f32, HEIGHT, 0f32);
    for cell in cells.iter() {
        let (x, y) = center(cell.index);
        left = left.min(x);
        right = right.max(x);
        top = top.min(y);
        bottom = bottom.max(y);
    }
    let axis = usize::from(right - left <= bottom - top);
    let cut = ((cells.len() * weight + total / 2) / total)
        .clamp(pivot, cells.len() - weights.len() + pivot);
    cells.select_nth_unstable_by(cut, |a, b| {
        a.warped[axis]
            .total_cmp(&b.warped[axis])
            .then_with(|| a.index.cmp(&b.index))
    });
    let (a, b) = cells.split_at_mut(cut);
    divide(a, &weights[..pivot], visit);
    divide(b, &weights[pivot..], visit);
}

// Store at most two outgoing edges per vertex. Only diagonal contacts have
// two choices. Quadratic curves between midpoints round the grid corners.
fn contour(cells: &[Cell], owned: &mut [bool], edges: &mut [[usize; 2]]) -> Option<Path> {
    const STRIDE: usize = COLS + 1;
    for cell in cells {
        owned[cell.index] = true;
    }
    let mut starts = Vec::new();
    let mut edge = |a: usize, b: usize| {
        if edges[a][0] == 0 {
            starts.push(a);
        }
        edges[a].rotate_right(1);
        edges[a][0] = b + 1;
    };
    for cell in cells {
        let i = cell.index;
        let a = i + i / COLS;
        let b = a + 1;
        let c = b + STRIDE;
        let d = a + STRIDE;
        if i < COLS || !owned[i - COLS] {
            edge(a, b);
        }
        if i % COLS == COLS - 1 || !owned[i + 1] {
            edge(b, c);
        }
        if i + COLS >= owned.len() || !owned[i + COLS] {
            edge(c, d);
        }
        if i.is_multiple_of(COLS) || !owned[i - 1] {
            edge(d, a);
        }
    }
    for cell in cells {
        owned[cell.index] = false;
    }
    let midpoint = |p: usize, q: usize| {
        (
            ((p % STRIDE) + (q % STRIDE)) as f32,
            ((p / STRIDE) + (q / STRIDE)) as f32,
        )
    };
    let mut path = PathBuilder::new();
    for start in starts {
        while edges[start][0] != 0 {
            let first = edges[start][0] - 1;
            let (x, y) = midpoint(start, first);
            path.move_to(x, y);
            let mut p = start;
            loop {
                let q = edges[p][0] - 1;
                edges[p] = [edges[p][1], 0];
                let after = if q == start { first } else { edges[q][0] - 1 };
                let (x, y) = midpoint(q, after);
                path.quad_to((q % STRIDE * 2) as f32, (q / STRIDE * 2) as f32, x, y);
                p = q;
                if p == start {
                    break;
                }
            }
            path.close();
        }
    }
    path.finish()
}

fn centroid(cells: &[Cell]) -> (f32, f32) {
    let mut sum = (0f64, 0f64);
    for cell in cells {
        let (x, y) = center(cell.index);
        sum.0 += f64::from(x);
        sum.1 += f64::from(y);
    }
    let mut best = f64::INFINITY;
    let mut at = (0., 0.);
    for cell in cells {
        let (x, y) = center(cell.index);
        let dx = f64::from(x) - sum.0 / cells.len() as f64;
        let dy = f64::from(y) - sum.1 / cells.len() as f64;
        let d = dx * dx + dy * dy;
        if d < best {
            best = d;
            at = (x, y);
        }
    }
    at
}

fn revision(play: &Play) -> &str {
    if play.map_hash.is_empty() {
        &play.id
    } else {
        &play.map_hash
    }
}

pub(super) fn populate(
    plays: &[Arc<Play>],
    points: &mut [Point],
    groups: &mut Vec<Group>,
    districts: &mut Vec<District>,
) {
    if plays.is_empty() {
        return;
    }
    let mut order: Vec<usize> = (0..plays.len()).collect();
    // Tauri's catch, taiko, standard, mania region order.
    order.sort_unstable_by_key(|&i| {
        let p = &plays[i];
        (
            [2, 1, 0, 3].get(p.mode).copied(),
            revision(p),
            p.id.as_str(),
        )
    });
    let modes: Vec<_> = order
        .chunk_by(|&a, &b| plays[a].mode.min(4) == plays[b].mode.min(4))
        .collect();
    let weights: Vec<_> = modes.iter().map(|group| group.len()).collect();
    let mut land = LAND.to_vec();
    let mut owned = vec![false; COLS * ROWS];
    let mut edges = vec![[0usize; 2]; (COLS + 1) * (ROWS + 1)];
    let mut next = random(5231);
    let mut modes = modes.into_iter();
    divide(&mut land, &weights, &mut |area| {
        let Some(indices) = modes.next() else { return };
        let mode = plays[indices[0]].mode;
        let group = groups.len();
        let (x, y) = centroid(area);
        groups.push(Group {
            mode,
            x,
            y,
            count: indices.len(),
        });
        let target = plays.len().div_ceil(32);
        let mut zones = Vec::new();
        let mut start = 0;
        while start < indices.len() {
            let mut end = (start + target).min(indices.len());
            while end < indices.len()
                && revision(&plays[indices[end - 1]]) == revision(&plays[indices[end]])
            {
                end += 1;
            }
            zones.push(end - start);
            start = end;
        }
        let mut remaining = indices;
        let mut sizes = zones.iter();
        divide(area, &zones, &mut |local| {
            let Some(&size) = sizes.next() else { return };
            let (attempts, tail) = remaining.split_at(size);
            remaining = tail;
            let tone = (districts.len() * 5 + 1) % 8;
            if let Some(path) = contour(local, &mut owned, &mut edges) {
                districts.push(District { path, group, tone });
            }
            local.sort_unstable_by_key(|c| c.order);
            let slot = |i: usize| ((2 * i + 1) * local.len()) / (2 * size);
            let mut i = 0;
            let mut jitter = (0., 0.);
            while i < size {
                let at = slot(i);
                let mut end = i + 1;
                while end < size && slot(end) == at {
                    end += 1;
                }
                let side = ((end - i) as f64).sqrt().ceil() as usize;
                let (x, y) = center(local[at].index);
                for k in i..end {
                    let index = attempts[k];
                    if k == 0 || revision(&plays[attempts[k - 1]]) != revision(&plays[index]) {
                        jitter = (next() * 0.7 + 0.07, next() * 0.7 + 0.07);
                    }
                    let offset = |n: usize, j: f64, r: f64| {
                        ((n as f64 + j + r * 0.16) * 2. / side as f64) as f32
                    };
                    points[index] = Point {
                        x: x - 1. + offset((k - i) % side, jitter.0, next()),
                        y: y - 1. + offset((k - i) / side, jitter.1, next()),
                        group,
                        tone,
                        attempt: index,
                    };
                }
                i = end;
            }
        });
    });
}
