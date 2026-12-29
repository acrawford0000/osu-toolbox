//! One native soundtrack per replay clock. The host supplies selected local paths
//! and absolute song time. Neither decoding nor device setup runs on the UI thread.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    io::Cursor,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};
use symphonia::core::{
    common::Limit,
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

const MAX_BYTES: usize = 64 << 20;
const MAX_VALUES: usize = 48_000 * 2 * 600;
const LIMIT: &str = "Audio exceeds the playback limits";
const INVALID: &str = "Audio is empty, damaged or unsupported";
const DEVICE: &str = "Audio output unavailable";
type Result<T> = std::result::Result<T, &'static str>;

/// State of the selected local mix.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioStatus {
    /// No selected audio.
    #[default]
    Idle,
    /// Decoding or opening an output stream.
    Loading,
    /// Output is ready for playback.
    Ready,
    /// Playback failed with a short diagnostic.
    Failed(&'static str),
}

/// Output cursor at the latest device callback, excluding hardware latency.
#[derive(Default, Clone, Copy, Debug)]
pub struct AudioTelemetry {
    /// Worker state.
    pub status: AudioStatus,
    /// Track length in milliseconds.
    pub duration_ms: f64,
    /// Current audio cursor in milliseconds.
    pub position_ms: f64,
    /// Audio minus the projected replay clock, sampled before any correction.
    pub drift_ms: f64,
    /// Difference after a seek or correction, before mixing the next buffer.
    pub residual_ms: f64,
    /// New requested discontinuities, including transport state changes.
    pub requested_seek: u64,
    /// Last discontinuity processed on the device callback.
    pub applied_seek: u64,
    /// Count of device callbacks that supplied a fresh clock observation.
    pub observations: u64,
    /// Number of discontinuity corrections.
    pub corrections: u64,
}

#[derive(Clone, Copy)]
struct Target {
    time_ms: f64,
    speed: f64,
    playing: bool,
    muted: bool,
    seek: bool,
    updated: Instant,
}

#[derive(Clone, Copy, PartialEq)]
struct Levels {
    music: f32,
    hits: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            music: 1.0,
            hits: 1.0,
        }
    }
}

#[derive(Default)]
struct State {
    levels: Levels,
    generation: u64,
    pending: Option<Request>,
    target: Option<Target>,
    report: AudioTelemetry,
}

type Shared = Arc<Mutex<State>>;

/// A single worker with a replaceable request slot and coalesced wakeups.
pub struct AudioController {
    state: Shared,
    wake: mpsc::SyncSender<()>,
}

impl Default for AudioController {
    fn default() -> Self {
        let state = Shared::default();
        let shared = Arc::clone(&state);
        let (wake, rx) = mpsc::sync_channel(1);
        // A failed spawn drops rx, so the next open reports a disconnected worker.
        let _worker = std::thread::Builder::new()
            .name("replay-audio".into())
            .spawn(move || {
                let mut stream = None;
                while rx.recv().is_ok() {
                    let (generation, request) = {
                        let Ok(mut state) = shared.lock() else { break };
                        (state.generation, state.pending.take())
                    };
                    // A redundant wake after coalescing must not close the new stream.
                    if stream.as_ref().is_some_and(|(id, _)| *id == generation) {
                        continue;
                    }
                    drop(stream.take());
                    let Some(request) = request else { continue };
                    let result = open_track(request, &shared, generation);
                    let Ok(mut state) = shared.lock() else { break };
                    if state.generation != generation {
                        continue;
                    }
                    match result {
                        Ok((output, duration)) => {
                            stream = Some((generation, output));
                            if state.report.status == AudioStatus::Loading {
                                state.report.duration_ms = duration;
                                state.report.status = AudioStatus::Ready;
                            }
                        }
                        Err(message) => state.report.status = AudioStatus::Failed(message),
                    }
                }
            });
        Self { state, wake }
    }
}

impl Drop for AudioController {
    fn drop(&mut self) {
        self.clear();
    }
}

