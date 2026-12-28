//! Readback only for one paused seek, never during benchmarks.
use super::Result;
use wgpu::*;

pub(super) fn save(
    device: &Device,
    queue: &Queue,
    size: (u32, u32),
    tiles: &[Texture],
    path: &str,
) -> Result<()> {
    let (width, height) = size;
    let output = device.create_texture(&TextureDescriptor {
        label: Some("Paused grid"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("Paused RGBA readback"),
        size: u64::from(stride) * u64::from(height),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    let mut composite = super::composite::Composite::new(device, output.format());
    composite.draw(device, &mut enc, &output, tiles);
    enc.copy_texture_to_buffer(
        output.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                bytes_per_row: Some(stride),
                ..Default::default()
            },
        },
        output.size(),
    );
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.map_async(MapMode::Read, .., move |result| {
        let _ = tx.send(result);
    });
    device.poll(PollType::wait_indefinitely())?;
    rx.try_recv()??;
    let pixels = buffer.get_mapped_range(..)?;
    let data: Vec<u8> = pixels
        .chunks_exact(stride as usize)
        .flat_map(|row| &row[..width as usize * 4])
        .copied()
        .collect();
    let file = std::fs::File::create_new(path)?;
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(std::io::BufWriter::new(file)).write_image(
        &data,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(())
}
