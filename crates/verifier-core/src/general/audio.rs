use super::{
    Assets, Level, Map, Output, label, path_key, resources::Events, samples::Samples,
    split_extension,
};
use crate::Asset;
use oxideav_gsm::{DecoderState, MSGSM_BLOCK_LEN, MSGSM_BLOCK_SAMPLES, UnpackedFrame};
use std::{collections::BTreeMap, io::Cursor, sync::Arc};
use symphonia::core::{
    checksum::Crc32,
    codecs::audio::AudioCodecParameters,
    codecs::audio::well_known::{
        CODEC_ID_ADPCM_IMA_WAV, CODEC_ID_ADPCM_MS, CODEC_ID_FLAC, CODEC_ID_MP3, CODEC_ID_VORBIS,
    },
    common::Limit,
    formats::{TrackType, probe::Hint},
    io::{MediaSourceStream, Monitor},
    meta::MetadataOptions,
};

mod spectrum;
pub(crate) use spectrum::Spectrum;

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
    let mut inspector = spectrum::Inspector::new(cancelled);
    for id in SAMPLE_RULES
        .into_iter()
        .chain([MULTIPLE, FORMAT, BITRATE, USAGE])
    {
        out.ran(id, None);
    }
    let mut groups = BTreeMap::<String, Vec<&Map>>::new();
    for map in maps {
        let key = path_key(map.get("AudioFilename"));
        if !assets.mark(&key, super::Origin::Difficulty(map.index)) {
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
                if !assets.ambiguous.contains(key)
                    && let Some(bytes) = file.bytes.as_ref()
                {
                    out.spectra.insert(name.clone(), inspector.analyze(bytes));
                }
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

const MAX_SKIN_SOUND_BYTES: usize = 16 << 20;
const MAX_PCM_VALUES: usize = (MAX_SKIN_SOUND_BYTES - 44) / 2;

/// Convert a supported skin sound to PCM16 WAV for webviews with limited codecs.
///
/// Reads only the supplied bytes and limits both input and decoded output to
/// 16 MiB. Use a five-second limit for loaded gameplay samples and a longer
/// limit for individual audition or editing. Only mono and stereo are admitted.
/// Empty data with a recognized legacy WAV mute header becomes one silent frame.
/// Invalid data, exhausted limits and unsupported codecs return `None`.
///
/// ```
/// assert!(verifier_core::skin_sound_wave(Vec::new(), 5.).is_none());
/// ```
pub fn skin_sound_wave(bytes: Vec<u8>, max_seconds: f64) -> Option<Vec<u8>> {
    if bytes.len() > MAX_SKIN_SOUND_BYTES || !(0. ..=120.).contains(&max_seconds) {
        return None;
    }
    let mut input = bytes.as_slice();
    if let Some((fmt, data)) = riff_audio(&bytes) {
        let format = u16::from_le_bytes(fmt[0..2].try_into().ok()?);
        let channels = u16::from_le_bytes(fmt[2..4].try_into().ok()?);
        let rate = u32::from_le_bytes(fmt[4..8].try_into().ok()?);
        if !(1000..=192_000).contains(&rate) {
            return None;
        }
        if format == 1 && data.is_empty() && (1..=2).contains(&channels) {
            return Some(mute_wave(rate, channels));
        }
        if format == 0x31 && channels == 1 {
            return gsm_wave(fmt, data, rate, max_seconds);
        }
        // Some older WAV encoders wrap a complete Ogg/Vorbis stream in the
        // data chunk. Let the same bounded Ogg reader validate it directly.
        if format == 0x674f && data.starts_with(b"OggS") {
            input = data;
        }
    }
    if let Some((rate, channels)) = empty_vorbis(input).or_else(|| empty_mp3_info(input)) {
        return Some(mute_wave(rate, channels));
    }
    let mut budget = Budget {
        remaining: MAX_PCM_VALUES,
        packets: 20_000,
        cancelled: &|| false,
    };
    let mut output = vec![0; 44];
    let analysis = decode(
        input,
        Decode::PcmWave {
            output: &mut output,
            max_seconds,
        },
        &mut budget,
    )
    .ok()?;
    write_wave_header(&mut output, analysis.sample_rate, analysis.channels as u16);
    Some(output)
}

fn mute_wave(rate: u32, channels: u16) -> Vec<u8> {
    let mut output = vec![0; 44 + usize::from(channels) * 2];
    write_wave_header(&mut output, rate, channels);
    output
}

/// Recognize a fully formed Vorbis configuration ending before its first
/// audio packet. FFmpeg writes just two complete pages for zero duration.
fn empty_vorbis(bytes: &[u8]) -> Option<(u32, u16)> {
    let serial = bytes.get(14..18)?;
    let (table, ident, rest) = ogg_page(bytes, serial, 0, 2)?;
    let (headers, header_data, tail) = ogg_page(rest, serial, 1, 0)?;
    if table != [30] || !ident.starts_with(b"\x01vorbis") {
        return None;
    }
    // The middle page contains the complete comment and setup packets.
    let mut ends = headers
        .iter()
        .enumerate()
        .filter_map(|(i, &size)| (size < 255).then_some(i));
    let (comment_end, setup_end) = (ends.next()?, ends.next()?);
    if setup_end != headers.len() - 1 || ends.next().is_some() {
        return None;
    }
    let comment_size = headers[..=comment_end]
        .iter()
        .map(|&value| usize::from(value))
        .sum();
    let (comment, setup) = header_data.split_at_checked(comment_size)?;
    let vendor = vorbis_comment(comment)?;
    if !setup.starts_with(b"\x05vorbis") {
        return None;
    }
    if tail.is_empty() {
        let version = vendor.strip_prefix("Lavf")?;
        if version.is_empty()
            || !version
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            return None;
        }
    } else {
        let (table, packet, rest) = ogg_page(tail, serial, 2, 4)?;
        if !(table.is_empty() && packet.is_empty() && rest.is_empty()) {
            return None;
        }
    }
    let rate = u32::from_le_bytes(ident[12..16].try_into().ok()?);
    let channels = u16::from(ident[11]);
    if !(1000..=192_000).contains(&rate) || !(1..=2).contains(&channels) {
        return None;
    }
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_VORBIS)
        .with_extra_data([ident, setup].concat().into_boxed_slice());
    symphonia::default::get_codecs()
        .make_audio_decoder(&params, &Default::default())
        .ok()?;
    Some((rate, channels))
}

