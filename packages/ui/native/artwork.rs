//! Page-scoped, local-only artwork for native library views.
#![forbid(unsafe_code)]

use crate::Toolbox;
use image::RgbaImage;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Arc, Mutex, Weak, mpsc},
};

pub(crate) fn thumbnail(bytes: &[u8], bounds: (u32, u32)) -> Option<RgbaImage> {
    let image = crate::viewer::background::from_bytes(bytes)?;
    let (w, h) = image.dimensions();
    if w <= bounds.0 && h <= bounds.1 {
        return Some(image);
    }
    let scale = (bounds.0 as f64 / w as f64).min(bounds.1 as f64 / h as f64);
    Some(image::imageops::thumbnail(
        &image,
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    ))
}

pub(crate) fn display(image: &RgbaImage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::clone_from_slice(
        image.as_raw(),
        image.width(),
        image.height(),
    ))
}

type Covers = ModelRc<Image>;

struct Request {
    slots: BTreeMap<String, Vec<usize>>,
    page: Weak<()>,
}

struct Queue {
    latest: Arc<Mutex<Option<Request>>>,
    wake: mpsc::SyncSender<()>,
}

impl Queue {
    fn start(
        ui: slint::Weak<Toolbox>,
        bounds: (u32, u32),
        get: fn(&Toolbox) -> Covers,
    ) -> Option<Self> {
        let root = crate::data_root()?;
        let (wake, rx) = mpsc::sync_channel(1);
        let latest = Arc::new(Mutex::new(None::<Request>));
        let pending = latest.clone();
        std::thread::Builder::new()
            .name("library-artwork".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    let job = pending.lock().ok().and_then(|mut slot| slot.take());
                    if let Some(request) = job {
                        request.load(&root, &ui, bounds, get);
                    }
                }
            })
            .ok()?;
        Some(Self { latest, wake })
    }
}

impl Request {
    fn load(
        self,
        root: &std::path::Path,
        ui: &slint::Weak<Toolbox>,
        bounds: (u32, u32),
        get: fn(&Toolbox) -> Covers,
    ) {
        let Ok(_work) = toolbox_storage::work() else {
            return;
        };
        let Ok(dir) = tempfile::tempdir() else { return };
        let home = toolbox_storage::shared_home(root);
        let Ok(profile) = score_engine::Profile::open_shared(dir.path(), &home) else {
            return;
        };
        for (hash, indices) in self.slots {
            if self.page.upgrade().is_none() {
                break;
            }
            let Some(pixels) = profile
                .beatmap_cover(&hash)
                .ok()
                .flatten()
                .and_then(|bytes| thumbnail(&bytes, bounds))
            else {
                continue;
            };
            // Only the current page owns the strong handle. Check again on
            // delivery, even if the next page has identical hashes and length.
            let page = self.page.clone();
            let (done, wait) = mpsc::sync_channel(1);
            if ui
                .upgrade_in_event_loop(move |ui| {
                    if page.upgrade().is_some() {
                        let covers = get(&ui);
                        let image = display(&pixels);
                        for index in indices {
                            covers.set_row_data(index, image.clone());
                        }
                    }
                    let _ = done.try_send(());
                })
                .is_err()
                || wait
                    .recv_timeout(std::time::Duration::from_secs(3))
                    .is_err()
            {
                break;
            }
        }
    }
}

/// One lazy worker per view. Replace pending pages instead of queuing searches.
pub(crate) fn loader(
    ui: &Toolbox,
    bounds: (u32, u32),
    get: fn(&Toolbox) -> Covers,
    set: fn(&Toolbox, Covers),
) -> impl Fn(ModelRc<SharedString>, bool) + 'static {
    let weak = ui.as_weak();
    let worker = RefCell::new(None);
    let active = RefCell::new((Vec::<SharedString>::new(), Arc::new(())));
    move |keys, refresh| {
        let Some(ui) = weak.upgrade() else { return };
        let ids: Vec<_> = keys.iter().collect();
        if !refresh && active.borrow().0 == ids {
            return;
        }
        let mut slots = BTreeMap::<String, Vec<usize>>::new();
        for (index, id) in ids.iter().enumerate() {
            if id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()) {
                slots
                    .entry(id.to_ascii_lowercase())
                    .or_default()
                    .push(index);
            }
        }
        let token = Arc::new(());
        let page = Arc::downgrade(&token);
        let count = ids.len();
        active.replace((ids, token));
        set(
            &ui,
            ModelRc::new(VecModel::from(vec![Image::default(); count])),
        );
        if slots.is_empty() {
            return;
        }
        let mut worker = worker.borrow_mut();
        if worker.is_none() {
            *worker = Queue::start(ui.as_weak(), bounds, get);
        }
        if let Some(queue) = worker.as_ref()
            && let Ok(mut pending) = queue.latest.lock()
        {
            *pending = Some(Request { slots, page });
            if !matches!(
                queue.wake.try_send(()),
                Err(mpsc::TrySendError::Disconnected(()))
            ) {
                return;
            }
        }
        *worker = None;
        active.borrow_mut().0.clear();
    }
}

// Only trusted, embedded illustrations use this path. Never parse a library
// file as SVG. Keep at most eight 560×240 buffers (4.1 MiB of RGBA per view).
fn illustration(svg: &[u8]) -> Option<SharedPixelBuffer<slint::Rgba8Pixel>> {
    let tree = resvg::usvg::Tree::from_data(svg, &Default::default()).ok()?;
    let mut buffer = SharedPixelBuffer::new(560, 240);
    let mut pixmap = resvg::tiny_skia::PixmapMut::from_bytes(buffer.make_mut_bytes(), 560, 240)?;
    let transform = resvg::tiny_skia::Transform::from_scale(
        560. / tree.size().width(),
        240. / tree.size().height(),
    );
    resvg::render(&tree, transform, &mut pixmap);
    Some(buffer)
}

pub(crate) fn load_samples(
    ui: &Toolbox,
    sources: [&'static [u8]; 8],
    get: fn(&Toolbox) -> Covers,
    set: fn(&Toolbox, Covers),
) {
    // The model itself is the cache and the in-flight marker. It belongs to
    // this window, so no pixels are allocated until a sample page is requested.
    if get(ui).row_count() != 0 {
        return;
    }
    let weak = ui.as_weak();
    let started = std::thread::Builder::new()
        .name("sample-artwork".into())
        .spawn(move || {
            for (index, source) in sources.into_iter().enumerate() {
                let Some(pixels) = illustration(source) else {
                    continue;
                };
                if weak
                    .upgrade_in_event_loop(move |ui| {
                        get(&ui).set_row_data(index, Image::from_rgba8_premultiplied(pixels));
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
    if started.is_ok() {
        set(
            ui,
            ModelRc::new(VecModel::from(vec![Image::default(); sources.len()])),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_and_oversized_art_and_preserves_aspect_ratio()
    -> Result<(), image::ImageError> {
        assert!(thumbnail(b"broken", (160, 112)).is_none());
        assert!(thumbnail(b"\x89PNG\r\n\x1a\n", (160, 112)).is_none());
        let mut file = std::io::Cursor::new(Vec::new());
        RgbaImage::new(4097, 1).write_to(&mut file, image::ImageFormat::Png)?;
        assert!(thumbnail(file.get_ref(), (160, 112)).is_none());
        let mut file = std::io::Cursor::new(Vec::new());
        RgbaImage::new(320, 180).write_to(&mut file, image::ImageFormat::Png)?;
        assert_eq!(
            thumbnail(file.get_ref(), (160, 112)).map(|p| p.dimensions()),
            Some((160, 90))
        );
        Ok(())
    }
}