/// A user-selected file or a recording from a verified installed library.
#[derive(Clone)]
pub enum Song {
    /// A local file selected with the native picker.
    File(PathBuf),
    /// Encoded audio resolved from the installed beatmap catalog.
    Library(Arc<Vec<u8>>),
}
impl From<PathBuf> for Song {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl AudioController {
    /// Replace the track with a file selected by the native picker.
    pub fn open(&self, path: impl Into<Song>) {
        self.replace(Some(Request {
            song: Some(path.into()),
            ..Default::default()
        }));
    }

    /// Schedule local PCM WAV clips on the same millisecond timeline as sync.
    /// With no song the hitsounds alone drive an output stream.
    ///
    /// # Errors
    /// Rejects oversized batches and empty mixes before replacing the current
    /// request. Decode and event errors surface asynchronously in AudioStatus.
    pub fn open_with_hitsounds(
        &self,
        song: Option<Song>,
        waves: Vec<Vec<u8>>,
        events: Vec<HitEvent>,
    ) -> Result<()> {
        let request = Request {
            song,
            waves,
            events,
        };
        request.check_budget()?;
        self.replace(Some(request));
        Ok(())
    }

    /// Cancel pending work and silence the current stream.
    /// Stop the mix and cancel pending work.
    pub fn clear(&self) {
        self.replace(None);
    }

    fn replace(&self, pending: Option<Request>) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let generation = state.generation.wrapping_add(1);
        *state = State {
            generation,
            pending,
            levels: state.levels,
            ..State::default()
        };
        if state.pending.is_some() {
            state.report.status = AudioStatus::Loading;
        }
        if let Err(mpsc::TrySendError::Disconnected(())) = self.wake.try_send(()) {
            state.report.status = AudioStatus::Failed("Audio worker unavailable");
        }
    }

    /// Set independent linear music and hitsound gains, including the host's master gain.
    ///
    /// Both default to unity and persist across track changes. Values are clamped
    /// to 0..=1 and non-finite values silence the affected channel.
    pub fn levels(&self, music: f32, hits: f32) {
        fn gain(value: f32) -> f32 {
            if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            }
        }
        let levels = Levels {
            music: gain(music),
            hits: gain(hits),
        };
        if let Ok(mut state) = self.state.lock()
            && state.levels != levels
        {
            state.levels = levels;
        }
    }

    /// Call on transport changes and each tick, including while loading.
    pub fn sync(
        &self,
        time_ms: f64,
        speed: f64,
        playing: bool,
        muted: bool,
        force_seek: bool,
    ) -> AudioTelemetry {
        let Ok(mut state) = self.state.lock() else {
            return AudioTelemetry {
                status: AudioStatus::Failed("Audio worker unavailable"),
                ..Default::default()
            };
        };
        let valid = time_ms.is_finite() && (0.1..=4.0).contains(&speed);
        let seek = force_seek
            || state
                .target
                .is_none_or(|old| old.seek || old.playing != playing);
        if force_seek
            || state
                .target
                .is_none_or(|old| old.playing != (valid && playing))
        {
            state.report.requested_seek = state.report.requested_seek.wrapping_add(1);
        }
        state.target = Some(Target {
            time_ms: if valid { time_ms } else { 0.0 },
            speed: if valid { speed } else { 1.0 },
            playing: valid && playing,
            muted,
            seek,
            updated: Instant::now(),
        });
        state.report
    }
}

const MAX_VOICES: usize = 24;
const MAX_CLIP_VALUES: usize = 4 << 20;
const BAD_EVENT: &str = "Invalid hitsound schedule";

/// One trigger referencing the zero-based index in the supplied WAV list.
#[derive(Clone, Copy)]
/// One scheduled sound in the selected mix.
pub struct HitEvent {
    /// Absolute chart time in milliseconds.
    pub time_ms: f64,
    /// Zero-based index in the wave bank.
    pub sample: usize,
    /// Linear volume between zero and one.
    pub gain: f32,
}

