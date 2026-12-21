use super::{
    Assets, Level, Map, Output, label, path_key, resources::Events, samples::Samples,
    split_extension,
};
use crate::Asset;
use std::{collections::BTreeMap, io::Cursor, sync::Arc};
use symphonia::core::{
    codecs::audio::well_known::{CODEC_ID_FLAC, CODEC_ID_MP3, CODEC_ID_VORBIS},
    common::Limit,
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

const MULTIPLE: &str = "CheckMultipleAudio";
const USAGE: &str = "CheckAudioUsage";
const FORMAT: &str = "CheckAudioFormat";
const BITRATE: &str = "CheckBitrate";
const SAMPLE_FORMAT: &str = "CheckHitSoundFormat";
const DELAY: &str = "CheckHitSoundDelay";
const IMBALANCE: &str = "CheckHitSoundImbalance";
const LENGTH: &str = "CheckHitSoundLength";
const SILENT: &str = "CheckSilentHitSounds";
pub(super) const SAMPLE_RULES: [&str; 5] = [SAMPLE_FORMAT, DELAY, IMBALANCE, LENGTH, SILENT];

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Codec {
    Mp3,
    Vorbis,
    Wave,
    Flac,
    Other,
}

struct Analysis {
    codec: Codec,
    duration: f64,
    bitrate: f64,
    sample_rate: u32,
    channels: usize,
    peaks: Vec<[f32; 2]>,
}

impl Analysis {
    fn summary(&self) -> String {
        let codec = match self.codec {
            Codec::Mp3 => "MP3",
            Codec::Vorbis => "Ogg Vorbis",
            Codec::Wave => "WAV",
            Codec::Flac => "FLAC",
            Codec::Other => "Audio",
        };
        let channels = if self.channels == 2 { "stereo" } else { "mono" };
        let duration = if self.duration < 1000. {
            format!("{:.1} ms", self.duration)
        } else {
            let seconds = (self.duration / 1000.).round() as u64;
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        let khz = f64::from(self.sample_rate) / 1000.;
        format!(
            "{codec} · {duration} · {:.0} kbps · {khz} kHz {channels}",
            self.bitrate
        )
    }
}

#[derive(Debug)]
enum Failure {
    Incomplete,
    Invalid,
    Limit,
    Unsupported,
}

struct Budget<'a> {
    remaining: usize,
    packets: usize,
    cancelled: &'a dyn Fn() -> bool,
}

pub(super) fn check(
    maps: &[Map],
    assets: &mut Assets<'_>,
    events: &Events,
    sounds: &Samples,
    out: &mut Output,
    cancelled: &dyn Fn() -> bool,
) {
    let mut budget = Budget {
        remaining: 32_000_000,
        packets: 250_000,
        cancelled,
    };
    for id in SAMPLE_RULES
        .into_iter()
        .chain([MULTIPLE, FORMAT, BITRATE, USAGE])
    {
        out.ran(id, None);
    }
    let mut groups = BTreeMap::<String, Vec<&Map>>::new();
    for map in maps {
        let key = path_key(map.get("AudioFilename"));
        if assets.mark(&key).is_none() {
            if key.is_empty() || !out.partial {
                let index = out.issues.len();
                out.issue(
                    MULTIPLE,
                    None,
                    Level::Problem,
                    None,
                    if key.is_empty() {
                        format!("{} has no main audio filename.", map.file)
                    } else {
                        format!("{} refers to missing audio ({key}).", map.file)
                    },
                );
                out.target(index, &map.file);
            } else {
                out.skip(
                    MULTIPLE,
                    None,
                    "The partial file list cannot confirm the missing soundtrack.",
                );
            }
        } else {
            groups.entry(key).or_default().push(map);
        }
    }
    if groups.is_empty() {
        for id in [FORMAT, BITRATE, USAGE] {
            out.skip(id, None, "No main audio file was available.");
        }
    }
    for (key, members) in &groups {
        if cancelled() {
            return;
        }
        let file = assets.by_name[key];
        if groups.len() > 1 {
            let names = members
                .iter()
                .map(|m| label(m))
                .collect::<Vec<_>>()
                .join(", ");
            out.issue(
                MULTIPLE,
                None,
                Level::Problem,
                None,
                format!(
                    "Use one soundtrack throughout the set. {} is assigned to {names}.",
                    file.name
                ),
            );
        }
        match analyze(file, false, &mut budget) {
            Ok(track) => {
                let name = &file.name;
                out.media.insert(file.name.clone(), track.summary());
                let ext = split_extension(key).1;
                match track.codec {
                    Codec::Mp3 if ext != "mp3" => out.issue(
                        FORMAT,
                        None,
                        Level::Warning,
                        None,
                        format!("{name} contains MP3 audio. Give it an .mp3 extension."),
                    ),
                    Codec::Vorbis if ext != "ogg" => out.issue(
                        FORMAT,
                        None,
                        Level::Warning,
                        None,
                        format!("{name} contains Vorbis audio. Give it an .ogg extension."),
                    ),
                    Codec::Mp3 | Codec::Vorbis => {}
                    _ => out.issue(
                        FORMAT,
                        None,
                        Level::Problem,
                        None,
                        format!("Encode {name} as MP3 or Ogg Vorbis."),
                    ),
                }
                let upper = if track.codec == Codec::Vorbis {
                    208.
                } else {
                    192.
                };
                let rate = track.bitrate.round_ties_even();
                if !(128.0..=upper).contains(&rate) {
                    out.issue(
                        BITRATE,
                        None,
                        Level::Problem,
                        None,
                        format!("{name} averages {rate:.0} kbps. Use 128–{upper:.0} kbps."),
                    );
                }
                let end = members
                    .iter()
                    .filter_map(|m| m.objects.last())
                    .map(|o| o.end)
                    .fold(0., f64::max);
                if end <= track.duration * 0.8 {
                    let note = if events.shared
                        || members.iter().any(|m| events.visual.contains(&m.index))
                    {
                        "Check whether the video or storyboard uses this ending."
                    } else {
                        "Consider trimming the ending."
                    };
                    let unused = 100. * (1. - end / track.duration);
                    out.issue(
                        USAGE,
                        None,
                        Level::Warning,
                        None,
                        format!(
                            "The final {unused:.2}% of {name} plays after the last object. {note}"
                        ),
                    );
                }
            }
            Err(err) => failure([FORMAT, BITRATE, USAGE], file, err, out),
        }
    }
    for (key, usage) in sounds {
        if cancelled() {
            return;
        }
        let file = assets.by_name[key];
        let name = &file.name;
        if file.size == 44
            && file.bytes.as_deref().is_some_and(|d| {
                d.len() == 44
                    && d.starts_with(b"RIFF")
                    && d.get(8..12) == Some(b"WAVE")
                    && d.get(36..) == Some(b"data\0\0\0\0")
            })
        {
            out.media.insert(name.clone(), "WAV · blank sample".into());
            continue;
        }
        let track = match analyze(file, true, &mut budget) {
            Ok(track) => track,
            Err(err) => {
                failure(
                    SAMPLE_RULES.into_iter().filter(|&id| {
                        (id != DELAY || usage.active.is_some()) && (id != SILENT || file.size != 0)
                    }),
                    file,
                    err,
                    out,
                );
                continue;
            }
        };
        out.media.insert(name.clone(), track.summary());
        let ext = split_extension(key).1;
        match track.codec {
            Codec::Mp3 if usage.active.is_some()=>out.issue(
                SAMPLE_FORMAT,None,Level::Problem,usage.active,
                format!("Convert active sample {name} from MP3 to WAV or Ogg Vorbis to avoid encoder delay.")),
            Codec::Wave|Codec::Vorbis if !matches!(ext,"wav"|"ogg")=>out.issue(
                SAMPLE_FORMAT,None,Level::Warning,None,
                format!("Use a .wav or .ogg extension for {name}.")),
            Codec::Other|Codec::Flac=>out.issue(
                SAMPLE_FORMAT,None,Level::Warning,None,
                format!("Use WAV or Ogg Vorbis for {name}.")),
            _=>{}
        }
        if track.duration > 0. && track.duration < 25. {
            out.issue(
                LENGTH,
                None,
                Level::Problem,
                None,
                format!("{name} lasts {:.2} ms. Use at least 25 ms.", track.duration),
            );
        }
        let mut sums = [0., 0.];
        let mut peak = 0_f32;
        for &[left, right] in &track.peaks {
            sums[0] += left;
            sums[1] += right;
            peak = peak.max(left).max(right);
        }
        if peak < 0.01 && file.size != 44 {
            out.issue(SILENT,None,Level::Problem,None,format!("{name} is effectively silent. Use the standard blank WAV for intentional silence."));
        }
        if let Some(time) = usage.active
            && peak > 0.
        {
            let (delay, pure) = onset(&track.peaks);
            let level = if pure >= 5 {
                Level::Problem
            } else if delay + pure >= 5 {
                Level::Warning
            } else {
                Level::Minor
            };
            if delay > 0 {
                // Only the gradual-attack warning cites an example hit object.
                // A silent lead-in or a brief delay concerns the sample itself.
                let at = (level == Level::Warning).then_some(time);
                let message = if pure >= 5 {
                    format!("{name} starts with {pure} ms of near silence.")
                } else {
                    format!(
                        "{name} takes {delay} ms to reach its attack, including {pure} ms of near silence."
                    )
                };
                out.issue(DELAY, None, level, at, message);
            }
        }
        if track.channels == 2 && !track.peaks.is_empty() {
            let [left, right] = sums;
            if left == 0. || right == 0. {
                let side = if left < right { "left" } else { "right" };
                out.issue(
                    IMBALANCE,
                    None,
                    Level::Warning,
                    None,
                    format!("The {side} channel of {name} is silent."),
                );
            } else {
                let ratio = left.max(right) / left.min(right);
                if ratio >= 2. {
                    let side = if left > right { "left" } else { "right" };
                    let score = 14. / f64::from(ratio);
                    let level = if usage.frequent(score, 10_000.) {
                        Level::Warning
                    } else {
                        Level::Minor
                    };
                    out.issue(
                        IMBALANCE,
                        None,
                        level,
                        usage.timestamp(score),
                        format!("{name} is stronger on the {side} channel ({ratio:.1}×)."),
                    );
                }
            }
        }
    }
}

fn failure(
    ids: impl IntoIterator<Item = &'static str>,
    file: &Asset,
    err: Failure,
    out: &mut Output,
) {
    let name = &file.name;
    for id in ids {
        match err {
            Failure::Invalid => out.issue(
                id,
                None,
                Level::Error,
                None,
                format!("Could not decode {name}. Check the audio data."),
            ),
            Failure::Limit => out.skip(id, None, "Audio analysis reached its decoding limit."),
            Failure::Incomplete => out.skip(
                id,
                None,
                format!("Complete audio data for {name} was unavailable."),
            ),
            Failure::Unsupported => out.skip(
                id,
                None,
                format!("The audio codec or channel layout of {name} is unsupported."),
            ),
        }
    }
}

fn onset(peaks: &[[f32; 2]]) -> (usize, usize) {
    let target = peaks.iter().map(|p| p[0] + p[1]).fold(0., f32::max) * 0.5;
    let (mut delay, mut pure) = (0, 0);
    let mut level = 0.;
    while delay + pure < peaks.len() {
        level += peaks[delay][0] + peaks[delay][1];
        if level >= target {
            break;
        }
        level *= 0.95;
        if level < 0.001 {
            level = 0.;
            pure += 1;
        }
        delay += 1;
    }
    (delay, pure)
}

/// Validate a short custom hitsound with the same bounded decoder as mapset samples.
/// This checks actual samples as well as metadata before handing data to a webview.
pub fn valid_skin_sample(bytes: &[u8]) -> bool {
    if bytes.len() > 512 * 1024 {
        return false;
    }
    let asset = Asset {
        size: bytes.len() as u64,
        bytes: Some(Arc::from(bytes)),
        ..Asset::default()
    };
    let mut budget = Budget {
        remaining: 960_000,
        packets: 4096,
        cancelled: &|| false,
    };
    analyze(&asset, true, &mut budget).is_ok_and(|a| a.duration <= 5000. && a.peaks.len() <= 5000)
}

/// Return 300 absolute peaks in [0, 1] across the chart's duration in milliseconds.
/// Chart time zero corresponds to `offset_ms` in the recording. Uncovered time is silent.
/// Takes ownership of compressed audio and retains only one decoded packet at a time.
/// Invalid or unsupported input, exhausted decoding budgets and cancellation return `None`.
pub fn waveform(
    bytes: Vec<u8>,
    duration_ms: f64,
    offset_ms: f64,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<f32>> {
    if bytes.len() > 32 << 20
        || !duration_ms.is_finite()
        || duration_ms <= 0.
        || !offset_ms.is_finite()
        || cancelled()
    {
        return None;
    }
    let mut budget = Budget {
        remaining: 128_000_000,
        packets: 100_000,
        cancelled,
    };
    let mut peaks = vec![0.; 300];
    let mode = Decode::Waveform {
        duration_ms,
        offset_ms,
        peaks: &mut peaks,
    };
    decode(bytes, mode, &mut budget).ok()?;
    (!cancelled()).then_some(peaks)
}

enum Decode<'a> {
    Track,
    Sample,
    Waveform {
        duration_ms: f64,
        offset_ms: f64,
        peaks: &'a mut [f32],
    },
}

fn analyze(file: &Asset, sample: bool, budget: &mut Budget<'_>) -> Result<Analysis, Failure> {
    let bytes = file
        .bytes
        .as_ref()
        .filter(|b| b.len() as u64 == file.size)
        .ok_or(Failure::Incomplete)?;
    if bytes.len() > 16 * 1024 * 1024 || budget.packets == 0 || sample && budget.remaining == 0 {
        return Err(Failure::Limit);
    }
    let mode = if sample {
        Decode::Sample
    } else {
        Decode::Track
    };
    decode(Arc::clone(bytes), mode, budget)
}

fn decode(
    bytes: impl AsRef<[u8]> + Send + Sync + 'static,
    mut mode: Decode<'_>,
    budget: &mut Budget<'_>,
) -> Result<Analysis, Failure> {
    let wave = bytes.as_ref().starts_with(b"RIFF") && bytes.as_ref().get(8..12) == Some(b"WAVE");
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let metadata = MetadataOptions::default()
        .limit_tag_bytes(Limit::Maximum(65_536))
        .limit_visual_bytes(Limit::Maximum(0));
    let mut reader = symphonia::default::get_probe()
        .probe(&Hint::new(), source, Default::default(), metadata)
        .map_err(|_| Failure::Invalid)?;
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or(Failure::Invalid)?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(Failure::Unsupported)?;
    let codec = match params.codec {
        CODEC_ID_MP3 => Codec::Mp3,
        CODEC_ID_VORBIS => Codec::Vorbis,
        CODEC_ID_FLAC => Codec::Flac,
        _ if wave => Codec::Wave,
        _ => Codec::Other,
    };
    let rate = params
        .sample_rate
        .filter(|r| (1000..=192_000).contains(r))
        .ok_or(Failure::Unsupported)?;
    let channels = params
        .channels
        .as_ref()
        .map(|c| c.count())
        .filter(|c| (1..=2).contains(c))
        .ok_or(Failure::Unsupported)?;
    if params.max_frames_per_packet.is_some_and(|n| n > 131_072) {
        return Err(Failure::Limit);
    }
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &Default::default())
        .map_err(|_| Failure::Unsupported)?;
    let id = track.id;
    let mut decoded = 0_u64;
    let mut frames = 0_u64;
    let mut encoded = 0_u64;
    let mut peaks: Vec<[f32; 2]> = Vec::new();
    let mut scratch = Vec::<f32>::new();
    let metadata_only = matches!(mode, Decode::Track);
    'packets: while let Some(packet) = reader.next_packet().map_err(|_| Failure::Invalid)? {
        if (budget.cancelled)() {
            return Err(Failure::Limit);
        }
        budget.packets = budget.packets.checked_sub(1).ok_or(Failure::Limit)?;
        if packet.track_id != id {
            continue;
        }
        if packet.data.len() > 2 * 1024 * 1024 || packet.dur.get() > 131_072 {
            return Err(Failure::Limit);
        }
        encoded = encoded
            .checked_add(packet.data.len() as u64)
            .ok_or(Failure::Limit)?;
        frames = frames.checked_add(packet.dur.get()).ok_or(Failure::Limit)?;
        // Validate a packet of the main track and use all packet durations and
        // payload sizes for VBR when only checking the track's metadata.
        if metadata_only && decoded > 0 {
            continue;
        }
        let buffer = decoder.decode(&packet).map_err(|_| Failure::Invalid)?;
        if buffer.spec().rate() != rate || buffer.spec().channels().count() != channels {
            return Err(Failure::Unsupported);
        }
        let count = buffer.samples_interleaved();
        if count > 262_144 {
            return Err(Failure::Limit);
        }
        if metadata_only {
            decoded += buffer.frames() as u64;
            continue;
        }
        budget.remaining = budget.remaining.checked_sub(count).ok_or(Failure::Limit)?;
        scratch.resize(count, 0.);
        buffer.copy_to_slice_interleaved::<f32, _>(&mut scratch);
        if let Decode::Waveform {
            duration_ms,
            offset_ms,
            peaks,
        } = &mut mode
        {
            for frame in scratch.chunks_exact(channels) {
                let time = decoded as f64 * 1000. / f64::from(rate) - *offset_ms;
                decoded += 1;
                if time >= *duration_ms {
                    break 'packets;
                }
                if time < 0. {
                    continue;
                }
                let bucket = (time * peaks.len() as f64 / *duration_ms) as usize;
                if let Some(peak) = peaks.get_mut(bucket) {
                    for &value in frame {
                        if !value.is_finite() {
                            return Err(Failure::Invalid);
                        }
                        *peak = peak.max(value.abs().min(1.));
                    }
                }
            }
            continue;
        }
        for frame in scratch.chunks_exact(channels) {
            // The first frame of each bucket is floor(ms * sample_rate / 1000).
            let ms = ((decoded + 1) * 1000 - 1) / u64::from(rate);
            if ms >= 120_000 {
                return Err(Failure::Limit);
            }
            if ms as usize == peaks.len() {
                peaks.push([0.; 2]);
            }
            let levels = peaks.last_mut().ok_or(Failure::Invalid)?;
            for (dst, &v) in levels.iter_mut().zip(frame) {
                if !v.is_finite() {
                    return Err(Failure::Invalid);
                }
                *dst = dst.max(v.abs());
            }
            decoded += 1;
        }
    }
    if decoded == 0 || encoded == 0 {
        return Err(Failure::Invalid);
    }
    let frames = if metadata_only {
        frames.max(decoded)
    } else {
        decoded
    };
    let duration = frames as f64 * 1000. / f64::from(rate);
    if matches!(mode, Decode::Sample) {
        peaks.truncate((frames * 1000 / u64::from(rate)) as usize);
    }
    Ok(Analysis {
        codec,
        duration,
        sample_rate: rate,
        bitrate: encoded as f64 * 8. / duration,
        channels,
        peaks,
    })
}

