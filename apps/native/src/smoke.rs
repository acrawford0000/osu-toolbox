//! Drive the compiled window and record only its own framebuffer.
use crate::{Draft, Toolbox};
use slint::{
    ComponentHandle,
    platform::{Key, WindowEvent},
};
use std::{path::Path, time::Duration};

#[cfg(test)]
pub(crate) fn headless() -> Result<Toolbox, Box<dyn std::error::Error>> {
    use slint::platform::{
        self,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };
    use std::rc::Rc;
    struct Headless;
    impl platform::Platform for Headless {
        fn create_window_adapter(
            &self,
        ) -> Result<Rc<dyn platform::WindowAdapter>, slint::PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }
    platform::set_platform(Box::new(Headless))?;
    Ok(Toolbox::new()?)
}

pub(crate) fn key(ui: &impl ComponentHandle, text: slint::SharedString) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
}

pub(crate) fn capture(
    ui: &impl slint::ComponentHandle,
    dir: &Path,
    name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let frame = ui.window().take_snapshot()?;
    let file = std::fs::File::create_new(dir.join(format!("{name}.png")))?;
    let mut encoder = png::Encoder::new(file, frame.width(), frame.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(frame.as_bytes())?;
    Ok(())
}

pub(crate) fn run(ui: &Toolbox) -> Result<(), Box<dyn std::error::Error>> {
    use std::rc::Rc;
    let dir = tempfile::Builder::new()
        .prefix("toolbox-native-")
        .tempdir()?
        .keep();
    println!("Evidence {}", dir.display());
    let weak = ui.as_weak();
    let passed = Rc::new(std::cell::Cell::new(false));
    let result = passed.clone();
    let timer = slint::Timer::default();
    let mut step = 0;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(500),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let d = ui.global::<Draft>();
            let check = (|| -> Result<(), Box<dyn std::error::Error>> {
                match step {
                    0 if !ui.get_standalone() => {
                        capture(&ui, &dir, "home")?;
                        for ch in "/storyboard lyric".chars() {
                            key(&ui, ch.to_string().into());
                        }
                    }
                    1 if !ui.get_standalone() => {
                        capture(&ui, &dir, "search")?;
                        key(&ui, Key::Return.into());
                    }
                    2 => {
                        if ui.get_route() != "lyric-storyboard" {
                            return Err("Launcher did not open the editor".into());
                        }
                        capture(&ui, &dir, "empty")?;
                        d.set_source(
                            "[00:01.20]The lift stops on twelve\\n[00:03.50]A blue lamp blinks"
                                .replace("\\n", "\n")
                                .into(),
                        );
                        d.invoke_edit();
                        d.invoke_jump(1);
                        if d.get_time() != 1400 || d.get_cue() != "The lift stops on twelve" {
                            return Err("First jump failed".into());
                        }
                    }
                    3 => {
                        capture(&ui, &dir, "preview")?;
                        d.set_playing(true);
                    }
                    4 => {
                        if d.get_time() <= 1400 {
                            return Err("Playback stalled".into());
                        }
                        // A slow snapshot can span the second cue. Exercise navigation
                        // from a deterministic playhead after checking live progress.
                        d.invoke_seek(1400);
                        d.invoke_jump(1);
                        if d.get_time() != 3700 {
                            return Err("Second jump failed".into());
                        }
                        d.set_source("invalid".into());
                        d.invoke_edit();
                        if d.get_playing() || d.get_duration() != 0 {
                            return Err("Edit did not invalidate playback".into());
                        }
                    }
                    5 => {
                        capture(&ui, &dir, "invalid")?;
                        result.set(true);
                        slint::quit_event_loop()?;
                    }
                    _ => {}
                }
                Ok(())
            })();
            if let Err(e) = check {
                eprintln!("Step {step}: {e}");
                let _ = slint::quit_event_loop();
            }
            step += 1;
        },
    );
    ui.run()?;
    if !passed.get() {
        return Err("Native smoke failed".into());
    }
    Ok(())
}

/// Capture the actual native framebuffer. Each route is checked in a fresh sandbox.
pub(crate) fn catalog(ui: &Toolbox) -> Result<(), Box<dyn std::error::Error>> {
    use crate::bindings::{Preferences, ThemeState};
    use std::rc::Rc;
    let dir = tempfile::Builder::new()
        .prefix("toolbox-render-")
        .tempdir()?
        .keep();
    println!("Evidence {}", dir.display());
    let mut steps = if ui.get_standalone() {
        match ui.get_route().as_str() {
            "replay-viewer" => vec!["standalone", "compare", "options", "settings"],
            "skin-studio" => vec!["standalone", "studio", "settings"],
            _ => vec!["standalone", "settings"],
        }
    } else {
        vec![
            "home",
            "settings",
            "theme",
            "light",
            "groups",
            "cards",
            "shortcuts",
            "beatmap-auditor",
            "beatmap-explorer",
            "chart",
            "collection-manager",
            "lyric-storyboard",
            "mapset-verifier",
            "medal-browser",
            "playstyle-analyzer",
            "replay-manager",
            "replay-viewer",
            "compare",
            "options",
            "score-downloader",
            "score-explorer",
            "skin-studio",
            "studio",
            "tournament-client",
        ]
    }
    .into_iter();
    let weak = ui.as_weak();
    let mut current = None;
    let mut waits = 0;
    let timer = slint::Timer::default();
    let done = Rc::new(std::cell::Cell::new(false));
    let flag = done.clone();
    ui.global::<ThemeState>().set_choice(1);
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(650),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if current == Some("settings")
                && ui
                    .global::<crate::bindings::Preferences>()
                    .get_folders_busy()
            {
                waits += 1;
                if waits > 15 {
                    eprintln!("Settings folder list did not settle");
                    let _ = slint::quit_event_loop();
                }
                return;
            }
            if let Some(name) = current {
                if let Err(e) = capture(&ui, &dir, name) {
                    eprintln!("Capture failed: {e}");
                    let _ = slint::quit_event_loop();
                    return;
                }
                println!("Captured {name}");
            }
            current = steps.next();
            let Some(name) = current else {
                flag.set(true);
                let _ = slint::quit_event_loop();
                return;
            };
            let theme = ui.global::<ThemeState>();
            let prefs = ui.global::<Preferences>();
            theme.set_open(name == "theme");
            ui.set_settings_open(name == "settings");
            theme.set_choice(if name == "light" { 2 } else { 1 });
            prefs.set_layout(match name {
                "groups" => 1,
                "cards" => 2,
                "shortcuts" => 3,
                _ => 0,
            });
            if matches!(name, "compare" | "options" | "studio") {
                ui.set_viewer_section(name.into());
                return;
            }
            ui.set_viewer_section("viewer".into());
            if !matches!(
                name,
                "home"
                    | "standalone"
                    | "theme"
                    | "settings"
                    | "light"
                    | "groups"
                    | "cards"
                    | "shortcuts"
            ) {
                ui.set_route(name.into());
            }
        },
    );
    ui.run()?;
    if !done.get() {
        return Err("Capture incomplete".into());
    }
    Ok(())
}