#[derive(Default)]
struct Request {
    song: Option<Song>,
    waves: Vec<Vec<u8>>,
    events: Vec<HitEvent>,
}

impl Request {
    fn check_budget(&self) -> Result<()> {
        if self.song.is_none() && self.events.is_empty() {
            return Err(BAD_EVENT);
        }
        if self.waves.capacity() > 64
            || self.events.capacity() > 131_072
            || self.events.len() > 100_000
        {
            return Err(LIMIT);
        }
        let mut remaining = 8 << 20;
        for bytes in &self.waves {
            if bytes.len() > 1 << 20 || bytes.capacity() > remaining {
                return Err(LIMIT);
            }
            remaining -= bytes.capacity();
        }
        Ok(())
    }
}

struct Voice {
    sample: usize,
    gain: f32,
    frame: f64,
}

#[derive(Default)]
struct Hitsounds {
    clips: Vec<Track>,
    events: Vec<HitEvent>,
    next: usize,
    voices: Vec<Voice>,
    end_ms: f64,
}

impl Hitsounds {
    fn prepare(
        waves: Vec<Vec<u8>>,
        mut events: Vec<HitEvent>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self> {
        let mut clips = Vec::with_capacity(waves.len());
        let mut remaining = MAX_CLIP_VALUES;
        for bytes in waves {
            if cancelled() {
                return Err("Audio cancelled");
            }
            if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
                return Err(INVALID);
            }
            let clip = decode_limited(bytes, cancelled, Some(remaining))?;
            remaining = remaining
                .checked_sub(clip.samples.capacity())
                .ok_or(LIMIT)?;
            clips.push(clip);
        }
        let mut end_ms = 0.0_f64;
        for (index, event) in events.iter().enumerate() {
            if index % 1024 == 0 && cancelled() {
                return Err("Audio cancelled");
            }
            let clip = clips.get(event.sample).ok_or(BAD_EVENT)?;
            if !(0.0..=3_600_000.0).contains(&event.time_ms) || !(0.0..=1.0).contains(&event.gain) {
                return Err(BAD_EVENT);
            }
            end_ms = end_ms.max(event.time_ms + clip.duration_ms());
        }
        events.retain(|event| event.gain > 0.0);
        events.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
        if cancelled() {
            return Err("Audio cancelled");
        }
        Ok(Self {
            clips,
            events,
            next: 0,
            voices: Vec::with_capacity(MAX_VOICES),
            end_ms,
        })
    }

    fn seek(&mut self, time_ms: f64) {
        self.voices.clear();
        self.next = self.events.partition_point(|e| e.time_ms < time_ms);
    }

    // The chart rate changes trigger spacing. Each clip plays at its original
    // pitch. A dense chord cannot force an unbounded scan on the audio thread.
    fn mix(&mut self, time_ms: f64, rate: f64, stereo: &mut [f32; 2]) {
        if self
            .events
            .get(self.next)
            .is_some_and(|e| e.time_ms <= time_ms)
        {
            let due = self.events[self.next..].partition_point(|e| e.time_ms <= time_ms);
            for event in
                &self.events[self.next..self.next + due.min(MAX_VOICES - self.voices.len())]
            {
                self.voices.push(Voice {
                    sample: event.sample,
                    gain: event.gain,
                    frame: 0.0,
                });
            }
            self.next += due;
        }
        self.voices.retain_mut(|voice| {
            let clip = &self.clips[voice.sample];
            let [left, right] = clip.stereo(voice.frame);
            stereo[0] += left * voice.gain;
            stereo[1] += right * voice.gain;
            voice.frame += clip.rate / rate;
            voice.frame < (clip.samples.len() / clip.channels) as f64
        });
    }
}

struct Track {
    samples: Vec<f32>,
    channels: usize,
    rate: f64,
}

