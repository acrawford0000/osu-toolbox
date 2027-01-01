//! Open only a freshly encoded, short-lived PNG. The webview controls no paths.
use super::{Reply, blocking};
use same_file::Handle;
use std::{
    fs,
    io::ErrorKind,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{
    Window,
    ipc::{InvokeBody, Request},
};
use tempfile::TempPath;
use tokio::sync::Semaphore;

const INVALID: &str = "Choose an image up to 4096 pixels per side and 8,388,608 pixels in total.";
const PREPARE: &str = "Could not create a temporary image. Check available disk space and retry.";
const BUSY: &str =
    "Six temporary images are in use. Wait two minutes and close any viewers before retrying.";
const LIMIT: usize = 6;
const LIFETIME: Duration = Duration::from_secs(120);
static ENCODING: Semaphore = Semaphore::const_new(1);

/// Little-endian width and height followed by tightly packed RGBA8.
fn dimensions(bytes: &[u8]) -> Reply<(u32, u32)> {
    let (header, pixels) = bytes.split_at_checked(8).ok_or(INVALID)?;
    let width = u32::from_le_bytes(header[..4].try_into().map_err(|_| INVALID)?);
    let height = u32::from_le_bytes(header[4..].try_into().map_err(|_| INVALID)?);
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return Err(INVALID);
    }
    let count = width * height;
    if count > 8_388_608 || usize::try_from(count * 4) != Ok(pixels.len()) {
        return Err(INVALID);
    }
    Ok((width, height))
}

struct Preview {
    path: TempPath,
    identity: Handle,
    expires: Instant,
    released: bool,
}

impl Preview {
    fn encode(width: u32, height: u32, rgba: &[u8]) -> Reply<Self> {
        let file = tempfile::Builder::new()
            .prefix("osu-toolbox-")
            .suffix(".png")
            .tempfile()
            .map_err(|_| PREPARE)?;
        let (writer, mut path) = file.into_parts();
        // Only unlink files that still match the original handle, even on encoding errors.
        path.disable_cleanup(true);
        let mut preview = Self {
            path,
            identity: Handle::from_file(writer).map_err(|_| PREPARE)?,
            released: false,
            expires: Instant::now() + LIFETIME,
        };
        let mut encoder = png::Encoder::new(preview.identity.as_file_mut(), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|_| PREPARE)?;
        writer.write_image_data(rgba).map_err(|_| PREPARE)?;
        writer.finish().map_err(|_| PREPARE)?;

        // Keep a read handle. A writer left open can prevent Windows viewers from loading it.
        let identity = osu_media::observe_file(&preview.path)
            .and_then(Handle::from_file)
            .map_err(|_| PREPARE)?;
        if preview.identity != identity {
            return Err(PREPARE);
        }
        preview.identity = identity;
        Ok(preview)
    }

    // A viewer may still have the file locked. Retain it for the next cleanup pass.
    fn remove(&mut self) -> bool {
        if self.released {
            return true;
        }
        self.released = match osu_media::observe_file(&self.path).and_then(Handle::from_file) {
            Ok(actual) if actual == self.identity => fs::remove_file(&self.path).is_ok(),
            Ok(_) => true, // Another file now owns this path.
            Err(error) => matches!(error.kind(), ErrorKind::NotFound | ErrorKind::InvalidInput),
        };
        self.released
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        // Final best effort at shutdown or if opening was interrupted.
        let _ = self.remove();
    }
}

#[derive(Default)]
struct Pending {
    closed: bool,
    cleaning: bool,
    images: Vec<Preview>,
}

impl Pending {
    fn expire(&mut self, now: Instant) {
        self.images
            .retain_mut(|image| image.expires > now || !image.remove());
    }
}

#[derive(Default)]
pub(in crate::managed) struct Previews(Arc<Mutex<Pending>>);

impl Previews {
    pub(in crate::managed) fn close(&self) {
        let mut pending = self.0.lock().unwrap_or_else(|error| error.into_inner());
        pending.closed = true;
        pending.images.clear();
    }

    // One timer across all previews. Retry locks every ten seconds while Studio is running.
    fn schedule_cleanup(&self) {
        let mut pending = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if pending.cleaning || pending.images.is_empty() {
            return;
        }
        pending.cleaning = true;
        let weak = Arc::downgrade(&self.0);
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                let Some(images) = weak.upgrade() else { break };
                let active = tauri::async_runtime::spawn_blocking(move || {
                    let mut pending = images.lock().unwrap_or_else(|error| error.into_inner());
                    pending.expire(Instant::now());
                    pending.cleaning = !pending.images.is_empty();
                    pending.cleaning
                })
                .await;
                if !matches!(active, Ok(true)) {
                    break;
                }
            }
        });
    }

    // The command permit serializes admissions. Never hold this lock across encoding or launching.
    fn open(
        &self,
        size: (u32, u32),
        rgba: &[u8],
        launch: impl FnOnce(&Path) -> Reply<()>,
    ) -> Reply<()> {
        {
            let mut pending = self.0.lock().map_err(|_| PREPARE)?;
            pending.expire(Instant::now());
            if pending.closed || pending.images.len() >= LIMIT {
                return Err(BUSY);
            }
        }
        let mut preview = Preview::encode(size.0, size.1, rgba)?;
        if self.0.lock().map_err(|_| PREPARE)?.closed {
            return Err(PREPARE);
        }
        let result = launch(&preview.path);
        let mut pending = self.0.lock().map_err(|_| PREPARE)?;
        if !pending.closed {
            if result.is_err() {
                preview.expires = Instant::now();
            } else {
                preview.expires = Instant::now() + LIFETIME;
            }
            pending.images.push(preview);
            pending.expire(Instant::now());
        }
        result
    }
}

