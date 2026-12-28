//! Headless renderer probes. Excludes host presentation and audio.
use crate::replay_native::{ReplayRenderer, Strategy};
use std::{io::Read, path::Path, time::Instant};
mod stages;
pub use stages::gpu_stages;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn bytes(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let file = osu_media::open_file(path)?;
    if !file.metadata()?.is_file() {
        return Err("Expected regular file".into());
    }
    file.take(limit as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > limit {
        return Err("Input too large".into());
    }
    Ok(buf)
}
/// Run matched renderer workloads on local recordings.
///
/// # Errors
/// Rejects unreadable or mismatched inputs and failed renders.
pub fn run(hardware: bool, args: &[std::ffi::OsString]) -> Result<()> {
    let [map, recordings @ ..] = args else {
        return Err("Supply a beatmap and up to three ordered NM recordings".into());
    };
    if recordings.len() > 3 {
        return Err("At most three recordings plus Auto".into());
    }
    let data = bytes(map.as_ref(), 8 << 20)?;
    let revision = format!("{:x}", md5::compute(&data));
    let mut views = Vec::new();
    for r in recordings {
        let replay = osu_replay::decode(&bytes(r.as_ref(), osu_replay::MAX_REPLAY_BYTES)?)?;
        if replay.hash != revision
            || replay.mode != 0
            || replay.mods != 0
            || replay.frames.is_empty()
        {
            return Err("Expected matching standard NM replay".into());
        }
        views.push(replay.frames);
    }
    views.push(vec![]);
    let times: &[u32] = if recordings.is_empty() {
        &[43500, 55000, 64000]
    } else {
        &[211000, 213300, 214000, 226959, 230662, 239950]
    };
    let (width, height) = if recordings.is_empty() {
        (850, 477)
    } else {
        (960, 540)
    };
    if hardware {
        use crate::replay_native::gpu::GpuRenderer;
        use replay_renderer::wgpu;
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let instance = wgpu::Instance::default();
        let adapter = runtime.block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        eprintln!(
            "Adapter {} {:?} {:?}",
            info.name, info.backend, info.device_type
        );
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err("Software adapter".into());
        }
        let (device, queue) = runtime.block_on(adapter.request_device(&Default::default()))?;
        let map = ReplayRenderer::new(osu_replay::beatmap(&data)?).ok_or("Standard only")?;
        let mut renderers: Vec<_> = (0..5).map(|_| GpuRenderer::new(&device, &queue)).collect();
        println!("trial,variant,views,start_ms,frame,encode_submit_us,queue_complete_us");
        for trial in 0..3 {
            for batch in if trial == 1 {
                [true, false]
            } else {
                [false, true]
            } {
                let variant = if batch { "batch" } else { "separate" };
                for count in if trial == 1 { [5, 1] } else { [1, 5] } {
                    for &start in times {
                        for frame in 0..24 {
                            let time = f64::from(start) + f64::from(frame) * 1000. / 144.;
                            let begin = Instant::now();
                            let mut encoder =
                                batch.then(|| device.create_command_encoder(&Default::default()));
                            for (i, gpu) in renderers.iter_mut().take(count).enumerate() {
                                let (w, h) = if i == 0 {
                                    if recordings.is_empty() {
                                        (850, 477)
                                    } else {
                                        (1122, 631)
                                    }
                                } else {
                                    (960, 540)
                                };
                                let input = &views[i.saturating_sub(1) % views.len()];
                                let _image = if let Some(enc) = &mut encoder {
                                    gpu.encode(enc, &map, time, input, w, h)
                                } else {
                                    gpu.draw(&map, time, input, w, h)
                                }
                                .ok_or("Rejected GPU frame")?;
                            }
                            if let Some(enc) = encoder {
                                queue.submit([enc.finish()]);
                            }
                            let submitted = begin.elapsed().as_micros();
                            device.poll(wgpu::PollType::wait_indefinitely())?;
                            let complete = begin.elapsed().as_micros();
                            println!(
                                "{trial},{variant},{count},{start},{frame},{submitted},{complete}"
                            );
                        }
                    }
                }
            }
        }
        return Ok(());
    }
    let mut buf = vec![0; (width * height * 4) as usize];
    let mut expected = std::collections::HashMap::new();
    println!(
        "trial,variant,tile,start_ms,frame,chart_ms,cpu_us,heads,head_hits,tracks,track_hits,track_pixels,path_points"
    );
    for trial in 0..3 {
        let mut variants = [Strategy::Direct, Strategy::Cached];
        if trial == 1 {
            variants.reverse();
        }
        for strategy in variants {
            for (tile, frames) in views.iter().enumerate() {
                for &start in times {
                    let mut renderer = ReplayRenderer::new(osu_replay::beatmap(&data)?)
                        .ok_or("Expected standard map")?;
                    for frame in 0..12 {
                        let time = f64::from(start) + f64::from(frame) * 1000. / 144.;
                        let begin = Instant::now();
                        if !renderer.render_into(time, frames, strategy, width, height, &mut buf) {
                            return Err("Invalid render".into());
                        }
                        let us = begin.elapsed().as_micros();
                        let digest = md5::compute(&buf);
                        if *expected.entry((tile, start, frame)).or_insert(digest) != digest {
                            return Err("Frame mismatch between strategies".into());
                        }
                        let c = renderer.stats();
                        println!(
                            "{trial},{strategy:?},{tile},{start},{frame},{time:.3},{us},{},{},{},{},{},{}",
                            c.heads,
                            c.head_hits,
                            c.tracks,
                            c.track_hits,
                            c.track_pixels,
                            c.path_points
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