impl Track {
    fn stereo(&self, frame: f64) -> [f32; 2] {
        let index = frame as usize * self.channels;
        if index >= self.samples.len() {
            return [0.0; 2];
        }
        let fraction = frame.fract() as f32;
        let sample = |i: usize| {
            let a = self.samples[i].clamp(-1.0, 1.0);
            let b = self
                .samples
                .get(i + self.channels)
                .copied()
                .unwrap_or(a)
                .clamp(-1.0, 1.0);
            a + (b - a) * fraction
        };
        let left = sample(index);
        [
            left,
            if self.channels == 2 {
                sample(index + 1)
            } else {
                left
            },
        ]
    }

    fn duration_ms(&self) -> f64 {
        (self.samples.len() / self.channels) as f64 * 1000.0 / self.rate
    }
}

// Follow verifier-core's packet and metadata limits. Its skin_sound_wave
// conversion is limited to short clips and would require a second WAV decode.
fn decode(bytes: Vec<u8>, cancelled: impl Fn() -> bool) -> Result<Track> {
    decode_limited(bytes, &cancelled, None)
}

fn decode_limited(
    bytes: Vec<u8>,
    cancelled: &impl Fn() -> bool,
    clip_budget: Option<usize>,
) -> Result<Track> {
    use symphonia::core::codecs::audio::well_known::{
        CODEC_ID_PCM_F32LE, CODEC_ID_PCM_S16LE, CODEC_ID_PCM_S24LE, CODEC_ID_PCM_S32LE,
        CODEC_ID_PCM_U8,
    };
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let metadata = MetadataOptions::default()
        .limit_tag_bytes(Limit::Maximum(65_536))
        .limit_visual_bytes(Limit::Maximum(0));
    let mut reader = symphonia::default::get_probe()
        .probe(&Hint::new(), source, Default::default(), metadata)
        .map_err(|_| INVALID)?;
    let track = reader.default_track(TrackType::Audio).ok_or(INVALID)?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(INVALID)?;
    let rate = params
        .sample_rate
        .filter(|r| (8000..=192_000).contains(r))
        .ok_or(INVALID)?;
    let channels = params
        .channels
        .as_ref()
        .map(|c| c.count())
        .filter(|c| (1..=2).contains(c))
        .ok_or(INVALID)?;
    if params.max_frames_per_packet.is_some_and(|n| n > 131_072) {
        return Err(LIMIT);
    }
    let max = if let Some(remaining) = clip_budget {
        if !matches!(
            params.codec,
            CODEC_ID_PCM_U8
                | CODEC_ID_PCM_S16LE
                | CODEC_ID_PCM_S24LE
                | CODEC_ID_PCM_S32LE
                | CODEC_ID_PCM_F32LE
        ) {
            return Err(INVALID);
        }
        remaining.min(rate as usize * channels * 5)
    } else {
        MAX_VALUES.min(rate as usize * channels * 600)
    };
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &Default::default())
        .map_err(|_| INVALID)?;
    let mut samples = Vec::<f32>::new();
    let mut packets: usize = if clip_budget.is_some() { 4096 } else { 250_000 };
    while let Some(packet) = reader.next_packet().map_err(|_| INVALID)? {
        if cancelled() {
            return Err("Audio cancelled");
        }
        packets = packets.checked_sub(1).ok_or(LIMIT)?;
        if packet.data.len() > 2 * 1024 * 1024 || packet.dur.get() > 131_072 {
            return Err(LIMIT);
        }
        if packet.track_id != id {
            continue;
        }
        let buffer = decoder.decode(&packet).map_err(|_| INVALID)?;
        if buffer.spec().rate() != rate || buffer.spec().channels().count() != channels {
            return Err(INVALID);
        }
        let count = buffer.samples_interleaved();
        let start = samples.len();
        if count > 262_144 || start + count > max {
            return Err(LIMIT);
        }
        if samples.capacity() < start + count {
            let block = if clip_budget.is_some() {
                count.max(4096)
            } else {
                1 << 20
            };
            samples
                .try_reserve_exact((max - start).min(block))
                .map_err(|_| LIMIT)?;
        }
        samples.resize(start + count, 0.0);
        buffer.copy_to_slice_interleaved::<f32, _>(&mut samples[start..]);
        if !samples[start..].iter().all(|s| s.is_finite()) {
            return Err(INVALID);
        }
    }
    if samples.is_empty() {
        return Err(INVALID);
    }
    Ok(Track {
        samples,
        channels,
        rate: f64::from(rate),
    })
}

