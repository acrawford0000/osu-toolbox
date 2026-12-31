//! One-time conversion of the existing viewer payload. Never accept game paths.
use super::{Player, error};
use replay_renderer::{ReplayRenderer, skin};
use wasm_bindgen::prelude::*;

fn checked_map(bytes: &[u8], mode: u8) -> Result<osu_replay::Beatmap, JsValue> {
    if bytes.len() > 32 << 20 || mode > 3 {
        return Err(error("Map budget"));
    }
    let mut map: osu_replay::Beatmap =
        serde_json::from_slice(bytes).map_err(|_| error("Map format"))?;
    if map.mode == 0 && mode == 2 {
        map.mode = 2;
    }
    if map.mode != mode
        || !(1..=100_000).contains(&map.objects.len())
        || map.timing.len() > 100_000
        || !(0.0..=18.).contains(&map.cs)
        || !(0.0..=12.).contains(&map.ar)
        || !(0.0..=12.).contains(&map.od)
        || !(0.01..=100.).contains(&map.slider_multiplier)
        || !(0.01..=100.).contains(&map.slider_tick_rate)
        || map.timing.iter().any(|p| {
            !(0.01..=1e8).contains(&p.beat_length) || !(0.001..=1000.).contains(&p.velocity)
        })
        || !map.timing.is_sorted_by(|a, b| a.time <= b.time)
        || !map.objects.is_sorted_by(|a, b| a.time <= b.time)
    {
        return Err(error("Unsupported chart"));
    }
    let mut budget = 2_000_000u64;
    for o in &map.objects {
        let work = u64::from(o.spans) * (o.path.len() + o.ticks.len() + 1) as u64;
        if !(-21_600_000.0..=21_600_000.0).contains(&o.time)
            || !(o.time..=21_600_000.).contains(&o.end)
            || !matches!(o.kind.as_str(), "circle" | "slider" | "spinner" | "hold")
            || !(-4096.0..=4096.).contains(&o.x)
            || !(-4096.0..=4096.).contains(&o.y)
            || !(1..=10_000).contains(&o.spans)
            || work > budget
            || (o.kind == "slider" && o.path.len() < 2)
            || o.path
                .iter()
                .any(|(x, y)| x.abs() > 8192. || y.abs() > 8192.)
            || o.ticks.iter().any(|f| !(0.0..=1.).contains(f))
        {
            return Err(error("Invalid object"));
        }
        budget -= work;
    }
    Ok(map)
}
// The TS playfield computes modded geometry and stacks once per map. Transform
// this attempt's private chart, never the recorded cursor or the source map.
fn project(map: &mut osu_replay::Beatmap, values: &[f64]) -> Result<(), JsValue> {
    match (map.mode, values) {
        (0, [flip_x, flip_y, offsets @ ..])
            if offsets.len() == map.objects.len()
                && matches!(*flip_x, 0. | 1.)
                && matches!(*flip_y, 0. | 1.) =>
        {
            let mut after_spinner = false;
            for (o, offset) in map.objects.iter_mut().zip(offsets) {
                if !(-4096.0..=4096.).contains(offset) {
                    return Err(error("Invalid stack"));
                }
                let transform = |x: f64, y: f64| {
                    (
                        (if *flip_x == 1. { 512. - x } else { x }) + offset,
                        (if *flip_y == 1. { 384. - y } else { y }) + offset,
                    )
                };
                (o.x, o.y) = transform(o.x, o.y);
                for p in &mut o.path {
                    *p = transform(p.0, p.1);
                }
                o.combo |= after_spinner;
                after_spinner = o.kind == "spinner";
            }
        }
        (1, [multiplier, constant])
            if (0.0001..=1024.).contains(multiplier) && (0.0..=1e7).contains(constant) =>
        {
            map.slider_multiplier = *multiplier;
            if *constant > 0. {
                // A single effective velocity for every head, including the first section.
                map.slider_multiplier *= constant;
                // Only flatten scroll. Keep the tempo anchors for Legacy faces.
                for point in &mut map.timing {
                    point.velocity = point.beat_length / 1000.;
                }
            }
        }
        (2, []) => {}
        (3, [columns, mirror])
            if (1.0..=18.).contains(columns)
                && columns.fract() == 0.
                && matches!(*mirror, 0. | 1.) =>
        {
            map.cs = *columns;
            if *mirror == 1. {
                for o in &mut map.objects {
                    let lane = (o.x * columns / 512.).floor().clamp(0., columns - 1.);
                    o.x = (columns - 0.5 - lane) * 512. / columns;
                }
            }
        }
        _ => return Err(error("Invalid viewer projection")),
    }
    Ok(())
}

