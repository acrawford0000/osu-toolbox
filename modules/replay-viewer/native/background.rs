//! Optional artwork for a single explicitly selected local beatmap.

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use std::{io::Cursor, path::Path};

const MAX_BYTES: usize = 16 << 20;
const MAX_SIDE: u32 = 4096;
const MAX_PIXELS: u64 = 4096 * 2160;

/// Call once on the map worker with the absolute picker path and its chart bytes.
/// Returns straight RGBA8 for sharing across tiles. Clear any previous image on
/// None (missing, unsafe, unsupported or over budget). Never scan for substitutes.
pub(crate) fn load(map_path: &Path, map_bytes: &[u8]) -> Option<RgbaImage> {
    let root = map_path.parent()?;
    if !osu_media::pinned_directory(root) {
        return None;
    }
    let chart = osu_media::safe_file(root, map_path)?;
    let relative = osu_media::parse(map_bytes).ok()?.background?;
    let format = match relative
        .extension()?
        .to_str()?
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "png" => ImageFormat::Png,
        "webp" => ImageFormat::WebP,
        _ => return None,
    };
    let path = osu_media::safe_file(root, &relative)?;
    let bytes = osu_media::read_file(&path, MAX_BYTES).ok()?;
    if !osu_media::pinned_directory(root)
        || osu_media::safe_file(root, &relative)? != path
        || osu_media::read_map(&chart).ok()? != map_bytes
    {
        return None;
    }
    decode(&bytes, format)
}

pub(crate) fn selected(path: &Path) -> Option<RgbaImage> {
    let data = osu_media::read_file(path, MAX_BYTES).ok()?;
    from_bytes(&data)
}

pub(crate) fn from_bytes(data: &[u8]) -> Option<RgbaImage> {
    if data.len() > MAX_BYTES {
        return None;
    }
    let format = image::guess_format(data).ok()?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return None;
    }
    decode(data, format)
}

fn decode(bytes: &[u8], format: ImageFormat) -> Option<RgbaImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(64 << 20);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS || decoder.total_bytes() > 64 << 20 {
        return None;
    }
    Some(DynamicImage::from_decoder(decoder).ok()?.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn chart(name: &str) -> String {
        format!("osu file format v14\n[Metadata]\nTitle:Fixture\n[Events]\n0,0,\"{name}\",0,0\n")
    }

    #[test]
    fn nested_background_preserves_alpha_and_requires_matching_revision()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = osu_media::selected_directory(dir.path())?;
        let path = root.join("fixture.osu");
        let map = chart(r"art\a,b.PNG");
        fs::write(&path, &map)?;
        fs::create_dir(root.join("art"))?;
        let image = RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 100]));
        image.save(root.join("art/a,b.PNG"))?;
        assert_eq!(load(&path, map.as_bytes()), Some(image));
        fs::write(&path, chart("other.png"))?;
        assert!(load(&path, map.as_bytes()).is_none());
        Ok(())
    }

    #[test]
    fn refuses_escape_links_and_oversized_files() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = osu_media::selected_directory(dir.path())?;
        let folder = root.join("set");
        fs::create_dir(&folder)?;
        let path = folder.join("fixture.osu");
        let outside = root.join("outside.png");
        RgbaImage::new(1, 1).save(&outside)?;
        fs::hard_link(&outside, folder.join("linked.png"))?;
        fs::File::create(folder.join("large.png"))?.set_len(u64::try_from(MAX_BYTES)? + 1)?;
        for name in ["../outside.png", "linked.png", "large.png", "missing.png"] {
            let map = chart(name);
            fs::write(&path, &map)?;
            assert!(load(&path, map.as_bytes()).is_none());
        }
        Ok(())
    }

    #[test]
    fn rejects_bad_data_and_excessive_dimensions() -> Result<(), image::ImageError> {
        for bytes in [b"".as_slice(), b"\x89PNG\r\n\x1a\n"] {
            assert!(decode(bytes, ImageFormat::Png).is_none());
        }
        let mut bytes = Cursor::new(Vec::new());
        RgbaImage::new(MAX_SIDE + 1, 1).write_to(&mut bytes, ImageFormat::Png)?;
        assert!(decode(bytes.get_ref(), ImageFormat::Png).is_none());
        Ok(())
    }
}
