//! One device and one presentation boundary per four-view WebGPU worker.
use super::{Player, Target, error, open_surface};
use replay_renderer::gpu::{BeamRenderer, BeamView};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Beam {
    players: [Player; 4],
    output: Option<(Target, BeamRenderer)>,
}

#[wasm_bindgen]
impl Beam {
    #[wasm_bindgen(constructor)]
    pub fn new(a: Player, b: Player, c: Player, d: Player) -> Result<Beam, JsValue> {
        let players = [a, b, c, d];
        let (w, h) = (players[0].w, players[0].h);
        if players
            .iter()
            .any(|p| !p.overlay || p.gpu.is_some() || p.chart.mode() != 0 || p.w != w || p.h != h)
            || BeamRenderer::extent(w, h).is_none()
        {
            return Err(error("Expected four compatible standard playfields"));
        }
        Ok(Self {
            players,
            output: None,
        })
    }

    pub async fn connect(&mut self, canvas: JsValue) -> Result<(), JsValue> {
        let first = &self.players[0];
        let [width, height] =
            BeamRenderer::extent(first.w, first.h).ok_or_else(|| error("Oversized grid"))?;
        let (target, format) = open_surface(canvas, false, width, height, true).await?;
        let renderer = BeamRenderer::new(
            &target.device,
            &target.queue,
            format,
            self.players.each_ref().map(|p| &p.skin),
        )
        .ok_or_else(|| error("Insufficient grid device limits"))?;
        self.output = Some((target, renderer));
        Ok(())
    }

    // Bit 0 means slider balls, bit 1 means a complete combo font.
    pub fn viewer_style(
        &mut self,
        index: usize,
        frames: i32,
        flat: bool,
        rotate: bool,
    ) -> Result<u8, JsValue> {
        let (balls, digits) = self
            .output
            .as_mut()
            .and_then(|(_, r)| r.viewer_style(index, usize::try_from(frames).ok(), flat, rotate))
            .ok_or_else(|| error("Missing grid skin"))?;
        Ok(u8::from(balls) | (u8::from(digits) << 1))
    }

    pub fn draw(
        &mut self,
        times: &[f64],
        cursor: f32,
        trails: bool,
        hidden: u8,
    ) -> Result<(), JsValue> {
        if times.len() != 4 {
            return Err(error("Expected four chart times"));
        }
        let (target, renderer) = self
            .output
            .as_mut()
            .ok_or_else(|| error("Missing grid device"))?;
        for (i, p) in self.players.iter_mut().enumerate() {
            p.chart.set_viewer_hidden((hidden & (1 << i)) != 0);
        }
        let frame = target.acquire()?;
        let views = std::array::from_fn(|i| {
            let p = &self.players[i];
            BeamView {
                chart: &p.chart,
                frames: &p.frames,
                time_ms: times[i],
                stable: p.stable,
                cursor,
                trails,
            }
        });
        renderer
            .draw(views, self.players[0].w, self.players[0].h, &frame.texture)
            .ok_or_else(|| error("Grid frame rejected"))?;
        target.queue.present(frame);
        Ok(())
    }
}
