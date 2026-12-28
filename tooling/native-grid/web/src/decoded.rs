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
        let map = checked_map(bytes, mode)?;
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
        let mut chart = ReplayRenderer::new(map).ok_or_else(|| error("Invalid map"))?;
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
    pub fn options(&mut self, cursor: f32, trails: bool, speed: i32) {
        if let Some(g) = &mut self.gpu {
            g.renderer.set_options(cursor, trails, speed);
            g.renderer.set_stable_field(self.stable);
        }
    }
}
