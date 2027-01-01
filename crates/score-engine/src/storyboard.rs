//! Bounded editor project validation, corrected subtitles and portable storyboard ZIP output.
use serde::Deserialize;
use std::io::{Cursor, Seek, Write};
type Reply<T> = Result<T, &'static str>;
const INVALID: &str = "Invalid or oversized storyboard data. Check the draft and try again.";
const OUTPUT: &str =
    "Could not save. Choose a new name in a writable folder outside osu! and Toolbox.";
const LIMIT: usize = 16 << 20;
const HEADER: usize = 32 << 10;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u8,
    source: String,
    offset: String,
    tail: String,
    style: String,
    position: String,
    color: String,
}

enum Output<'a> {
    Project(&'a [u8]),
    Subtitles(String),
    Archive {
        events: String,
        images: Vec<&'a [u8]>,
    },
}

fn srt_time(ms: u32) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1_000 % 60,
        ms % 1_000
    )
}

fn subtitles(packet: &[u8]) -> Reply<String> {
    use std::fmt::Write as _;
    let cues: Vec<(u32, u32, String)> = serde_json::from_slice(packet).map_err(|_| INVALID)?;
    if !(1..=500).contains(&cues.len()) {
        return Err(INVALID);
    }
    let mut content = String::new();
    let mut previous = 0;
    for (i, (start, end, text)) in cues.into_iter().enumerate() {
        if start < previous
            || start >= end
            || end > 14_400_000
            || text.encode_utf16().count() > 320
            || text.contains("-->")
            || text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            || text.split('\n').count() > 3
            || text.split('\n').any(|line| line.trim().is_empty())
        {
            return Err(INVALID);
        }
        previous = end;
        write!(
            content,
            "{}\r\n{} --> {}\r\n{}\r\n\r\n",
            i + 1,
            srt_time(start),
            srt_time(end),
            text.replace('\n', "\r\n")
        )
        .map_err(|_| INVALID)?;
        if content.len() > 128 << 10 {
            return Err(INVALID);
        }
    }
    Ok(content)
}

fn image_path(id: usize) -> String {
    format!("sb/lyrics/{id:04}.png")
}