#[cfg(test)]
mod waveform_tests {
    use super::*;
    use std::cell::Cell;

    // Two stereo frames per millisecond, 16-bit little-endian PCM.
    fn song() -> Vec<u8> {
        let mut data = b"RIFF".to_vec();
        let mut frames = [[0_i16; 2]; 606];
        frames[0][0] = 8192;
        frames[4][1] = -8192;
        frames[5][0] = -16384;
        frames[62][1] = i16::MIN;
        frames[603][0] = 8192;
        frames[604][1] = i16::MIN;
        let len = frames.len() as u32 * 4;
        data.extend((36 + len).to_le_bytes());
        data.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        data.extend(2000_u32.to_le_bytes());
        data.extend(8000_u32.to_le_bytes());
        data.extend(b"\x04\0\x10\0data");
        data.extend(len.to_le_bytes());
        data.extend(frames.into_iter().flatten().flat_map(i16::to_le_bytes));
        data
    }

    #[test]
    fn aligns_stereo_peaks_clips_the_chart_end_and_pads_uncovered_time() {
        let mut expected = vec![0.; 300];
        expected[0] = 0.5;
        expected[29] = 1.;
        expected[299] = 0.25;
        assert_eq!(waveform(song(), 300., 2., &|| false), Some(expected));
        let mut expected = vec![0.; 300];
        expected[1] = 0.25;
        expected[2] = 0.5;
        expected[16] = 1.;
        expected[151] = 0.25;
        expected[152] = 1.;
        assert_eq!(waveform(song(), 600., -2., &|| false), Some(expected));
    }

    #[test]
    fn rejects_invalid_timing_corrupt_audio_and_interrupted_decoding() {
        assert!(waveform(song(), 0., 0., &|| false).is_none());
        assert!(waveform(song(), f64::INFINITY, 0., &|| false).is_none());
        assert!(waveform(song(), 1., f64::NAN, &|| false).is_none());
        assert!(waveform(b"RIFF....WAVE".to_vec(), 100., 0., &|| false).is_none());
        let started = Cell::new(false);
        assert!(waveform(song(), 300., 0., &|| started.replace(true)).is_none());
        assert!(started.get());
    }

    #[test]
    fn returns_no_partial_waveform_when_either_budget_runs_out() {
        for (remaining, packets) in [(0, 100), (5000, 0)] {
            let mut budget = Budget {
                remaining,
                packets,
                cancelled: &|| false,
            };
            let mode = Decode::Waveform {
                duration_ms: 300.,
                offset_ms: 0.,
                peaks: &mut [0.; 300],
            };
            assert!(matches!(
                decode(song(), mode, &mut budget),
                Err(Failure::Limit)
            ));
        }
    }
}