fn ogg_page<'a>(
    bytes: &'a [u8],
    serial: &[u8],
    seq: u32,
    flags: u8,
) -> Option<(&'a [u8], &'a [u8], &'a [u8])> {
    let (head, after_header) = bytes.split_at_checked(27)?;
    let granule = u64::from_le_bytes(head[6..14].try_into().ok()?);
    if !head.starts_with(b"OggS\0")
        || head[5] != flags
        || &head[14..18] != serial
        || (granule != 0 && !(flags == 4 && granule == u64::MAX))
        || u32::from_le_bytes(head[18..22].try_into().ok()?) != seq
    {
        return None;
    }
    let (table, after_table) = after_header.split_at_checked(usize::from(head[26]))?;
    let packet_size = table.iter().map(|&value| usize::from(value)).sum();
    let (packet, next) = after_table.split_at_checked(packet_size)?;
    let mut crc = Crc32::new(0);
    crc.process_buf_bytes(&head[..22]);
    crc.process_buf_bytes(&[0; 4]);
    crc.process_buf_bytes(&head[26..]);
    crc.process_buf_bytes(table);
    crc.process_buf_bytes(packet);
    (crc.crc() == u32::from_le_bytes(head[22..26].try_into().ok()?))
        .then_some((table, packet, next))
}

fn vorbis_comment(packet: &[u8]) -> Option<&str> {
    fn word(bytes: &mut &[u8]) -> Option<usize> {
        let (size, tail) = bytes.split_at_checked(4)?;
        *bytes = tail;
        Some(u32::from_le_bytes(size.try_into().ok()?) as usize)
    }
    fn string<'a>(bytes: &mut &'a [u8]) -> Option<&'a str> {
        let size = word(bytes)?;
        let (value, tail) = bytes.split_at_checked(size)?;
        *bytes = tail;
        std::str::from_utf8(value).ok()
    }
    let mut rest = packet.strip_prefix(b"\x03vorbis")?;
    let vendor = string(&mut rest)?;
    let count = word(&mut rest)?;
    if count > rest.len() / 4 {
        return None;
    }
    for _ in 0..count {
        let (name, _) = string(&mut rest)?.split_once('=')?;
        if name.is_empty() || !name.bytes().all(|byte| (0x20..=0x7d).contains(&byte)) {
            return None;
        }
    }
    (rest == [1]).then_some(vendor)
}

