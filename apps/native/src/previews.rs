//! Decode selected launcher artwork off the event loop, with one request in flight.
use crate::Toolbox;
use slint::{ComponentHandle, Timer, TimerMode};
use std::{sync::mpsc::sync_channel, time::Duration};
include!(concat!(env!("OUT_DIR"), "/previews.rs"));
const THEMES: [&str; 9] = [
    "dark",
    "light",
    "bento",
    "serika",
    "nord",
    "catppuccin",
    "paper",
    "osu-web",
    "discord",
];
pub(crate) fn connect(ui: &Toolbox) -> Timer {
    let (tx, rx) = sync_channel::<(String, i32)>(1);
    let (out, result) = sync_channel(1);
    std::thread::spawn(move || {
        for (id, index) in rx {
            let palette = THEMES.get(index as usize).unwrap_or(&"dark");
            let frame = thumbnail(&format!("{id}-{palette}"))
                .and_then(|data| {
                    image::load_from_memory_with_format(data, image::ImageFormat::WebP).ok()
                })
                .map(|image| image.into_rgba8());
            if out.send(((id, index), frame)).is_err() {
                break;
            }
        }
    });
    let timer = Timer::default();
    let weak = ui.as_weak();
    let mut requested = None;
    timer.start(TimerMode::Repeated, Duration::from_millis(40), move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_standalone() || !ui.get_route().is_empty() {
            return;
        }
        let key = (ui.get_preview_id().to_string(), ui.get_palette_index());
        if let Ok((done, Some(frame))) = result.try_recv()
            && done == key
        {
            let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                frame.as_raw(),
                frame.width(),
                frame.height(),
            );
            ui.set_thumbnail(slint::Image::from_rgba8(buf));
            ui.set_loaded_id(done.0.into());
        }
        if requested.as_ref() != Some(&key) && tx.try_send(key.clone()).is_ok() {
            requested = Some(key);
        }
    });
    timer
}