/// Open a bounded Studio image in the system PNG viewer.
///
/// # Errors
/// Rejects auxiliary windows, invalid raster data, concurrent requests and viewer failures.
#[tauri::command]
pub async fn studio_open_image(window: Window, request: Request<'_>) -> Reply<()> {
    if window.label() != "main" {
        return Err("Open images from the main Studio window.");
    }
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(INVALID);
    };
    let size = dimensions(bytes)?;
    let permit = ENCODING
        .try_acquire()
        .map_err(|_| "An image is opening. Try again in a moment.")?;
    let pixels = bytes[8..].to_vec();
    blocking(window, move |state, _| {
        let _permit = permit;
        let previews = &state.image_previews;
        let result = previews.open(size, &pixels, |path| {
            opener::open(path)
                .map_err(|_| "Could not open the image. Check your default PNG viewer and retry.")
        });
        previews.schedule_cleanup();
        result
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::BufReader, path::PathBuf};

    #[test]
    fn validates_raster_before_copying() {
        let pixel = [1, 0, 0, 0, 1, 0, 0, 0, 10, 20, 30, 40];
        assert_eq!(dimensions(&pixel), Ok((1, 1)));
        for invalid in [
            &[][..],
            &pixel[..7],
            &pixel[..11],
            &[0; 8],
            &[255; 8],
            &[0, 16, 0, 0, 0, 16, 0, 0],
            &[0; 13],
        ] {
            assert!(dimensions(invalid).is_err());
        }
    }

    #[test]
    fn viewer_gets_only_png_with_expiry_failure_and_shutdown_cleanup() {
        let previews = Previews::default();
        let rgba = [47, 28, 33, 190];
        let mut path = PathBuf::new();
        let mut open = |result| {
            previews
                .open((1, 1), &rgba, |file| {
                    path = file.to_owned();
                    assert_eq!(file.extension().and_then(|ext| ext.to_str()), Some("png"));
                    let decoder = png::Decoder::new(BufReader::new(
                        fs::File::open(file).expect("read preview"),
                    ));
                    let mut reader = decoder.read_info().expect("PNG");
                    let mut bytes = [0; 4];
                    let info = reader.next_frame(&mut bytes).expect("one pixel");
                    assert_eq!((info.width, info.height, bytes), (1, 1, rgba));
                    result
                })
                .map(|()| path.clone())
                .map_err(|_| path.clone())
        };
        let failed = open(Err("no viewer")).expect_err("launch failed");
        assert!(!failed.exists());
        let first = open(Ok(())).expect("first");
        assert!(first.is_file());
        for _ in 1..LIMIT {
            open(Ok(())).expect("under limit");
        }
        assert_eq!(
            previews.open((1, 1), &rgba, |_| panic!("over limit")),
            Err(BUSY)
        );
        previews
            .0
            .lock()
            .expect("state")
            .expire(Instant::now() + LIFETIME);
        assert!(!first.exists());
        let last = open(Ok(())).expect("after expiry");
        previews.close();
        assert!(!last.exists());
        assert_eq!(
            previews.open((1, 1), &rgba, |_| panic!("closed")),
            Err(BUSY)
        );
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_retries_a_locked_viewer_file() {
        let image = Preview::encode(1, 1, &[0; 4]).expect("preview");
        let path = image.path.to_path_buf();
        let viewer = osu_media::open_file(&path).expect("read without delete sharing");
        let mut pending = Pending::default();
        pending.images.push(image);
        pending.expire(Instant::now() + LIFETIME);
        assert!(path.is_file());
        assert_eq!(pending.images.len(), 1);
        drop(viewer);
        pending.expire(Instant::now() + LIFETIME);
        assert!(!path.exists());
        assert!(pending.images.is_empty());
    }

    #[test]
    fn cleanup_preserves_replaced_file() {
        let image = Preview::encode(1, 1, &[0; 4]).expect("preview");
        let path = image.path.to_path_buf();
        let other = tempfile::tempdir().expect("fixture");
        fs::rename(&path, other.path().join("moved.png")).expect("move preview");
        let replacement = tempfile::NamedTempFile::new().expect("replacement");
        let guard = replacement
            .persist_noclobber(&path)
            .expect("install replacement");
        drop(image);
        assert!(path.is_file());
        drop(guard);
        fs::remove_file(path).expect("remove fixture");
    }
}