/// FFmpeg can write a single MPEG Layer III metadata frame with zero
/// recorded frames. Recognize the exact Info layout without guessing from
/// an ID3 tag, an audio frame, or an incomplete file.
fn empty_mp3_info(bytes: &[u8]) -> Option<(u32, u16)> {
    const MPEG1_KBPS: [u32; 14] = [
        32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const MPEG2_KBPS: [u32; 14] = [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let frames = if bytes.starts_with(b"ID3") {
        let (tag, rest) = bytes.split_at_checked(10)?;
        if !matches!(tag[3..6], [3 | 4, 0, 0]) || tag[6..].iter().any(|&byte| byte > 127) {
            return None;
        }
        let size = tag[6..]
            .iter()
            .fold(0, |size, &byte| (size << 7) | usize::from(byte));
        if size > 65_536 {
            return None;
        }
        rest.get(size..)?
    } else {
        bytes
    };
    let &[sync, version, rates, mode] = frames.first_chunk::<4>()?;
    if sync != 0xff || (version & 0xe7) != 0xe3 || mode & 3 == 2 {
        return None;
    }
    let (divisor, row, coefficient) = match (version >> 3) & 3 {
        3 => (1, &MPEG1_KBPS, 144_000),
        2 => (2, &MPEG2_KBPS, 72_000),
        0 => (4, &MPEG2_KBPS, 72_000),
        _ => return None,
    };
    let kbps = *row.get(usize::from(rates >> 4).checked_sub(1)?)?;
    let rate = [44_100, 48_000, 32_000].get(usize::from((rates >> 2) & 3))? / divisor;
    let frame_size = (coefficient * kbps / rate) as usize + usize::from((rates >> 1) & 1);
    if frames.len() != frame_size {
        return None;
    }
    let mono = mode >> 6 == 3;
    let side_size = match (divisor == 1, mono) {
        (true, true) | (false, false) => 17,
        (true, false) => 32,
        (false, true) => 9,
    };
    let (side, payload) = frames[4..].split_at_checked(side_size)?;
    if side.iter().any(|&byte| byte != 0) {
        return None;
    }
    let (info, rest) = payload.split_at_checked(120)?;
    if &info[..12] != b"Info\0\0\0\x0f\0\0\0\0"
        || u32::from_be_bytes(info[12..16].try_into().ok()?) as usize != frame_size
        || info[16..116].iter().any(|&byte| byte != 0)
        || u32::from_be_bytes(info[116..120].try_into().ok()?) > 100
    {
        return None;
    }
    let (encoder, padding) = rest.split_at_checked(36)?;
    if !encoder.starts_with(b"Lavc")
        || !encoder[4..9]
            .iter()
            .all(|&byte| byte.is_ascii_digit() || byte == b'.')
        || u32::from_be_bytes(encoder[28..32].try_into().ok()?) as usize != frame_size
        || padding.iter().any(|&byte| byte != 0)
    {
        return None;
    }
    Some((rate, if mono { 1 } else { 2 }))
}

/// Find the format and data chunks, skipping RIFF padding and metadata.
fn riff_audio(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let header = bytes.get(..12)?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
        return None;
    }
    let mut rest = bytes.get(12..)?;
    let (mut format, mut data) = (None, None);
    while let Some((header, payload)) = rest.split_at_checked(8) {
        let size = u32::from_le_bytes(header[4..].try_into().ok()?) as usize;
        // Legacy skins commonly store an otherwise valid PCM header that
        // advertises data which was replaced with one zero byte to mute it.
        if &header[..4] == b"data" && bytes.len() == 45 && payload == [0] {
            data = Some(&[][..]);
            break;
        }
        let (chunk, next) = payload.split_at_checked(size)?;
        match &header[..4] {
            b"fmt " if chunk.len() >= 16 => format = Some(chunk),
            b"data" => data = Some(chunk),
            _ => (),
        }
        if format.is_some() && data.is_some() {
            break;
        }
        rest = next.get(size % 2..)?;
    }
    Some((format?, data?))
}

fn gsm_wave(format: &[u8], data: &[u8], rate: u32, max_seconds: f64) -> Option<Vec<u8>> {
    let block_size = u16::from_le_bytes(format.get(12..14)?.try_into().ok()?);
    let samples_per_block = u16::from_le_bytes(format.get(18..20)?.try_into().ok()?);
    if usize::from(block_size) != MSGSM_BLOCK_LEN
        || usize::from(samples_per_block) != MSGSM_BLOCK_SAMPLES
        || data.is_empty()
        || !data.len().is_multiple_of(MSGSM_BLOCK_LEN)
    {
        return None;
    }
    let count = (data.len() / MSGSM_BLOCK_LEN).checked_mul(MSGSM_BLOCK_SAMPLES)?;
    if count > MAX_PCM_VALUES || count as f64 > max_seconds * f64::from(rate) {
        return None;
    }
    let mut output = Vec::with_capacity(44 + count * 2);
    output.resize(44, 0);
    let mut decoder = DecoderState::new();
    for block in data.as_chunks::<MSGSM_BLOCK_LEN>().0 {
        let (first, second) = UnpackedFrame::pair_from_msgsm_block(block).ok()?;
        for frame in [first, second] {
            for value in decoder.decode_frame_with_homing(&frame) {
                output.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    write_wave_header(&mut output, rate, 1);
    Some(output)
}

fn write_wave_header(bytes: &mut [u8], rate: u32, channels: u16) {
    let count = bytes.len() as u32 - 44;
    bytes[..4].copy_from_slice(b"RIFF");
    bytes[4..8].copy_from_slice(&(36 + count).to_le_bytes());
    bytes[8..20].copy_from_slice(b"WAVEfmt \x10\0\0\0");
    bytes[20..22].copy_from_slice(&1_u16.to_le_bytes());
    bytes[22..24].copy_from_slice(&channels.to_le_bytes());
    bytes[24..28].copy_from_slice(&rate.to_le_bytes());
    bytes[28..32].copy_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
    bytes[32..34].copy_from_slice(&(2 * channels).to_le_bytes());
    bytes[34..40].copy_from_slice(b"\x10\0data");
    bytes[40..44].copy_from_slice(&count.to_le_bytes());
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
    waveform_peaks(bytes, duration_ms, offset_ms, 300, cancelled)
}

/// Sample a bounded chart-aligned envelope for replay alignment. Even a long
/// track retains at most 240 KiB of peaks and one decoded packet.
/// Pass 1..=60_000 buckets. Invalid dimensions, unsupported audio, exhausted
/// decode budgets and cancellation return `None`.
///
/// # Examples
///
/// ```
/// use verifier_core::waveform_peaks;
/// assert!(waveform_peaks(Vec::new(), 5000., 0., 500, &|| false).is_none());
/// ```
pub fn waveform_peaks(
    bytes: Vec<u8>,
    duration_ms: f64,
    offset_ms: f64,
    buckets: usize,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<f32>> {
    if bytes.len() > 32 << 20
        || !(1..=60_000).contains(&buckets)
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
    let mut peaks = vec![0.; buckets];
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
    Spectrum(&'a mut Vec<f32>),
    Sample,
    PcmWave {
        output: &'a mut Vec<u8>,
        max_seconds: f64,
    },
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
    bytes: impl AsRef<[u8]> + Send + Sync,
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
    // Legacy ADPCM support here is for skin sounds. Preserve the verifier's
    // existing audio format policy and analysis results.
    if matches!(params.codec, CODEC_ID_ADPCM_MS | CODEC_ID_ADPCM_IMA_WAV)
        && !matches!(mode, Decode::PcmWave { .. })
    {
        return Err(Failure::Unsupported);
    }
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
        if let Decode::Spectrum(samples) = &mut mode {
            let limit = spectrum::MAX_FRAMES * channels;
            let take = count.min(limit - samples.len());
            if scratch[..take].iter().any(|v| !v.is_finite()) {
                return Err(Failure::Invalid);
            }
            samples.extend_from_slice(&scratch[..take]);
            decoded += (take / channels) as u64;
            if samples.len() == limit {
                break 'packets;
            }
            continue;
        }
        if let Decode::PcmWave {
            output,
            max_seconds,
        } = &mut mode
        {
            decoded += buffer.frames() as u64;
            if decoded as f64 > *max_seconds * f64::from(rate) {
                return Err(Failure::Limit);
            }
            output.reserve(count * 2);
            for &value in &scratch {
                if !value.is_finite() {
                    return Err(Failure::Invalid);
                }
                let value = (value.clamp(-1., 1.) * 32768.).round() as i16;
                output.extend_from_slice(&value.to_le_bytes());
            }
            continue;
        }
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
    // Some editors export sub-millisecond Vorbis mute samples. Validated
    // packets can trim away every sample. Keep an explicit silent override.
    if decoded == 0
        && encoded > 0
        && codec == Codec::Vorbis
        && let Decode::PcmWave { output, .. } = &mut mode
    {
        output.resize(44 + channels * 2, 0);
        decoded = 1;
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
    fn fallback_preserves_samples_and_limits_duration() {
        let bytes = song();
        assert_eq!(skin_sound_wave(bytes.clone(), 1.), Some(bytes.clone()));
        assert_eq!(skin_sound_wave(bytes.clone(), 0.001), None);
        assert_eq!(skin_sound_wave(vec![7; 128], 1.), None);
        assert_eq!(skin_sound_wave(vec![0; MAX_SKIN_SOUND_BYTES + 1], 1.), None);
        let mut silent = bytes[..44].to_vec();
        write_wave_header(&mut silent, 2000, 2);
        let wave = skin_sound_wave(silent, 1.).expect("valid empty PCM");
        assert_eq!(wave.len(), 48);
        assert_eq!(&wave[44..], &[0; 4]);
    }

    #[test]
    fn completed_empty_vorbis_keeps_silence_and_rejects_corruption() {
        // Generated from FFmpeg's mono anullsrc headers, followed by a
        // checksummed Ogg end-of-stream page with zero audio packets.
        // FFmpeg -t 0 also writes two complete pages with no EOS page.
        for bytes in [
            include_bytes!("../../tests/fixtures/empty-vorbis.ogg").as_slice(),
            include_bytes!("../../tests/fixtures/ffmpeg-empty-vorbis.ogg").as_slice(),
        ] {
            let wave = skin_sound_wave(bytes.to_vec(), 1.).expect("complete empty Vorbis stream");
            assert_eq!(wave.len(), 46);
            assert_eq!(&wave[24..28], &8000_u32.to_le_bytes());
            assert_eq!(&wave[44..], &[0; 2]);
            assert_eq!(skin_sound_wave(bytes[..bytes.len() - 1].to_vec(), 1.), None);
            let mut corrupt = bytes.to_vec();
            corrupt[25] ^= 1;
            assert_eq!(skin_sound_wave(corrupt, 1.), None);
        }
        let comment = b"\x03vorbis\x05\0\0\0Lavf1\x01\0\0\0\x03\0\0\0X=Y\x01";
        assert_eq!(vorbis_comment(comment), Some("Lavf1"));
        assert_eq!(vorbis_comment(&comment[..comment.len() - 1]), None);
        let mut corrupt = comment.to_vec();
        corrupt[12 + 6] = 255; // Comment length exceeds the packet.
        assert_eq!(vorbis_comment(&corrupt), None);
    }

    #[test]
    fn complete_zero_frame_mp3_info_is_a_mute() {
        // Generated with FFmpeg's stereo anullsrc, libmp3lame and -t 0.
        let bytes = include_bytes!("../../tests/fixtures/ffmpeg-empty-info.mp3");
        let wave = skin_sound_wave(bytes.to_vec(), 1.).expect("complete zero-frame Info");
        assert_eq!(&wave[24..28], &44100_u32.to_le_bytes());
        assert_eq!(&wave[44..], &[0; 4]);
        let info = bytes
            .windows(4)
            .position(|window| window == b"Info")
            .unwrap();
        assert_eq!(skin_sound_wave(bytes[..44].to_vec(), 1.), None);
        assert_eq!(skin_sound_wave(bytes[..bytes.len() - 1].to_vec(), 1.), None);
        for at in [info + 7, info + 11, info + 15, info + 23] {
            let mut corrupt = bytes.to_vec();
            corrupt[at] ^= 1;
            assert_eq!(skin_sound_wave(corrupt, 1.), None);
        }
    }

    #[test]
    fn skin_fallback_decodes_microsoft_and_ima_adpcm_wav() {
        // Short 16 kHz mono tones generated with FFmpeg's two ADPCM encoders.
        for sample in [
            include_bytes!("../../tests/fixtures/ms-adpcm.wav").as_slice(),
            include_bytes!("../../tests/fixtures/ima-adpcm.wav").as_slice(),
        ] {
            let wave = skin_sound_wave(sample.to_vec(), 1.).expect("supported ADPCM sound");
            assert_eq!(&wave[8..12], b"WAVE");
            assert_eq!(&wave[20..22], &1_u16.to_le_bytes());
            assert_eq!(&wave[22..24], &1_u16.to_le_bytes());
            assert_eq!(&wave[24..28], &16000_u32.to_le_bytes());
            assert!(wave[44..].iter().any(|&byte| byte != 0));
            assert_eq!(skin_sound_wave(sample.to_vec(), 0.001), None);
            assert!(!valid_skin_sample(sample));
        }
    }

    #[test]
    fn skin_fallback_reads_vorbis_in_a_legacy_wave_data_chunk() {
        let ogg = include_bytes!("../../tests/fixtures/empty-vorbis.ogg");
        let padding = ogg.len() % 2;
        let mut wrapped = b"RIFF".to_vec();
        wrapped.extend_from_slice(&((36 + ogg.len() + padding) as u32).to_le_bytes());
        wrapped.extend_from_slice(b"WAVEfmt \x10\0\0\0\x4f\x67\x01\0");
        wrapped.extend_from_slice(&8000_u32.to_le_bytes());
        wrapped.extend_from_slice(b"\0\0\0\0\x01\0\x10\0data");
        wrapped.extend_from_slice(&(ogg.len() as u32).to_le_bytes());
        wrapped.extend_from_slice(ogg);
        wrapped.resize(wrapped.len() + padding, 0);
        assert_eq!(
            skin_sound_wave(wrapped.clone(), 1.),
            skin_sound_wave(ogg.to_vec(), 1.),
        );
        wrapped[44] ^= 1;
        assert_eq!(skin_sound_wave(wrapped, 1.), None);
    }

    #[test]
    fn fallback_decodes_legacy_wav49_at_the_declared_sample_rate() {
        let frame = oxideav_gsm::EncoderState::new().encode_frame(&[1100; 160]);
        let data = UnpackedFrame::pair_to_msgsm_block(&frame, &frame);
        let mut source = b"RIFF".to_vec();
        source.extend_from_slice(&((40 + data.len()) as u32).to_le_bytes());
        source.extend_from_slice(b"WAVEfmt \x14\0\0\0\x31\0\x01\0");
        source.extend_from_slice(&44100_u32.to_le_bytes());
        source.extend_from_slice(&8957_u32.to_le_bytes());
        source.extend_from_slice(b"\x41\0\0\0\x02\0\x40\x01data");
        source.extend_from_slice(&(data.len() as u32).to_le_bytes());
        source.extend_from_slice(&data);
        let wave = skin_sound_wave(source.clone(), 1.).expect("valid WAV49");
        assert_eq!(wave.len(), 44 + 320 * 2);
        assert_eq!(&wave[24..28], &44100_u32.to_le_bytes());
        assert!(wave[44..].iter().any(|&byte| byte != 0));
        assert_eq!(skin_sound_wave(source.clone(), 0.001), None);
        source.pop();
        assert_eq!(skin_sound_wave(source, 1.), None);
    }

    #[test]
    fn aligns_stereo_peaks_clips_the_chart_end_and_pads_uncovered_time() {
        let mut expected = vec![0.; 300];
        expected[0] = 0.5;
        expected[29] = 1.;
        expected[299] = 0.25;
        assert_eq!(
            waveform(song(), 300., 2., &|| false).as_ref(),
            Some(&expected)
        );
        let detailed =
            super::waveform_peaks(song(), 300., 2., 600, &|| false).expect("detailed waveform");
        assert_eq!(detailed.len(), 600);
        for (pair, value) in detailed.as_chunks::<2>().0.iter().zip(&expected) {
            assert_eq!(pair[0].max(pair[1]), *value);
        }
        for buckets in [0, 60_001] {
            assert!(super::waveform_peaks(song(), 300., 2., buckets, &|| false).is_none());
        }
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