fn read_song(path: PathBuf, cancelled: &impl Fn() -> bool) -> Result<Track> {
    if !path.is_absolute() {
        return Err(INVALID);
    }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err(INVALID);
    }
    let bytes = osu_media::read_file(&path, MAX_BYTES)
        .map_err(|_| "Cannot read audio file (64 MiB maximum)")?;

    if cancelled() {
        return Err("Audio cancelled");
    }
    decode(bytes, cancelled)
}

fn open_track(request: Request, state: &Shared, generation: u64) -> Result<(cpal::Stream, f64)> {
    let cancelled = || !state.lock().is_ok_and(|s| s.generation == generation);
    let hits = Hitsounds::prepare(request.waves, request.events, &cancelled)?;
    let track = match request.song {
        Some(Song::File(path)) => read_song(path, &cancelled)?,
        Some(Song::Library(bytes)) => {
            if bytes.len() > MAX_BYTES {
                return Err(LIMIT);
            }
            decode(Arc::unwrap_or_clone(bytes), cancelled)?
        }
        None => Track {
            samples: Vec::new(),
            channels: 1,
            rate: 48_000.0,
        },
    };
    if cancelled() {
        return Err("Audio cancelled");
    }
    let duration = track.duration_ms().max(hits.end_ms);
    let device = cpal::default_host().default_output_device().ok_or(DEVICE)?;
    let output = device.default_output_config().map_err(|_| DEVICE)?;
    let config = output.config();
    if config.channels == 0 || config.sample_rate.0 == 0 {
        return Err(DEVICE);
    }
    let build = Output {
        hits,
        track,
        state: Arc::clone(state),
        generation,
        frame: 0.0,
    };
    let stream = match output.sample_format() {
        cpal::SampleFormat::F32 => build.stream::<f32>(&device, &config),
        cpal::SampleFormat::I16 => build.stream::<i16>(&device, &config),
        cpal::SampleFormat::U16 => build.stream::<u16>(&device, &config),
        cpal::SampleFormat::I32 => build.stream::<i32>(&device, &config),
        _ => return Err(DEVICE),
    }?;
    stream.play().map_err(|_| DEVICE)?;
    Ok((stream, duration))
}

struct Output {
    hits: Hitsounds,
    track: Track,
    state: Shared,
    generation: u64,
    frame: f64,
}