fn validate_png(bytes: &[u8]) -> Reply<()> {
    if bytes.len() > 512 << 10 {
        return Err(INVALID);
    }
    let mut input = Cursor::new(bytes);
    let mut decoder = png::Decoder::new_with_limits(&mut input, png::Limits { bytes: 2 << 20 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.ignore_checksums(false);
    let info = decoder.read_header_info().map_err(|_| INVALID)?;
    if info.width > 640
        || info.height > 160
        || info.bit_depth != png::BitDepth::Eight
        || info.color_type != png::ColorType::Rgba
    {
        return Err(INVALID);
    }
    let mut reader = decoder.read_info().map_err(|_| INVALID)?;
    if reader.info().animation_control.is_some() {
        return Err(INVALID);
    }
    let mut pixels = vec![
        0;
        reader
            .output_buffer_size()
            .filter(|n| *n <= 640 * 160 * 4)
            .ok_or(INVALID)?
    ];
    reader.next_frame(&mut pixels).map_err(|_| INVALID)?;
    reader.finish().map_err(|_| INVALID)?;
    if input.position() != bytes.len() as u64 {
        return Err(INVALID);
    }
    Ok(())
}

impl<'a> Output<'a> {
    fn parse(bytes: &'a [u8]) -> Reply<Self> {
        if let Some(packet) = bytes.strip_prefix(b"SRT\n") {
            return subtitles(packet).map(Self::Subtitles);
        }
        match bytes.first() {
            Some(b'{') => {
                let p: Project = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
                // Unfinished timing edits are intentionally valid in editable projects.
                if p.version != 1
                    || p.source.encode_utf16().count() > 128 << 10
                    || p.offset.encode_utf16().count() > 32
                    || p.tail.encode_utf16().count() > 32
                    || !matches!(p.style.as_str(), "cut" | "fade" | "bold")
                    || !matches!(p.position.as_str(), "top" | "center" | "bottom")
                    || p.color.len() != 7
                    || !p.color.starts_with('#')
                    || !p.color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                {
                    return Err(INVALID);
                }
                Ok(Self::Project(bytes))
            }
            Some(b'[') => Self::archive(bytes),
            _ => Err(INVALID),
        }
    }

    // [y, [[image, start, end, fade], ...], [PNG byte lengths]] LF concatenated PNGs.
    fn archive(bytes: &'a [u8]) -> Reply<Self> {
        let index = bytes
            .iter()
            .take(HEADER + 1)
            .position(|b| *b == b'\n')
            .ok_or(INVALID)?;
        let (header, mut body) = (&bytes[..index], &bytes[index + 1..]);
        if header.len() > HEADER || body.len() > LIMIT {
            return Err(INVALID);
        }
        let (y, cues, sizes): (u16, Vec<[u32; 4]>, Vec<usize>) =
            serde_json::from_slice(header).map_err(|_| INVALID)?;
        if !matches!(y, 80 | 240 | 400)
            || !(1..=500).contains(&cues.len())
            || sizes.is_empty()
            || sizes.len() > cues.len()
        {
            return Err(INVALID);
        }
        let mut events = String::from("[Events]\r\n");
        let mut previous = 0;
        let mut used = 0;
        for [id, start, end, fade] in cues {
            let id = id as usize;
            if id == 0
                || id > used + 1
                || id > sizes.len()
                || start < previous
                || end <= start
                || end > 14_400_000
                || fade > 200
                || fade > (end - start) / 2
            {
                return Err(INVALID);
            }
            used = used.max(id);
            previous = end;
            let path = image_path(id);
            events.push_str(&format!("Sprite,Foreground,Centre,\"{path}\",320,{y}\r\n"));
            if fade == 0 {
                events.push_str(&format!(" F,0,{start},{end},1,1\r\n"));
            } else {
                events.push_str(&format!(
                    " F,0,{start},{},0,1\r\n F,0,{},{end},1,0\r\n",
                    start + fade,
                    end - fade
                ));
            }
        }
        if used != sizes.len() {
            return Err(INVALID);
        }
        let mut images = Vec::with_capacity(used);
        for size in sizes {
            let (image, rest) = body.split_at_checked(size).ok_or(INVALID)?;
            validate_png(image)?;
            images.push(image);
            body = rest;
        }
        if !body.is_empty() {
            return Err(INVALID);
        }
        Ok(Self::Archive { events, images })
    }

    fn extension(&self) -> &'static str {
        match self {
            Self::Project(_) => "json",
            Self::Subtitles(_) => "srt",
            Self::Archive { .. } => "zip",
        }
    }

    fn write(&self, mut file: impl Write + Seek) -> Reply<()> {
        match self {
            Self::Project(bytes) => file.write_all(bytes).map_err(|_| OUTPUT),
            Self::Subtitles(text) => file.write_all(text.as_bytes()).map_err(|_| OUTPUT),
            Self::Archive { events, images } => {
                let mut zip = zip::ZipWriter::new(file);
                let options = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored);
                zip.start_file("storyboard.osb", options)
                    .map_err(|_| OUTPUT)?;
                zip.write_all(events.as_bytes()).map_err(|_| OUTPUT)?;
                for (i, image) in images.iter().enumerate() {
                    zip.start_file(image_path(i + 1), options)
                        .map_err(|_| OUTPUT)?;
                    zip.write_all(image).map_err(|_| OUTPUT)?;
                }
                zip.finish().map_err(|_| OUTPUT)?;
                Ok(())
            }
        }
    }
}

/// A checked project, subtitle file or archive with a fixed output format.
///
/// ```
/// use score_engine::storyboard::Storyboard;
/// assert!(Storyboard::parse(b"{}").is_err());
/// ```
pub struct Storyboard<'a>(Output<'a>);

