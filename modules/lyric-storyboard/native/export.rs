//! Render transparent line sprites locally. The shared writer owns OSB and ZIP output.
use crate::lyrics::{self, Cue, Project};
use resvg::{tiny_skia, usvg};
use score_engine::storyboard::Storyboard;
use std::{collections::HashMap, fmt::Write, io::Cursor};

const IMAGE_LIMIT: usize = 16 << 20;
const RENDER_ERROR: &str = "Could not render text. Check the installed fonts and retry.";

/// Send every cue to the shared validator and UTF-8 writer, including unshifted neighbors.
pub(crate) fn subtitles(cues: &[Cue], range: &lyrics::SubtitleShift) -> Result<Vec<u8>, String> {
    let mut rows = Vec::with_capacity(cues.len());
    for (index, cue) in cues.iter().enumerate() {
        if cue.text.contains("-->")
            || cue
                .text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        {
            return Err(format!(
                "Remove the arrow (-->) or control character in cue {} before exporting SRT.",
                index + 1
            ));
        }
        let delta = if (range.first..=range.last).contains(&index) {
            range.delta
        } else {
            0
        };
        rows.push((cue.start + delta, cue.end + delta, &cue.text));
    }
    let mut packet = b"SRT\n".to_vec();
    serde_json::to_writer(&mut packet, &rows).map_err(|_| "Could not encode subtitles.")?;
    let storyboard = Storyboard::parse(&packet)
        .map_err(|_| "Cannot export SRT. Shorten the text or split the project to fit 128 KiB.")?;
    let mut output = Cursor::new(Vec::new());
    storyboard.write(&mut output)?;
    Ok(output.into_inner())
}

/// Build the complete ZIP in memory on a worker thread.
///
/// # Errors
/// Rejects invalid drafts, timing, overly wide lines, missing fonts, rendering
/// or encoding failures, oversized image sets and invalid storyboard packets.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "Keep the non-cancellable archive API for callers")
)]
#[cfg(test)]
pub fn archive(project: &Project) -> Result<Vec<u8>, String> {
    archive_with_check(project, || Ok(()))
}

/// Stop between expensive stages without publishing partial bytes.
pub(crate) fn archive_with_check(
    project: &Project,
    mut check: impl FnMut() -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    check()?;
    // Validate all settings, including the colour inserted into SVG attributes.
    project.to_json()?;
    let timeline = lyrics::parse(project)?;
    let y = match project.position.as_str() {
        "top" => 80,
        "center" => 240,
        _ => 400,
    };
    check()?;
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let count = timeline.cues.len();
    let mut ids = HashMap::with_capacity(count);
    let mut timing = Vec::with_capacity(count);
    let mut sizes = Vec::with_capacity(count);
    let mut images = Vec::new();
    for cue in &timeline.cues {
        check()?;
        let id = match ids.entry(cue.text.as_str()) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let png = sprite(cue, project, &options)?;
                if png.len() > IMAGE_LIMIT - images.len() {
                    return Err("Images exceed 16 MiB. Split the project.".into());
                }
                sizes.push(png.len());
                images.extend_from_slice(&png);
                *e.insert(sizes.len())
            }
        };
        timing.push((id, cue.start, cue.end, lyrics::fade(cue, project)));
    }
    check()?;
    let mut packet = serde_json::to_vec(&(y, timing, sizes))
        .map_err(|_| "Could not encode the storyboard manifest.")?;
    packet.reserve_exact(1 + images.len());
    packet.push(b'\n');
    packet.extend_from_slice(&images);
    drop(images);
    check()?;
    let storyboard = Storyboard::parse(&packet)?;
    check()?;
    let mut zip = Cursor::new(Vec::with_capacity(packet.len() + 128 * 1024));
    storyboard.write(&mut zip)?;
    check()?;
    Ok(zip.into_inner())
}