#[wasm_bindgen]
impl Player {
    pub fn from_view(
        bytes: &[u8],
        inputs: &[f64],
        assets: &[u8],
        mode: u8,
        auto: bool,
        stable: bool,
        w: u32,
        h: u32,
        projection: &[f64],
    ) -> Result<Player, JsValue> {
        if w == 0
            || h == 0
            || w > 4096
            || h > 4096
            || w * h > 8_388_608
            || inputs.len() > 2_000_000
            || !inputs.len().is_multiple_of(4)
            || inputs.is_empty() != auto
        {
            return Err(error("Invalid view"));
        }
        let mut map = checked_map(bytes, mode)?;
        project(&mut map, projection)?;
        let mut frames = Vec::with_capacity(inputs.len() / 4);
        let mut last = f64::NEG_INFINITY;
        for f in inputs.chunks_exact(4) {
            if !f.iter().all(|v| v.is_finite())
                || f[0] < last
                || f[0].abs() > 86_400_000.
                || f[1].abs() > 1e6
                || f[2].abs() > 1e6
                || f[3].fract() != 0.
                || !(0.0..=u32::MAX as f64).contains(&f[3])
            {
                return Err(error("Invalid frame"));
            }
            frames.push((f[0], f[1] as f32, f[2] as f32, f[3] as u32));
            last = f[0];
        }
        let skin = if assets.is_empty() {
            skin::Skin::default()
        } else {
            skin::snapshot_bytes(assets).map_err(error)?
        };
        let mut chart = ReplayRenderer::for_viewer(map).ok_or_else(|| error("Invalid map"))?;
        chart.set_stable_field(stable);
        Ok(Self {
            chart,
            hash: String::new(),
            overlay: true,
            frames,
            stable,
            skin,
            gpu: None,
            w,
            h,
        })
    }
    pub fn viewer_standard(
        &mut self,
        radius: f32,
        preempt: f64,
        colors: &[u32],
    ) -> Result<(), JsValue> {
        if colors.len() > 8 {
            return Err(error("Invalid viewer palette"));
        }
        self.chart
            .set_viewer_standard(radius, preempt)
            .map_err(error)?;
        self.skin.colors = colors
            .iter()
            .map(|n| {
                let [_, r, g, b] = n.to_be_bytes();
                [r, g, b]
            })
            .collect();
        self.skin.palette = skin::Palette::Ini;
        Ok(())
    }

    pub fn viewer_style(&mut self, frames: i32, flat: bool, rotate: bool) -> bool {
        self.gpu.as_mut().is_some_and(|g| {
            g.renderer
                .viewer_style(usize::try_from(frames).ok(), flat, rotate)
        })
    }

    pub fn has_combo_font(&self) -> bool {
        self.gpu
            .as_ref()
            .is_some_and(|g| g.renderer.has_combo_font())
    }

    pub fn viewer_scroll(&mut self, units: f64, constant: bool) -> Result<(), JsValue> {
        self.chart.set_viewer_scroll(units, constant).map_err(error)
    }

    pub fn viewer_catch(
        &mut self,
        data: &[f64],
        radius: f32,
        preempt: f64,
        edge: u32,
    ) -> Result<(), JsValue> {
        if data.len() > 400_000 * 8 || !data.len().is_multiple_of(8) {
            return Err(error("Catch budget"));
        }
        let mut drops = Vec::with_capacity(data.len() / 8);
        for row in data.as_chunks::<8>().0 {
            drops.push(replay_renderer::ViewerFruit::try_from(*row).map_err(error)?);
        }
        self.chart
            .set_viewer_catch(drops, radius, preempt, edge)
            .map_err(error)
    }

    pub fn viewer_timings(&mut self, data: &[f64]) -> Result<(), JsValue> {
        use replay_renderer::{Judgement, ViewerTiming};
        if data.len() > 400_000 || !data.len().is_multiple_of(4) {
            return Err(error("Invalid viewer timing count"));
        }
        let event = |time: f64, code: f64| match code {
            0. => Ok(None),
            1. | -1. => Ok(Some(Judgement {
                time,
                hit: code > 0.,
            })),
            _ => Err(error("Invalid viewer judgement")),
        };
        let mut timings = Vec::with_capacity(data.len() / 4);
        for row in data.chunks_exact(4) {
            timings.push(ViewerTiming {
                head: event(row[0], row[1])?,
                tail: event(row[2], row[3])?,
            });
        }
        self.chart.set_viewer_timings(timings).map_err(error)
    }

    pub fn options(
        &mut self,
        cursor: f32,
        trails: bool,
        speed: i32,
        drum_combo: u32,
        viewer_hidden: bool,
        flying_notes: bool,
    ) {
        self.chart.set_viewer_hidden(viewer_hidden);
        self.chart.set_flying_notes(flying_notes);
        self.chart.set_viewer_drum_combo(drum_combo);
        if let Some(g) = &mut self.gpu {
            g.renderer.set_options(cursor, trails, speed);
            g.renderer.set_flying_notes(flying_notes);
            g.renderer.set_stable_field(self.stable);
        }
    }
}
