use super::{Result, bytes};
use replay_renderer::{ReplayRenderer, gpu::GpuRenderer, skin, wgpu};
use std::{
    collections::VecDeque,
    ffi::OsString,
    io::{BufWriter, Write},
    sync::{Arc, OnceLock, mpsc},
    time::{Duration, Instant},
};

const VIEWS: usize = 5;
const MAX_VIEWS: usize = 8;
const BATCH: usize = 128;
const MAX_PENDING: usize = 3;
type Frame = (f64, f32, f32, u32);

struct View {
    renderer: GpuRenderer,
    recording: usize,
    slot: usize,
    size: (u32, u32),
}

struct Sample {
    chart: f64,
    wait: Duration,
    encode: [Duration; MAX_VIEWS],
    finish: Duration,
    submit: Duration,
    submitted: Instant,
}

fn schedule(mayday: bool) -> Vec<f64> {
    let (start, end) = if mayday {
        (210000, 240271)
    } else {
        (43500, 69996)
    };
    let mut times: Vec<_> = (0..)
        .map(|i: u32| f64::from(start) + f64::from(i) * 1000. / 144.)
        .take_while(|&ms| ms < f64::from(end))
        .collect();
    if mayday {
        // Include the original rejection time between two regular samples.
        let at = times.partition_point(|&ms| ms < 238905.);
        times.insert(at, 238905.);
    }
    times.push(f64::from(end));
    times
}

/// Measure the main view and four linked tiles on one native Vulkan queue.
/// Supply the Auto chart alone or the chart, three NM recordings and four skin snapshots.
/// For synchronized mode tests supply --tiles, begin and end chart milliseconds,
/// chart, recording and four or eight skin snapshots.
/// Chart sampling is independent of wall time. No window, compositor or frame readback.
///
/// # Errors
/// Rejects invalid inputs, unsupported hardware, missing timestamps and failed frames.
pub fn gpu_stages(args: &[OsString]) -> Result<()> {
    if let [flag, rest @ ..] = args
        && flag == "--tiles"
    {
        return tiles(rest);
    }
    let [chart, files @ ..] = args else {
        return Err("expected a chart".into());
    };
    let (recordings, skins) = match files.len() {
        0 => files.split_at(0),
        7 => files.split_at(3),
        _ => return Err("expected Auto or three recordings and four skin snapshots".into()),
    };
    let data = bytes(chart.as_ref(), 8 << 20)?;
    let hash = format!("{:x}", md5::compute(&data));
    let map = ReplayRenderer::new(osu_replay::beatmap(&data)?)
        .filter(|m| m.mode() == 0)
        .ok_or("expected standard chart")?;
    let mut inputs = Vec::with_capacity(4);
    for path in recordings {
        let r = osu_replay::decode(&bytes(path.as_ref(), osu_replay::MAX_REPLAY_BYTES)?)?;
        if r.hash != hash || r.mode != 0 || r.mods != 0 || r.frames.is_empty() {
            return Err("expected matching standard NM replay".into());
        }
        inputs.push((r.frames, r.version < 30_000_000));
    }
    inputs.push((Vec::new(), false));

    let (device, queue) = hardware()?;
    let mayday = !recordings.is_empty();
    let main_size = if mayday { (1122, 631) } else { (850, 477) };
    let mut views = Vec::with_capacity(VIEWS);
    for i in 0..VIEWS {
        let recording = i.saturating_sub(1) % inputs.len();
        let mut renderer = GpuRenderer::new(&device, &queue);
        if let Some(path) = skins.get(recording) {
            let skin = skin::snapshot(path.as_ref())?;
            if ["hitcircle", "hitcircleoverlay", "cursor", "sliderb"]
                .iter()
                .any(|key| skin.image(key).is_none())
            {
                return Err("incomplete skin snapshot".into());
            }
            renderer.set_skin(&skin);
        }
        renderer.set_stable_field(inputs[recording].1);
        views.push(View {
            renderer,
            recording,
            slot: i,
            size: if i == 0 { main_size } else { (960, 540) },
        });
    }
    // Drain one warm-up submission including initial atlas writes and target creation.
    let times = schedule(mayday);
    measure(&device, &queue, &map, &inputs, &mut views, &times)
}

fn hardware() -> Result<(wgpu::Device, wgpu::Queue)> {
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = runtime.block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))?;
    let info = adapter.get_info();
    let required_features =
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if info.device_type == wgpu::DeviceType::Cpu || !adapter.features().contains(required_features)
    {
        return Err("requires hardware Vulkan with encoder timestamps".into());
    }
    let (device, queue) = runtime.block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features,
        ..Default::default()
    }))?;
    eprintln!(
        "Adapter {} {:?} period_ns={} max_pending={MAX_PENDING} uncapped warmup=1",
        info.name,
        info.backend,
        queue.get_timestamp_period()
    );
    Ok((device, queue))
}