fn sprite(cue: &Cue, project: &Project, options: &usvg::Options<'_>) -> Result<Vec<u8>, String> {
    let (initial, weight, stroke) = if project.style == "bold" {
        (32, 800, 5)
    } else {
        (26, 600, 4)
    };
    let too_wide = || {
        format!(
            "Line {} is too wide. Split it into shorter lines.",
            cue.line
        )
    };
    let mut size: u32 = initial;
    loop {
        let step = (size * 14).div_ceil(10);
        let height = step * cue.text.lines().count() as u32 + 14;
        // Shape at native resolution. Crop around the common centre after measuring
        // the largest advance and any glyphs extending past the line box.
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="{height}">
            <g font-family="Arial, Helvetica, Liberation Sans, DejaVu Sans, sans-serif"
            font-weight="{weight}" font-size="{size}" text-anchor="middle"
            dominant-baseline="central" stroke="black" stroke-width="{stroke}"
            stroke-linejoin="round" paint-order="stroke fill" fill="{}">"#,
            project.color
        );
        for (index, line) in cue.text.lines().enumerate() {
            let y = 7.0 + step as f32 * (index as f32 + 0.5);
            let text = line
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            write!(
                svg,
                r#"<text x="320" y="{y}" xml:space="preserve">{text}</text>"#
            )
            .map_err(|_| RENDER_ERROR)?;
        }
        svg.push_str("</g></svg>");
        let tree = usvg::Tree::from_str(&svg, options).map_err(|_| RENDER_ERROR)?;
        if tree.root().children().is_empty() {
            return Err(RENDER_ERROR.into());
        }
        let bounds = tree.root().bounding_box();
        let half = (320.0 - bounds.left()).max(bounds.right() - 320.0);
        if half > 297.0 {
            size = (size as f32 * 297.0 / half).floor() as u32;
            if size < 12 {
                return Err(too_wide());
            }
            continue;
        }
        let width = 2 * half.ceil() as u32 + 16;
        let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or(RENDER_ERROR)?;
        let transform = tiny_skia::Transform::from_translate(width as f32 / 2.0 - 320.0, 0.0);
        resvg::render(&tree, transform, &mut pixels.as_mut());
        return pixels
            .encode_png()
            .map_err(|_| "Image encoding failed. Try a smaller set of cues.".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn subtitle_range_keeps_gaps_and_multiline_text() -> Result<(), String> {
        let t = lyrics::parse(&Project {
            source: "00:00:01,000 --> 00:00:02,000\nDoor\n二\n\n00:00:03,000 --> 00:00:04,000\nEnd"
                .into(),
            ..Project::default()
        })?;
        for (first, last, shift) in [
            (-1, 0, "0"),
            (1, 0, "0"),
            (0, 2, "0"),
            (0, 1, "-1001"),
            (1, 1, "-1001"),
            (0, 1, "1.2"),
            (0, 1, "600001"),
        ] {
            assert!(t.subtitle_shift(first, last, shift).is_err());
        }
        let bytes = subtitles(&t.cues, &t.subtitle_shift(0, 1, "-1000")?)?;
        let copy = lyrics::parse(&lyrics::open_file("copy.srt", &bytes)?)?;
        assert_eq!(copy.cues[0].start, 0);
        assert_eq!(copy.cues[0].text, "Door\n二");
        assert_eq!(copy.cues[1].start - copy.cues[0].end, 1000);
        let end = lyrics::parse(&Project {
            source: "03:59:59,000 --> 04:00:00,000\nEnd".into(),
            ..Project::default()
        })?;
        assert!(end.subtitle_shift(0, 0, "1").is_err());
        Ok(())
    }

    #[test]
    fn subtitle_preflight_rejects_unsafe_text_and_expanded_lrc() -> Result<(), String> {
        let repeated: String = (0..500)
            .map(|i| format!("[{:02}:{:02}]", i / 60, i % 60))
            .collect();
        for source in [
            "[00:00]a --> b".into(),
            "[00:00]a\u{85}b".into(),
            repeated + &"東".repeat(100),
        ] {
            let t = lyrics::parse(&Project {
                source,
                ..Project::default()
            })?;
            assert!(subtitles(&t.cues, &t.subtitle_shift(0, 0, "0")?).is_err());
        }
        Ok(())
    }

    #[test]
    fn zip_reuses_sprites_and_preserves_short_fades() -> Result<(), Box<dyn std::error::Error>> {
        let project = Project {
            source: "[00:01][00:01.10]A & <B>\n[00:03]End".into(),
            position: "top".into(),
            color: "#fa4268".into(),
            ..Project::default()
        };
        let mut zip = zip::ZipArchive::new(Cursor::new(archive(&project)?))?;
        assert_eq!(zip.len(), 3);
        let mut osb = String::new();
        zip.by_name("storyboard.osb")?.read_to_string(&mut osb)?;
        assert_eq!(osb.matches("\"sb/lyrics/0001.png\",320,80").count(), 2);
        assert!(osb.contains(" F,0,1000,1050,0,1\r\n F,0,1050,1100,1,0\r\n"));
        assert!(osb.contains(" F,0,5800,6000,1,0"));
        let mut data = Vec::new();
        zip.by_name("sb/lyrics/0001.png")?.read_to_end(&mut data)?;
        let mut reader = png::Decoder::new(Cursor::new(data)).read_info()?;
        let mut pixels = vec![0; reader.output_buffer_size().ok_or("size")?];
        let info = reader.next_frame(&mut pixels)?;
        assert_eq!(info.height, 51);
        assert_eq!(info.width % 2, 0);
        assert!(info.width < 300);
        assert!(pixels.as_chunks::<4>().0.contains(&[250, 66, 104, 255]));
        assert!(pixels.as_chunks::<4>().0.contains(&[0, 0, 0, 255]));
        let stride = info.width as usize * 4;
        for (i, row) in pixels.chunks_exact(stride).enumerate() {
            assert_eq!((row[3], row[stride - 1]), (0, 0));
            if !(4..47).contains(&i) {
                assert!(row.iter().all(|&b| b == 0));
            }
        }
        Ok(())
    }

    #[test]
    fn bold_multiline_shrinks_and_overwide_lines_fail() -> Result<(), String> {
        let mut options = usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        let project = Project {
            style: "bold".into(),
            ..Project::default()
        };
        let mut cue = Cue {
            start: 0,
            end: 1000,
            line: 7,
            text: "First\nSecond\nThird".into(),
        };
        let data = sprite(&cue, &project, &options)?;
        assert_eq!(&data[20..24], &149u32.to_be_bytes());
        cue.text = "W".repeat(28);
        let data = sprite(&cue, &project, &options)?;
        assert!(u32::from_be_bytes(data[16..20].try_into().expect("PNG width")) <= 610);
        assert!(data[23] < 59);
        cue.text = "W".repeat(150);
        assert!(
            sprite(&cue, &project, &options)
                .expect_err("invalid or cancelled fixture must fail")
                .contains("Line 7")
        );
        Ok(())
    }

    #[test]
    fn interrupted_render_preserves_draft_for_retry() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let project = Project {
            source: "[00:01]First marker\n[00:03]Second marker\n[00:05]First marker".into(),
            offset: "125".into(),
            position: "center".into(),
            color: "#fa4268".into(),
            ..Project::default()
        };
        let draft = root.path().join("draft.json");
        std::fs::write(&draft, project.to_json()?)?;
        let output = root.path().join("retry.zip");
        // Interrupt before the second cue, after rendering the first sprite.
        let mut checks = 0;
        let result = archive_with_check(&project, || {
            checks += 1;
            if checks == 4 {
                return Err("stop".into());
            }
            Ok(())
        });
        assert_eq!(
            result.expect_err("invalid or cancelled fixture must fail"),
            "stop"
        );
        assert_eq!(
            project,
            lyrics::read_project(&std::fs::read_to_string(&draft)?)?
        );

        std::fs::write(&output, archive(&project)?)?;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(output)?)?;
        let mut osb = String::new();
        zip.by_name("storyboard.osb")?.read_to_string(&mut osb)?;
        let references: Vec<_> = osb
            .lines()
            .filter(|line| line.starts_with("Sprite,"))
            .map(|line| {
                line.strip_prefix("Sprite,Foreground,Centre,\"")
                    .and_then(|rest| rest.strip_suffix("\",320,240"))
                    .expect("centered sprite with a quoted path")
            })
            .collect();
        assert_eq!(
            references,
            [
                "sb/lyrics/0001.png",
                "sb/lyrics/0002.png",
                "sb/lyrics/0001.png"
            ]
        );
        assert!(osb.contains(" F,0,1125,1325,0,1"));
        assert_eq!(zip.len(), 3, "one OSB and two distinct sprites");
        for path in &references[..2] {
            let mut bytes = Vec::new();
            zip.by_name(path)?.read_to_end(&mut bytes)?;
            let sprite = tiny_skia::Pixmap::decode_png(&bytes)?;
            assert!(sprite.pixels().iter().any(|pixel| pixel.alpha() > 0));
        }
        assert_eq!(std::fs::read_to_string(draft)?, project.to_json()?);
        Ok(())
    }

    #[test]
    fn reject_invalid_drafts_before_rendering() {
        let mut project = Project::default();
        assert!(archive(&project).is_err());
        project.source = "[00:01]Valid".into();
        project.color = "#fff\"/>".into();
        assert!(archive(&project).is_err());
    }
}