impl Output {
    fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
        mut self,
        device: &cpal::Device,
        config: &cpal::StreamConfig,
    ) -> Result<cpal::Stream> {
        let state = Arc::clone(&self.state);
        let generation = self.generation;
        let channels = usize::from(config.channels);
        let rate = f64::from(config.sample_rate.0);
        device
            .build_output_stream(
                config,
                move |data: &mut [T], _| self.render(data, channels, rate, Instant::now()),
                move |_| {
                    if let Ok(mut s) = state.lock()
                        && s.generation == generation
                    {
                        s.report.status = AudioStatus::Failed(DEVICE);
                    }
                },
                None,
            )
            .map_err(|_| DEVICE)
    }

    fn render<T: cpal::SizedSample + cpal::FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        rate: f64,
        now: Instant,
    ) {
        data.fill(T::from_sample(0.0));
        // Never wait for the UI or hold the transport lock during mixing.
        let Ok(mut state) = self.state.try_lock() else {
            return;
        };
        if state.generation != self.generation || state.report.status != AudioStatus::Ready {
            return;
        }
        let Some(target) = state.target else { return };
        let mut desired = target.time_ms;
        if target.playing {
            desired +=
                now.saturating_duration_since(target.updated).as_secs_f64() * 1000.0 * target.speed;
        }
        let duration = self.track.duration_ms().max(self.hits.end_ms);
        let position = self.frame * 1000.0 / self.track.rate;
        let drift = position - desired.clamp(0.0, duration);
        // A fast clock can pass the nominal end before the last natural-pitch
        // hit decays. Let that voice finish unless the host pauses or seeks.
        let tail = !target.seek && desired >= duration && !self.hits.voices.is_empty();
        let active = target.playing && ((0.0..duration).contains(&desired) || tail);
        if target.seek || !active || (!tail && drift.abs() > 75.0) {
            // Include an event exactly at the requested resume/loop point even
            // when the device starts a few milliseconds after the host tick.
            let start = if target.seek && (desired - target.time_ms) <= 75.0 {
                target.time_ms
            } else {
                desired
            };
            self.hits.seek(start);
            self.frame = desired.clamp(0.0, duration) * self.track.rate / 1000.0;
            if active && !target.seek {
                state.report.corrections += 1;
            }
        }
        state.target = Some(Target {
            seek: false,
            ..target
        });
        state.report.position_ms = self.frame * 1000.0 / self.track.rate;
        state.report.drift_ms = drift;
        state.report.residual_ms = state.report.position_ms - desired.clamp(0.0, duration);
        state.report.observations = state.report.observations.wrapping_add(1);
        if target.seek {
            state.report.applied_seek = state.report.requested_seek;
        }
        let levels = state.levels;
        drop(state);
        if !active {
            return;
        }
        let step = self.track.rate * target.speed / rate;
        let frames = duration * self.track.rate / 1000.0;
        for out in data.chunks_exact_mut(channels) {
            if self.frame >= frames && self.hits.voices.is_empty() {
                break;
            }
            let mut hits = [0.0; 2];
            self.hits
                .mix(self.frame * 1000.0 / self.track.rate, rate, &mut hits);
            if !target.muted {
                let [music_l, music_r] = self.track.stereo(self.frame);
                let left = music_l * levels.music + hits[0] * levels.hits;
                let right = music_r * levels.music + hits[1] * levels.hits;
                if channels == 1 {
                    out[0] = T::from_sample(((left + right) * 0.5).clamp(-1.0, 1.0));
                } else {
                    out[0] = T::from_sample(left.clamp(-1.0, 1.0));
                    out[1] = T::from_sample(right.clamp(-1.0, 1.0));
                }
            }
            self.frame = (self.frame + step).min(frames);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(now: Instant) -> Output {
        let state = State {
            target: Some(Target {
                time_ms: 0.0,
                updated: now,
                playing: true,
                speed: 1.0,
                muted: false,
                seek: false,
            }),
            report: AudioTelemetry {
                status: AudioStatus::Ready,
                duration_ms: 1000.0,
                ..Default::default()
            },
            ..Default::default()
        };
        Output {
            hits: Hitsounds::default(),
            track: Track {
                channels: 1,
                rate: 1000.0,
                samples: vec![0.25; 1000],
            },
            state: Arc::new(Mutex::new(state)),
            generation: 0,
            frame: 0.0,
        }
    }

    #[test]
    fn muted_speed_advances_and_pause_seeks_without_output() {
        let now = Instant::now();
        let mut output = output(now);
        let mut data = [1.0_f32; 8];
        {
            let mut state = output.state.lock().expect("state");
            let target = state.target.as_mut().expect("target");
            target.speed = 1.5;
            target.muted = true;
        }
        output.render(&mut data, 2, 1000.0, now);
        assert_eq!(data, [0.0; 8]);
        assert_eq!(output.frame, 6.0);
        {
            let mut state = output.state.lock().expect("state");
            let target = state.target.as_mut().expect("target");
            target.playing = false;
            target.muted = false;
            target.time_ms = 500.0;
        }
        output.render(&mut data, 2, 1000.0, now);
        assert_eq!(data, [0.0; 8]);
        assert_eq!(output.frame, 500.0);
    }

    #[test]
    fn corrects_drift_and_silences_replaced_track() {
        let now = Instant::now();
        let mut output = output(now);
        let mut data = [0.0_f32; 4];
        output.frame = 90.0;
        output.render(&mut data, 2, 1000.0, now);
        assert_eq!(data, [0.25; 4]);
        assert_eq!(output.frame, 2.0);
        {
            let mut state = output.state.lock().expect("state");
            assert_eq!(state.report.drift_ms, 90.0);
            assert_eq!(state.report.residual_ms, 0.0);
            assert_eq!(state.report.observations, 1);
            assert_eq!(state.report.corrections, 1);
            state.generation += 1;
        }
        output.render(&mut data, 2, 1000.0, now);
        assert_eq!(data, [0.0; 4]);
    }

    #[test]
    fn device_acknowledges_only_the_latest_pending_seek() {
        let now = Instant::now();
        let mut output = output(now);
        {
            let mut state = output.state.lock().expect("mixer");
            state.report.requested_seek = 2;
            let target = state.target.as_mut().expect("target");
            target.time_ms = 300.;
            target.seek = true;
        }
        output.render(&mut [0.0_f32; 4], 2, 1000., now);
        let report = output.state.lock().expect("mixer").report;
        assert_eq!(report.applied_seek, 2);
        assert_eq!(report.drift_ms, -300.);
        assert_eq!(report.residual_ms, 0.);
        assert_eq!(report.corrections, 0);
    }

    // Two mono PCM16 test values, never sent to a device.
    fn wav() -> Vec<u8> {
        b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\x40\0\xc0".to_vec()
    }

    fn event(time_ms: f64) -> HitEvent {
        HitEvent {
            time_ms,
            sample: 0,
            gain: 0.5,
        }
    }

    #[test]
    fn levels_survive_replacement_and_sync_and_scale_active_voices() {
        let mut output = output(Instant::now());
        output.hits = Hitsounds::prepare(vec![wav()], vec![event(0.0)], &|| false).expect("PCM");
        let (wake, rx) = mpsc::sync_channel(1);
        let controller = AudioController {
            state: Arc::clone(&output.state),
            wake,
        };
        controller.levels(0.5, 0.25);
        controller
            .open_with_hitsounds(None, vec![wav()], vec![event(0.0)])
            .expect("queued");
        rx.try_recv().expect("open wake");
        controller.sync(0.0, 1.0, true, false, false);
        let now = {
            let mut state = controller.state.lock().expect("state");
            state.report.status = AudioStatus::Ready;
            output.generation = state.generation;
            state.target.expect("target").updated
        };

        let mut data = [0.0_f32; 2];
        output.render(&mut data, 2, 8000.0, now);
        assert_eq!(data, [0.1875; 2]);

        controller.levels(0.0, 0.5);
        controller.levels(0.0, 0.5);
        output.render(&mut data, 2, 8000.0, now);
        assert_eq!(data, [-0.125; 2]);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn invalid_levels_are_bounded_per_channel() {
        let now = Instant::now();
        let mut output = output(now);
        output.hits = Hitsounds::prepare(vec![wav()], vec![event(0.0)], &|| false).expect("PCM");
        let controller = AudioController {
            state: Arc::clone(&output.state),
            wake: mpsc::sync_channel(1).0,
        };
        let mut data = [0.0_f32; 1];
        controller.levels(2.0, f32::NAN);
        output.render(&mut data, 1, 8000.0, now);
        assert_eq!(data, [0.25]);
        controller.levels(-1.0, 2.0);
        output.render(&mut data, 1, 8000.0, now);
        assert_eq!(data, [-0.25]);
    }

    #[test]
    fn hits_follow_chart_speed_but_keep_clip_rate_and_reset_on_seek() {
        let now = Instant::now();
        let mut output = output(now);
        output.hits =
            Hitsounds::prepare(vec![wav()], vec![event(1.0), event(0.5)], &|| false).expect("PCM");
        output
            .state
            .lock()
            .expect("state")
            .target
            .as_mut()
            .expect("target")
            .speed = 2.0;
        let mut data = [0.0_f32; 5];
        output.render(&mut data, 1, 8000.0, now);
        assert_eq!(data, [0.25, 0.25, 0.5, 0.0, 0.5]);
        assert_eq!(output.hits.voices.len(), 1);
        {
            let mut state = output.state.lock().expect("state");
            let target = state.target.as_mut().expect("target");
            target.seek = true;
            target.time_ms = 0.5;
        }
        output.render(&mut data[..2], 1, 8000.0, now);
        assert_eq!(&data[..2], &[0.5, 0.0]);
    }

    #[test]
    fn dense_chord_caps_voices_without_backlog_or_growth() {
        let mut hits =
            Hitsounds::prepare(vec![wav()], vec![event(0.0); 100_000], &|| false).expect("PCM");
        let capacity = hits.voices.capacity();
        hits.mix(0.0, 8000.0, &mut [0.0; 2]);
        assert_eq!(hits.voices.len(), 24);
        assert_eq!(hits.voices.capacity(), capacity);
        assert_eq!(hits.next, 100_000);
        hits.seek(1.0);
        assert!(hits.voices.is_empty());
        hits.mix(1.0, 8000.0, &mut [0.0; 2]);
        assert!(hits.voices.is_empty());
    }

    #[test]
    fn rejects_oversized_queues_and_decoded_samples() {
        let mut request = Request {
            events: vec![event(1.0)],
            waves: vec![vec![]; 65],
            song: None,
        };
        assert_eq!(request.check_budget(), Err(LIMIT));
        request.waves = vec![vec![0; (1 << 20) + 1]];
        assert_eq!(request.check_budget(), Err(LIMIT));
        request.waves = vec![vec![0; 1 << 20]; 9];
        assert_eq!(request.check_budget(), Err(LIMIT));
        request.waves = vec![wav()];
        request.events = vec![event(0.0); 100_001];
        assert_eq!(request.check_budget(), Err(LIMIT));
        assert_eq!(decode_limited(wav(), &|| false, Some(1)).err(), Some(LIMIT));
    }

    #[test]
    fn clear_cancels_a_queued_mix_and_a_stale_output() {
        let now = Instant::now();
        let mut output = output(now);
        output.hits = Hitsounds::prepare(vec![wav()], vec![event(0.0)], &|| false).expect("PCM");
        let (wake, rx) = mpsc::sync_channel(1);
        let controller = AudioController {
            state: Arc::clone(&output.state),
            wake,
        };
        controller
            .open_with_hitsounds(None, vec![wav()], vec![event(0.0)])
            .expect("queued");
        controller.clear();
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
        assert!(controller.state.lock().expect("state").pending.is_none());
        assert_eq!(
            controller.sync(0.0, 1.0, true, false, false).status,
            AudioStatus::Idle
        );
        let mut data = [1.0_f32; 2];
        output.render(&mut data, 1, 8000.0, now);
        assert_eq!(data, [0.0; 2]);
    }

    #[test]
    fn rejects_invalid_schedules_and_aborts_during_clip_decode() {
        let checks = std::cell::Cell::new(0);
        let cancelled = || {
            checks.set(checks.get() + 1);
            checks.get() == 2
        };
        assert_eq!(
            Hitsounds::prepare(vec![wav()], vec![event(0.0)], &cancelled).err(),
            Some("Audio cancelled")
        );
        assert_eq!(checks.get(), 2);
        for bad in [
            event(f64::NAN),
            event(-1.0),
            HitEvent {
                sample: 1,
                ..event(0.0)
            },
            HitEvent {
                gain: f32::INFINITY,
                ..event(0.0)
            },
        ] {
            assert_eq!(
                Hitsounds::prepare(vec![wav()], vec![bad], &|| false).err(),
                Some(BAD_EVENT)
            );
        }
    }

    #[test]
    fn decoder_rejects_empty_and_truncated_input() {
        for bytes in [Vec::new(), b"RIFF".to_vec(), b"OggS".to_vec()] {
            assert!(decode(bytes, || false).is_err());
        }
    }
}