impl View {
    fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        map: &ReplayRenderer,
        time: f64,
        inputs: &[(Vec<Frame>, bool)],
    ) -> Result<()> {
        let (w, h) = self.size;
        self.renderer
            .encode(encoder, map, time, &inputs[self.recording].0, w, h)
            .ok_or_else(|| format!("rejected GPU frame at {time:.3} ms in slot {}", self.slot))?;
        Ok(())
    }
}

fn measure(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    map: &ReplayRenderer,
    inputs: &[(Vec<Frame>, bool)],
    views: &mut [View],
    times: &[f64],
) -> Result<()> {
    let count = views.len();
    let markers = count + 1;
    let mut warmup = device.create_command_encoder(&Default::default());
    for view in &mut *views {
        view.encode(&mut warmup, map, times[0], inputs)?;
    }
    queue.submit([warmup.finish()]);
    device.poll(wgpu::PollType::wait_indefinitely())?;
    // Reuse one query set every batch. Only compact timestamp values are copied.
    let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("Replay pass boundaries"),
        ty: wgpu::QueryType::Timestamp,
        count: u32::try_from(BATCH * markers)?,
    });
    let size = u64::try_from(times.len() * markers * size_of::<u64>())?;
    let resolve = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Replay query batches"),
        size,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Replay timestamp readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut pending = VecDeque::with_capacity(MAX_PENDING);
    let mut samples = Vec::with_capacity(times.len());
    let completed: Arc<Vec<OnceLock<Instant>>> =
        Arc::new((0..times.len()).map(|_| OnceLock::new()).collect());
    let wall = Instant::now();
    for (frame, &chart) in times.iter().enumerate() {
        let start = Instant::now();
        if pending.len() == MAX_PENDING {
            let index = pending.pop_front();
            if completed[frame - MAX_PENDING].get().is_none() {
                device.poll(wgpu::PollType::Wait {
                    submission_index: index,
                    timeout: Some(Duration::from_secs(30)),
                })?;
            }
        }
        let wait = start.elapsed();
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut encode = [Duration::ZERO; MAX_VIEWS];
        let mut marker = u32::try_from((frame % BATCH) * markers)?;
        encoder.write_timestamp(&queries, marker);
        for (view, duration) in views.iter_mut().zip(&mut encode) {
            let begin = Instant::now();
            view.encode(&mut encoder, map, chart, inputs)?;
            *duration = begin.elapsed();
            marker += 1;
            encoder.write_timestamp(&queries, marker);
        }
        let finishing = Instant::now();
        if (frame + 1).is_multiple_of(BATCH) || frame + 1 == times.len() {
            // BATCH * markers * 8 is a multiple of QUERY_RESOLVE_BUFFER_ALIGNMENT.
            let offset = u64::try_from((frame / BATCH) * BATCH * markers * size_of::<u64>())?;
            encoder.resolve_query_set(&queries, 0..marker + 1, &resolve, offset);
        }
        let command = encoder.finish();
        let finish = finishing.elapsed();
        let before_submit = Instant::now();
        let index = queue.submit([command]);
        let submitted = Instant::now();
        let submit = submitted - before_submit;
        let callbacks = Arc::clone(&completed);
        queue.on_submitted_work_done(move || {
            let _ = callbacks[frame].set(Instant::now());
        });
        pending.push_back(index);
        samples.push(Sample {
            chart,
            wait,
            encode,
            finish,
            submit,
            submitted,
        });
    }
    // Keep mapping, decoding and CSV output out of the sampled loop.
    let mut copy = device.create_command_encoder(&Default::default());
    copy.copy_buffer_to_buffer(&resolve, 0, &readback, 0, size);
    queue.submit([copy.finish()]);
    let (tx, rx) = mpsc::sync_channel(1);
    readback.map_async(wgpu::MapMode::Read, .., move |status| {
        let _ = tx.send(status);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.try_recv()??;
    let elapsed = *completed
        .last()
        .and_then(OnceLock::get)
        .ok_or("missing final callback")?
        - wall;
    eprintln!(
        "views={count} frames={} elapsed_us={}",
        times.len(),
        elapsed.as_micros()
    );
    let bytes = readback.get_mapped_range(..)?;
    let scale = f64::from(queue.get_timestamp_period()) / 1000.;
    let mut out = BufWriter::new(std::io::stdout().lock());
    let labels = if count == VIEWS {
        &["main", "a", "b", "c", "d"][..]
    } else {
        &["a", "b", "c", "d", "e", "f", "g", "h"][..count]
    };
    write!(out, "frame,chart_ms,depth_wait_us")?;
    for label in labels {
        write!(out, ",cpu_{label}_us")?;
    }
    write!(out, ",finish_us,submit_us,submit_return_to_callback_us")?;
    for label in labels {
        write!(out, ",gpu_{label}_us")?;
    }
    writeln!(out, ",gpu_total_us")?;
    for (frame, (sample, raw)) in samples
        .iter()
        .zip(bytes.chunks_exact(markers * 8))
        .enumerate()
    {
        let callback = *completed[frame]
            .get()
            .ok_or("missing submission callback")?
            - sample.submitted;
        write!(
            out,
            "{frame},{:.6},{:.3}",
            sample.chart,
            sample.wait.as_secs_f64() * 1e6
        )?;
        for duration in
            sample
                .encode
                .into_iter()
                .take(count)
                .chain([sample.finish, sample.submit, callback])
        {
            write!(out, ",{:.3}", duration.as_secs_f64() * 1e6)?;
        }
        let mut storage = [0; MAX_VIEWS + 1];
        let ticks = &mut storage[..markers];
        for (tick, raw) in ticks.iter_mut().zip(raw.as_chunks::<8>().0) {
            *tick = u64::from_le_bytes(*raw);
        }
        for pair in ticks.windows(2) {
            let delta = pair[1]
                .checked_sub(pair[0])
                .ok_or("non-monotonic GPU timestamps")?;
            write!(out, ",{:.3}", delta as f64 * scale)?;
        }
        writeln!(out, ",{:.3}", (ticks[count] - ticks[0]) as f64 * scale)?;
    }
    out.flush()?;
    Ok(())
}

// Same replay and chart clock across independent targets. No hidden main view or Auto.
fn tiles(args: &[OsString]) -> Result<()> {
    let [begin, end, chart, recording, skins @ ..] = args else {
        return Err("expected begin end chart replay and four or eight skins".into());
    };
    let start: u32 = begin.to_str().ok_or("invalid begin")?.parse()?;
    let stop: u32 = end.to_str().ok_or("invalid end")?.parse()?;
    if !matches!(skins.len(), 4 | 8) || !(1000..=60000).contains(&stop.saturating_sub(start)) {
        return Err("expected four or eight views and 1–60 seconds".into());
    }
    let data = bytes(chart.as_ref(), 8 << 20)?;
    let map = ReplayRenderer::new(osu_replay::beatmap(&data)?).ok_or("unsupported map")?;
    let r = osu_replay::decode(&bytes(recording.as_ref(), osu_replay::MAX_REPLAY_BYTES)?)?;
    if r.hash != format!("{:x}", md5::compute(&data))
        || r.mode != map.mode()
        || r.frames.is_empty()
        || f64::from(stop) > map.duration_ms()
    {
        return Err("expected exact matching replay and playable range".into());
    }
    eprintln!(
        "mode={} mods={} frames={} size=960x540",
        r.mode,
        r.mods,
        r.frames.len()
    );
    // DT advances the chart clock. NF and Relax require no playfield transform.
    if !matches!((r.mode, r.mods), (1..=3, 0) | (1, 64) | (2, 129)) || !(0.5..=2.).contains(&r.rate)
    {
        return Err("unsupported mode or modifiers for the tile workload".into());
    }
    eprintln!("rate={}", r.rate);
    if !r
        .frames
        .iter()
        .any(|f| (f64::from(start)..f64::from(stop)).contains(&f.0))
    {
        return Err("no replay frames in the requested range".into());
    }
    let inputs = [(r.frames, r.lazer.is_none())];
    let (device, queue) = hardware()?;
    let mut views: Vec<View> = Vec::new();
    let mut atlas_bytes = 0;
    for (slot, path) in skins.iter().enumerate() {
        let mut renderer = if let Some(index) = skins[..slot].iter().position(|prior| prior == path)
        {
            eprintln!("slot={slot} shared_atlas={index}");
            views[index].renderer.sibling()
        } else {
            let skin = skin::snapshot(path.as_ref())?;
            if skin.images.is_empty() {
                return Err("empty skin".into());
            }
            let gpu = if let Some(first) = views.first() {
                first.renderer.sibling_for_mode(Some(&skin), map.mode())
            } else {
                let mut gpu = GpuRenderer::new(&device, &queue);
                gpu.set_skin_for_mode(&skin, map.mode());
                gpu
            };
            let size = gpu.atlas_bytes();
            if size <= 4 {
                return Err("missing mode atlas".into());
            }
            atlas_bytes += size;
            eprintln!(
                "slot={slot} sprites={} rejected={} atlas={size}",
                skin.images.len(),
                skin.rejected.len()
            );
            gpu
        };
        renderer.set_stable_field(inputs[0].1);
        views.push(View {
            renderer,
            recording: 0,
            slot,
            size: (960, 540),
        });
    }
    eprintln!("atlas_bytes={atlas_bytes}");
    let times: Vec<_> = (0..)
        .map(|i: u32| f64::from(start) + f64::from(i) * r.rate * 1000. / 144.)
        .take_while(|&t| t < f64::from(stop))
        .collect();
    measure(&device, &queue, &map, &inputs, &mut views, &times)
}