impl<'a> Storyboard<'a> {
    /// Cheap preflight before copying the original input into a worker.
    /// # Errors
    /// Rejects unsupported framing or inputs beyond their byte cap.
    pub fn check_size(bytes: &[u8]) -> Reply<()> {
        match bytes.first() {
            Some(b'S') if bytes.starts_with(b"SRT\n") && bytes.len() <= 1 << 20 => {}
            Some(b'{') if bytes.len() <= 1 << 20 => {}
            Some(b'[') if bytes.len() <= LIMIT + HEADER + 1 => {}
            _ => return Err(INVALID),
        }
        Ok(())
    }
    /// Validate a UTF-8 v1 project, SRT cue packet or numeric manifest followed by PNG bytes.
    /// # Errors
    /// Rejects malformed, unbounded or inconsistent data.
    pub fn parse(bytes: &'a [u8]) -> Reply<Self> {
        Self::check_size(bytes)?;
        Output::parse(bytes).map(Self)
    }
    /// The only supported suffix for this input.
    #[must_use]
    pub fn extension(&self) -> &'static str {
        self.0.extension()
    }
    /// Emit the exact project, timed subtitles or a ZIP with generated sprite commands and PNG paths.
    /// # Errors
    /// Returns an error on any failed write or ZIP finalization.
    pub fn write(&self, file: impl Write + Seek) -> Reply<()> {
        self.0.write(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Read};

    #[test]
    fn corrected_subtitles_are_bounded_and_numbered() -> Reply<()> {
        let packet = "SRT\n[[0,3599999,\"Lift\\n東\"],[3599999,14400000,\"End\"]]";
        let output = Storyboard::parse(packet.as_bytes())?;
        assert_eq!(output.extension(), "srt");
        let mut file = Cursor::new(Vec::new());
        output.write(&mut file)?;
        assert_eq!(
            file.into_inner(),
            "1\r\n00:00:00,000 --> 00:59:59,999\r\nLift\r\n東\r\n\r\n2\r\n00:59:59,999 --> 04:00:00,000\r\nEnd\r\n\r\n".as_bytes()
        );
        for malformed in [
            "[]",
            "[[0,0,\"A\"]]",
            "[[-1,2,\"B\"]]",
            "[[0,14400001,\"A\"]]",
            "[[1,3,\"A\"],[2,4,\"B\"]]",
            "[[0,1,\"A\\rB\"]]",
            "[[0,1,\"A\\n\\nB\"]]",
            "[[0,1,\"A\\nB\\nC\\nD\"]]",
            "[[0,1,\"-->\"]]",
            "[[0,1,\"a\",\"path\"]]",
        ] {
            assert!(Storyboard::parse(format!("SRT\n{malformed}").as_bytes()).is_err());
        }
        for (count, text) in [
            (501, "A".to_owned()),
            (1, "東".repeat(321)),
            (500, "東".repeat(100)),
        ] {
            let rows = (0..count).map(|i| (i, i + 1, &text)).collect::<Vec<_>>();
            let packet = format!("SRT\n{}", serde_json::json!(rows));
            assert!(Storyboard::parse(packet.as_bytes()).is_err());
        }
        let mut large = b"SRT\n".to_vec();
        large.resize((1 << 20) + 1, b' ');
        assert!(Storyboard::check_size(&large).is_err());
        Ok(())
    }

    fn png(width: u32) -> Vec<u8> {
        let mut data = Vec::new();
        let mut encoder = png::Encoder::new(&mut data, width, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .expect("valid synthetic PNG header")
            .write_image_data(&vec![123; width as usize * 4])
            .expect("valid synthetic PNG pixels");
        data
    }
    fn packet(events: &str, image: &[u8]) -> Vec<u8> {
        let mut bytes = format!("[400,[{events}],[{}]]\n", image.len()).into_bytes();
        bytes.extend_from_slice(image);
        bytes
    }
    #[test]
    fn native_zip_has_fixed_paths_and_reuses_the_png() -> Result<(), Box<dyn std::error::Error>> {
        let temporary = tempfile::tempdir()?;
        let image = png(12);
        let bytes = packet("[1,100,200,50],[1,300,400,0]", &image);
        let output = Storyboard::parse(&bytes)?;
        let path = temporary.path().join("scene.ZIP");
        output.write(fs::File::create(&path)?)?;
        let mut zip = crate::archive::open(fs::File::open(path)?, 17 << 20, 501)?;
        assert_eq!(zip.len(), 2);
        let mut osb = String::new();
        zip.by_name("storyboard.osb")?.read_to_string(&mut osb)?;
        assert!(osb.starts_with("[Events]\r\n"));
        assert_eq!(
            osb.matches("Sprite,Foreground,Centre,\"sb/lyrics/0001.png\",320,400")
                .count(),
            2
        );
        assert!(osb.contains(" F,0,100,150,0,1\r\n F,0,150,200,1,0"));
        assert!(osb.ends_with(" F,0,300,400,1,1\r\n"));
        let mut restored = Vec::new();
        zip.by_name("sb/lyrics/0001.png")?
            .read_to_end(&mut restored)?;
        assert_eq!(restored, image);
        Ok(())
    }
    #[test]
    fn invalid_manifest_images_and_extra_bytes_are_rejected() {
        let image = png(1);
        let valid = "[1,0,10,0]";
        for invalid in [
            "",
            "[1,1,0,0]",
            "[2,0,10,0]",
            "[1,0,10,6]",
            "[1,0,14400001,0]",
            "[1,0,10,0],[1,5,10,0]",
            r#"["../file",0,10,0]"#,
        ] {
            assert!(Storyboard::parse(&packet(invalid, &image)).is_err());
        }
        let many = (0..501)
            .map(|n| format!("[1,{n},{},0]", n + 1))
            .collect::<Vec<_>>()
            .join(",");
        assert!(Storyboard::parse(&packet(&many, &image)).is_err());
        for invalid in [
            vec![],
            b"bad".to_vec(),
            image[..image.len() - 1].to_vec(),
            png(641),
            [image.as_slice(), b"junk"].concat(),
        ] {
            assert!(Storyboard::parse(&packet(valid, &invalid)).is_err());
        }
        let mut bytes = packet(valid, &image);
        bytes.push(0);
        assert!(Storyboard::parse(&bytes).is_err());
        bytes.resize(LIMIT + HEADER + 2, 0);
        assert!(Storyboard::parse(&bytes).is_err());
    }
}
