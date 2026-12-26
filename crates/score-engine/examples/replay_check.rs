//! Bounded in-memory bridge to the viewer's production decoder and replay curves.
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().collect::<Vec<_>>();
    match args.get(1).map(String::as_str) {
        Some("performance") => {
            // Same path-free, length-prefixed transport as decode. No recording
            // or saved PP is required to evaluate a viewer checkpoint series.
            let mut input = io::stdin();
            let mut size = [0; 4];
            input.read_exact(&mut size)?;
            let len = u32::from_le_bytes(size) as usize;
            if len > 1 << 20 {
                return Err("Oversized progress".into());
            }
            let mut bytes = vec![0; len];
            input.read_exact(&mut bytes)?;
            let progress = serde_json::from_slice(&bytes)?;
            let mut chart = Vec::new();
            input.take((8 << 20) + 1).read_to_end(&mut chart)?;
            let pp = osu_replay::live_performance(&chart, &progress, || false)?;
            serde_json::to_writer(io::stdout(), &pp)?;
        }
        Some("health") => {
            let input = serde_json::from_reader(io::stdin().take(32 << 20))?;
            serde_json::to_writer(io::stdout(), &osu_replay::health_curve(&input)?)?;
        }
        Some("curve") => {
            let input = serde_json::from_reader(io::stdin().take(16 << 20))?;
            serde_json::to_writer(io::stdout(), &osu_replay::score_curve(&input)?)?;
        }
        Some("auto") => {
            // The production beatmap parser enforces an 8 MiB input limit.
            let mut chart = Vec::new();
            io::stdin().take((8 << 20) + 1).read_to_end(&mut chart)?;
            serde_json::to_writer(io::stdout(), &osu_replay::beatmap(&chart)?)?;
        }
        Some("decode") => {
            let mut input = io::stdin();
            let mut size = [0; 4];
            input.read_exact(&mut size)?;
            let len = u32::from_le_bytes(size) as usize;
            if len > osu_replay::MAX_REPLAY_BYTES {
                return Err("Oversized replay".into());
            }
            let mut bytes = vec![0; len];
            input.read_exact(&mut bytes)?;
            let replay = osu_replay::decode(&bytes)?;
            let mut chart = Vec::new();
            input
                .take(osu_media::MAX_MAP_BYTES as u64 + 1)
                .read_to_end(&mut chart)?;
            if chart.len() > osu_media::MAX_MAP_BYTES
                || !format!("{:x}", md5::compute(&chart)).eq_ignore_ascii_case(&replay.hash)
            {
                return Err("Chart size or revision mismatch".into());
            }
            let map = osu_replay::beatmap(&chart)?.for_replay(
                &chart,
                replay.mode,
                replay.mods,
                || false,
            )?;
            serde_json::to_writer(io::stdout(), &(map, replay))?;
        }
        _ => return Err("Use pnpm replay:parity".into()),
    }
    Ok(())
}
