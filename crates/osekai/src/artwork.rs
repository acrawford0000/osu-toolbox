//! Trusted identifiers and bounded, credential-free PNG decoding.
use super::{Catalog, Reply};
use reqwest::{blocking::Client, redirect::Policy};
use std::{
    io::{Cursor, Read},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const BAD: &str = "Invalid medal picture.";
const OFFLINE: &str = "Medal pictures unavailable.";
const WAIT: &str = "Too many medal requests. Retry later.";

pub(super) fn valid(name: &str) -> bool {
    name.strip_suffix(".png").is_some_and(|stem| {
        (1..=96).contains(&stem.len())
            && stem.as_bytes()[0].is_ascii_alphanumeric()
            && stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    })
}

/// A filename selected only from a previously validated catalog.
pub struct Picture<'a>(&'a str);

impl Catalog {
    /// Resolve by positive achievement ID. Legacy entries may lack a picture.
    #[must_use]
    pub fn picture(&self, id: u32) -> Option<Picture<'_>> {
        self.medals
            .iter()
            .find(|m| m.id == id)?
            .picture
            .as_deref()
            .filter(|name| valid(name))
            .map(Picture)
    }
}

impl Picture<'_> {
    /// Encoded download limit, also applied to cached bytes.
    pub const LIMIT: usize = 128 * 1024;

    /// Case-sensitive asset name. Never use as a file path.
    #[must_use]
    pub fn name(&self) -> &str {
        self.0
    }

    /// Fetch only from the official static service. Call on a blocking worker.
    ///
    /// # Errors
    /// Transport errors pause the queue. Individual missing or invalid files return None.
    pub fn download(&self) -> Reply<Option<Vec<u8>>> {
        match self.fetch() {
            Err(BAD) => Ok(None),
            result => result.map(Some),
        }
    }

    fn fetch(&self) -> Reply<Vec<u8>> {
        static CLIENT: OnceLock<Option<Client>> = OnceLock::new();
        static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
        let client = CLIENT
            .get_or_init(|| {
                Client::builder()
                    .https_only(true)
                    .redirect(Policy::none())
                    .timeout(Duration::from_secs(8))
                    .connect_timeout(Duration::from_secs(4))
                    .user_agent("osu-toolbox-medal-browser/0.1")
                    .build()
                    .ok()
            })
            .as_ref()
            .ok_or(OFFLINE)?;
        {
            let mut next = NEXT.lock().map_err(|_| WAIT)?;
            if let Some(when) = *next {
                let delay = when.saturating_duration_since(Instant::now());
                if delay > Duration::from_secs(1) {
                    return Err(WAIT);
                }
                std::thread::sleep(delay);
            }
            *next = Some(Instant::now() + Duration::from_millis(180));
        }
        let response = client
            .get(format!("https://assets.ppy.sh/medals/web/{}", self.0))
            .send()
            .map_err(|_| OFFLINE)?;
        if response.status() == 429 {
            let delay = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(60)
                .clamp(60, 3600);
            *NEXT.lock().map_err(|_| WAIT)? = Some(Instant::now() + Duration::from_secs(delay));
            return Err(WAIT);
        }
        if response.status().is_server_error()
            || response.status() == 403
            || response.status().is_redirection()
        {
            return Err(OFFLINE);
        }
        if response.status() != 200
            || response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                .is_none_or(|mime| !mime.trim().eq_ignore_ascii_case("image/png"))
            || response
                .content_length()
                .is_some_and(|size| size > Self::LIMIT as u64)
        {
            return Err(BAD);
        }
        let mut bytes = Vec::new();
        response
            .take((Self::LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| OFFLINE)?;
        Self::sanitize(&bytes)
    }

    /// Decode a small static PNG completely and retain only pixels, stripping metadata.
    ///
    /// # Errors
    /// Refuses malformed data, animation, excessive dimensions and unsupported pixel formats.
    pub fn sanitize(bytes: &[u8]) -> Reply<Vec<u8>> {
        if bytes.len() > Self::LIMIT || !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82") {
            return Err(BAD);
        }
        let mut decoder = png::Decoder::new_with_limits(
            Cursor::new(bytes),
            png::Limits {
                bytes: 4 * 1024 * 1024,
            },
        );
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_ignore_text_chunk(true);
        decoder.ignore_checksums(false);
        let header = decoder.read_header_info().map_err(|_| BAD)?;
        if !(16..=256).contains(&header.width)
            || !(16..=256).contains(&header.height)
            || header.bit_depth != png::BitDepth::Eight
            || !matches!(
                header.color_type,
                png::ColorType::Rgba | png::ColorType::Rgb
            )
        {
            return Err(BAD);
        }
        let mut reader = decoder.read_info().map_err(|_| BAD)?;
        if reader.info().animation_control.is_some() {
            return Err(BAD);
        }
        let mut pixels = vec![
            0;
            reader
                .output_buffer_size()
                .filter(|n| *n <= 256 * 256 * 4)
                .ok_or(BAD)?
        ];
        let frame = reader.next_frame(&mut pixels).map_err(|_| BAD)?;
        reader.finish().map_err(|_| BAD)?;
        let mut clean = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut clean, frame.width, frame.height);
            encoder.set_color(frame.color_type);
            encoder.set_depth(frame.bit_depth);
            let mut writer = encoder.write_header().map_err(|_| BAD)?;
            writer
                .write_image_data(&pixels[..frame.buffer_size()])
                .map_err(|_| BAD)?;
            writer.finish().map_err(|_| BAD)?;
        }
        if clean.len() > Self::LIMIT {
            return Err(BAD);
        }
        Ok(clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_single_png_basenames() {
        assert!(valid("all-packs-CuteAnimeGirls.png"));
        for bad in [
            "",
            ".png",
            "../x.png",
            "a/b.png",
            "a\\b.png",
            "%2f.png",
            "https://assets.ppy.sh/file.png",
            "a?q=.png",
            "one.png.png",
            "A.PNG",
            "a.svg",
            "a#.png",
            "ä.png",
        ] {
            assert!(!valid(bad));
        }
    }
    #[test]
    fn validate_pixels_and_strip_metadata() -> Result<(), Box<dyn std::error::Error>> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 32, 34);
            encoder.set_color(png::ColorType::Rgba);
            encoder.add_text_chunk("Note".into(), "discard-me".into())?;
            let mut writer = encoder.write_header()?;
            writer.write_image_data(&[15; 32 * 34 * 4])?;
            writer.finish()?;
        }
        let clean = Picture::sanitize(&bytes)?;
        assert!(!clean.windows(10).any(|part| part == b"discard-me"));
        assert_eq!(Picture::sanitize(&clean)?, clean);
        assert!(Picture::sanitize(&clean[..clean.len() - 1]).is_err());
        assert!(Picture::sanitize(&vec![0; Picture::LIMIT + 1]).is_err());
        bytes[29] ^= 1;
        assert!(Picture::sanitize(&bytes).is_err());
        Ok(())
    }
}
