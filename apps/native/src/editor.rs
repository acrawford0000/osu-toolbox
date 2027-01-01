use crate::{
    Draft, Toolbox, export,
    lyrics::{self, Project, Timeline},
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    cell::RefCell,
    io::{Read, Write},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const STYLES: [&str; 3] = ["fade", "bold", "cut"];
const POSITIONS: [&str; 3] = ["bottom", "center", "top"];

fn snapshot(d: &Draft<'_>) -> Project {
    Project {
        source: d.get_source().into(),
        offset: d.get_offset().into(),
        tail: d.get_tail().into(),
        color: d.get_tint().into(),
        style: STYLES[d.get_style().clamp(0, 2) as usize].into(),
        position: POSITIONS[d.get_position().clamp(0, 2) as usize].into(),
        version: 1,
    }
}

fn load(d: &Draft<'_>, p: Project) {
    d.set_source(p.source.into());
    d.set_offset(p.offset.into());
    d.set_tail(p.tail.into());
    d.set_tint(p.color.into());
    d.set_style(
        STYLES
            .iter()
            .position(|s| *s == p.style)
            .unwrap_or_default() as i32,
    );
    d.set_position(
        POSITIONS
            .iter()
            .position(|s| *s == p.position)
            .unwrap_or_default() as i32,
    );
    d.invoke_edit();
    d.set_dirty(false);
}

struct Preview {
    project: Project,
    timeline: Arc<Timeline>,
}

impl Preview {
    fn show(&self, d: &Draft<'_>, t: i32) {
        let t = t.clamp(0, self.timeline.duration);
        d.set_time(t);
        d.set_progress(t as f32);
        d.set_previous(self.timeline.previous(t).is_some());
        d.set_next(self.timeline.next(t).is_some());
        d.set_current(if self.timeline.current(t).is_some() {
            self.timeline.cues.partition_point(|c| c.start <= t) as i32
        } else {
            0
        });
        if t == self.timeline.duration {
            d.set_playing(false);
        }
        d.set_current_clock(lyrics::clock(t).into());
        if let Some(c) = self.timeline.current(t) {
            d.set_alpha(lyrics::alpha(c, t, &self.project));
            if d.get_cue().as_str() != c.text {
                d.set_cue(c.text.as_str().into());
            }
            d.set_badge(
                format!(
                    "Cue {} of {}",
                    self.timeline.cues.partition_point(|c| c.start <= t),
                    self.timeline.cues.len()
                )
                .into(),
            );
        } else {
            d.set_cue(Default::default());
            d.set_badge(Default::default());
        }
    }
}

enum Outcome {
    Loaded(Project),
    Saved,
    Cancelled,
}

fn read(path: &Path) -> Result<Project, String> {
    let mut data = Vec::new();
    let file = osu_media::open_file(path).map_err(|_| "Cannot open file.")?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("Choose a regular file.".into());
    }
    file.take(lyrics::PROJECT_LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Cannot read file.")?;
    lyrics::open_file(
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default(),
        &data,
    )
}

const OUTPUT: &str = "Choose a new name in a writable folder outside osu! and Toolbox.";

fn save(mut path: PathBuf, extension: &str, data: &[u8]) -> Result<(), &'static str> {
    let invalid = match extension {
        "json" => "Choose a valid new filename ending in .json.",
        "srt" => "Choose a valid new filename ending in .srt.",
        "zip" => "Choose a valid new filename ending in .zip.",
        _ => return Err("Unsupported output format."),
    };
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    let name = path.file_name().and_then(|n| n.to_str()).ok_or(invalid)?;
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        || name.len() > 255
        || name.contains(['\\', '<', '>', ':', '"', '|', '?', '*'])
        || name.chars().any(char::is_control)
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| n.chars().count() == 1 && n.chars().all(char::is_numeric))
        })
    {
        return Err(invalid);
    }
    let parent = path.parent().ok_or(OUTPUT)?;
    let guard = crate::destination::Guard::new(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|_| OUTPUT)?;
    tmp.write_all(data)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| OUTPUT)?;
    guard.check(parent)?;
    tmp.persist_noclobber(&path).map_err(|err| {
        if err.error.kind() == std::io::ErrorKind::AlreadyExists {
            "File already exists. Choose a new name."
        } else {
            OUTPUT
        }
    })?;
    Ok(())
}

fn file(action: &str, project: &Project) -> Result<Outcome, String> {
    if action == "open" {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Timed text or project", &["lrc", "srt", "txt", "json"])
            .pick_file()
        else {
            return Ok(Outcome::Cancelled);
        };
        return read(&path).map(Outcome::Loaded);
    }
    if action != "project" {
        return Err("Unknown file operation.".into());
    }
    save_as(
        "Save a new lyric project",
        "json",
        project.to_json()?.as_bytes(),
    )
}

fn save_as(title: &str, ext: &str, data: &[u8]) -> Result<Outcome, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(title, &[ext])
        .set_file_name(format!("lyric-storyboard.{ext}"))
        .save_file()
    else {
        return Ok(Outcome::Cancelled);
    };
    save(path, ext, data)?;
    Ok(Outcome::Saved)
}

const CANCELLED: &str = "Export cancelled.";

fn subtitle_preview(d: &Draft<'_>, timeline: &Timeline) -> Option<lyrics::SubtitleShift> {
    d.set_status(Default::default());
    let range =
        timeline.subtitle_shift(d.get_first_cue(), d.get_last_cue(), d.get_shift().as_str());
    d.set_range_valid(range.is_ok());
    match range {
        Ok(range) => {
            d.set_range_message(range.preview(&timeline.cues).into());
            Some(range)
        }
        Err(error) => {
            d.set_range_message(error.into());
            None
        }
    }
}

fn prepare_subtitles(
    d: &Draft<'_>,
    timeline: &Timeline,
    saving: bool,
) -> Option<lyrics::SubtitleShift> {
    if d.get_busy() || d.get_confirm() || d.get_srt_open() != saving {
        return None;
    }
    if !saving {
        d.set_playing(false);
        let choices = timeline
            .cues
            .iter()
            .enumerate()
            .map(|(index, cue)| {
                slint::SharedString::from(format!("{} · {}", index + 1, lyrics::clock(cue.start)))
            })
            .collect::<Vec<_>>();
        d.set_cue_numbers(Rc::new(slint::VecModel::from(choices)).into());
        d.set_first_cue(0);
        d.set_last_cue(timeline.cues.len() as i32 - 1);
        d.set_shift("0".into());
    }
    let range = subtitle_preview(d, timeline)?;
    d.set_busy(true);
    d.set_srt_checking(!saving);
    d.set_srt_open(true);
    d.set_status(
        if saving {
            "Saving SRT…"
        } else {
            "Checking subtitles…"
        }
        .into(),
    );
    Some(range)
}

fn finish_subtitles(d: &Draft<'_>, result: Result<Option<Outcome>, String>) {
    let checking = d.get_srt_checking();
    d.set_srt_checking(false);
    d.set_busy(false);
    match result {
        Ok(None) => {
            d.set_status(Default::default());
        }
        Ok(Some(Outcome::Saved)) => {
            d.set_status("SRT saved.".into());
            d.set_srt_open(false);
        }
        Ok(Some(_)) => d.set_status("Save cancelled.".into()),
        Err(message) => {
            if checking {
                d.set_srt_open(false);
            }
            d.set_status(message.into());
        }
    }
}

fn subtitles(ui: &Toolbox, timeline: &Arc<Timeline>, saving: bool) {
    let Some(range) = prepare_subtitles(&ui.global(), timeline, saving) else {
        return;
    };
    let weak = ui.as_weak();
    let timeline = Arc::clone(timeline);
    std::thread::spawn(move || {
        // SRT timestamps have fixed width. Preflight once on open, then only
        // recheck the selected boundaries while typing. Validate again on save.
        let result = export::subtitles(&timeline.cues, &range).and_then(|bytes| {
            if saving {
                save_as("Save corrected subtitles", "srt", &bytes).map(Some)
            } else {
                Ok(None)
            }
        });
        let _ = weak.upgrade_in_event_loop(move |ui| finish_subtitles(&ui.global(), result));
    });
}

// The busy guard serializes exports. This flag carries no other data.
fn check_render(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Relaxed) {
        Err(CANCELLED.into())
    } else {
        Ok(())
    }
}

fn finish_render(
    cancelled: &AtomicBool,
    result: Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    check_render(cancelled)?;
    result
}

fn render_zip(ui: &Toolbox, project: Project, cancelled: Arc<AtomicBool>) {
    let d = ui.global::<Draft>();
    cancelled.store(false, Ordering::Relaxed);
    d.set_rendering(true);
    d.set_busy(true);
    d.set_status("Rendering storyboard…".into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = export::archive_with_check(&project, || check_render(&cancelled));
        let _ = weak.upgrade_in_event_loop(move |ui| {
            let d = ui.global::<Draft>();
            // Serialize the transition to Save As with Cancel on the UI thread.
            // A click after the worker finished still discards the queued bytes.
            let bytes = match finish_render(&cancelled, result) {
                Ok(bytes) => bytes,
                Err(message) => {
                    d.set_busy(false);
                    d.set_rendering(false);
                    d.set_status(message.into());
                    return;
                }
            };
            d.set_rendering(false);
            d.set_status("Choose a new ZIP filename.".into());
            let weak = ui.as_weak();
            std::thread::spawn(move || {
                let result = save_as("Save a new storyboard ZIP", "zip", &bytes);
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    let d = ui.global::<Draft>();
                    d.set_busy(false);
                    d.set_status(match result {
                        Ok(Outcome::Saved) => "Storyboard ZIP saved.".into(),
                        Ok(_) => "Save cancelled.".into(),
                        Err(message) => message.into(),
                    });
                });
            });
        });
    });
}

// Match RangeValue's seconds or minutes:seconds input without rounding through floats.
pub(crate) fn clock_ms(input: &str) -> Option<i32> {
    fn digits(part: &str) -> Option<i32> {
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    }

    let input = input.trim();
    let (minutes, rest) = match input.split_once(':') {
        Some((m, rest)) => (digits(m)?, rest),
        None => (0, input),
    };
    let (seconds, millis) = match rest.split_once(['.', ',']) {
        Some((whole, fraction)) if (1..=3).contains(&fraction.len()) => (
            digits(whole)?,
            digits(fraction)? * [0, 100, 10, 1][fraction.len()],
        ),
        Some(_) => return None,
        None => (digits(rest)?, 0),
    };
    if input.contains(':') && seconds >= 60 {
        return None;
    }
    minutes
        .checked_mul(60)?
        .checked_add(seconds)?
        .checked_mul(1000)?
        .checked_add(millis)
}

pub(crate) fn connect(ui: &Toolbox) -> Timer {
    let d = ui.global::<Draft>();
    let preview = Rc::new(RefCell::new(None::<Preview>));
    let pending = std::sync::Arc::new(std::sync::Mutex::new(None::<Project>));
    let weak = ui.as_weak();
    let state = preview.clone();
    d.on_edit(move || {
        let Some(ui) = weak.upgrade() else { return };
        let d = ui.global::<Draft>();
        d.set_playing(false);
        d.set_status(Default::default());
        d.set_badge(Default::default());
        let project = snapshot(&d);
        d.set_dirty(true);
        let mut current = state.borrow_mut();
        *current = None;
        d.set_duration(0);
        match lyrics::parse(&project) {
            Ok(timeline) => {
                let Ok(rgb) = u32::from_str_radix(project.color.trim_start_matches('#'), 16) else {
                    d.set_message("Use #RRGGBB.".into());
                    return;
                };
                d.set_ink(slint::Color::from_argb_encoded(rgb | 0xff000000));
                d.set_message("Timing valid. Positive offsets move text later.".into());
                d.set_duration(timeline.duration);
                d.set_end_clock(lyrics::clock(timeline.duration).into());
                let choices: Vec<slint::SharedString> = std::iter::once("Between cues".into())
                    .chain(timeline.cues.iter().map(|c| {
                        format!(
                            "{} · {}",
                            lyrics::clock(c.start),
                            c.text.chars().take(60).collect::<String>()
                        )
                        .into()
                    }))
                    .collect();
                d.set_choices(Rc::new(slint::VecModel::from(choices)).into());
                let next = Preview {
                    project,
                    timeline: Arc::new(timeline),
                };
                next.show(&d, 0);
                *current = Some(next);
            }
            Err(msg) => d.set_message(msg.into()),
        }
    });
    let weak = ui.as_weak();
    let state = preview.clone();
    d.on_srt(move |saving| {
        if let (Some(ui), Some(p)) = (weak.upgrade(), state.borrow().as_ref()) {
            subtitles(&ui, &p.timeline, saving);
        }
    });
    let weak = ui.as_weak();
    let state = preview.clone();
    d.on_range_changed(move || {
        if let (Some(ui), Some(p)) = (weak.upgrade(), state.borrow().as_ref()) {
            let d = ui.global::<Draft>();
            if d.get_srt_open() && !d.get_busy() {
                subtitle_preview(&d, &p.timeline);
            }
        }
    });
    let weak = ui.as_weak();
    let state = preview.clone();
    d.on_parse_clock(|input| clock_ms(input.as_str()).unwrap_or(-1));
    d.on_seek(move |t| {
        if let (Some(ui), Some(p)) = (weak.upgrade(), state.borrow().as_ref()) {
            ui.global::<Draft>().set_playing(false);
            p.show(&ui.global(), t);
        }
    });
    let weak = ui.as_weak();
    let state = preview.clone();
    d.on_choose(move |i| {
        if let (Some(ui), Some(p)) = (weak.upgrade(), state.borrow().as_ref())
            && let Some(c) = p.timeline.cues.get(i.wrapping_sub(1) as usize)
        {
            let d = ui.global::<Draft>();
            d.set_playing(false);
            p.show(&d, c.jump(&p.project));
        }
    });
    let weak = ui.as_weak();
    let state = preview.clone();
    d.on_jump(move |direction| {
        if let (Some(ui), Some(p)) = (weak.upgrade(), state.borrow().as_ref()) {
            let d = ui.global::<Draft>();
            d.set_playing(false);
            let cue = if direction < 0 {
                p.timeline.previous(d.get_time())
            } else {
                p.timeline.next(d.get_time())
            };
            if let Some(c) = cue {
                p.show(&d, c.jump(&p.project));
            }
        }
    });
    let weak = ui.as_weak();
    let replacement = pending.clone();
    d.on_replace(move |accept| {
        let Some(ui) = weak.upgrade() else { return };
        let d = ui.global::<Draft>();
        let p = replacement.lock().ok().and_then(|mut g| g.take());
        d.set_confirm(false);
        if accept {
            if !d.get_replacing() {
                load(&d, Project::default());
            } else if let Some(p) = p {
                load(&d, p);
            } else {
                d.set_status("Could not replace the draft. Reopen the file.".into());
            }
        }
    });
    let weak = ui.as_weak();
    let cancelled = Arc::new(AtomicBool::new(false));
    d.on_file(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        let d = ui.global::<Draft>();
        if action == "cancel" {
            if d.get_rendering() {
                cancelled.store(true, Ordering::Relaxed);
                d.set_status("Cancelling export…".into());
            }
            return;
        }
        if d.get_busy() || d.get_confirm() || d.get_srt_open() {
            return;
        }
        d.set_playing(false);
        let p = snapshot(&d);
        if action == "zip" {
            render_zip(&ui, p, Arc::clone(&cancelled));
            return;
        }
        d.set_busy(true);
        let action = action.to_string();
        let weak = weak.clone();
        let pending = pending.clone();
        std::thread::spawn(move || {
            let result = file(&action, &p);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let d = ui.global::<Draft>();
                d.set_busy(false);
                match result {
                    Ok(Outcome::Loaded(p)) if d.get_dirty() || !d.get_source().is_empty() => {
                        if let Ok(mut slot) = pending.lock() {
                            *slot = Some(p);
                        } else {
                            return;
                        }
                        d.set_replacing(true);
                        d.set_confirm(true);
                    }
                    Ok(Outcome::Loaded(p)) => load(&d, p),
                    Ok(Outcome::Saved) => {
                        d.set_dirty(snapshot(&d) != p);
                        d.set_status("Project saved.".into());
                    }
                    Ok(Outcome::Cancelled) if action == "open" => {
                        d.set_status("Open cancelled.".into())
                    }
                    Ok(Outcome::Cancelled) => d.set_status("Save cancelled.".into()),
                    Err(msg) => d.set_status(msg.into()),
                }
            });
        });
    });
    let weak = ui.as_weak();
    let timer = Timer::default();
    let mut last = Instant::now();
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        let elapsed = last.elapsed().as_millis().min(i32::MAX as u128) as i32;
        last += Duration::from_millis(elapsed as u64);
        if let (Some(ui), Some(p)) = (weak.upgrade(), preview.borrow().as_ref()) {
            let d = ui.global::<Draft>();
            if d.get_playing() {
                p.show(&d, d.get_time().saturating_add(elapsed));
            }
        }
    });
    timer
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{error::Error, fs};

    #[test]
    fn clock_keyboard_rejects_malformed_input_and_seeks_on_enter() -> Result<(), Box<dyn Error>> {
        use crate::smoke::key;
        use slint::platform::{Key, update_timers_and_animations};
        let ui = crate::smoke::headless()?;
        ui.set_route("lyric-storyboard".into());
        ui.show()?;
        let _timer = connect(&ui);
        let d = ui.global::<Draft>();
        d.on_file(|_| panic!("Unexpected file action"));
        d.on_srt(|_| panic!("Unexpected subtitle action"));
        d.set_source("[00:01]First\n[01:05]Last".into());
        d.invoke_edit();
        d.invoke_seek(1400);
        update_timers_and_animations();
        ui.invoke_focus_page();
        // Walk focus order without relying on the number of other controls.
        for _ in 0..32 {
            if d.get_clock_focused() {
                break;
            }
            key(&ui, Key::Tab.into());
            update_timers_and_animations();
        }
        assert!(
            d.get_clock_focused(),
            "clock must be reachable from the text editor"
        );
        for (text, expected) in [("1:60", 1400), ("1:02.250", 62250)] {
            for c in text.chars() {
                key(&ui, c.to_string().into());
            }
            key(&ui, Key::Return.into());
            update_timers_and_animations();
            assert_eq!(d.get_time(), expected, "{text}");
            assert_eq!(d.get_clock_focused(), expected == 1400, "{text}");
        }
        assert_eq!(d.get_current_clock(), "01:02.250");
        assert!(!d.get_playing());
        ui.hide()?;
        Ok(())
    }

    #[test]
    fn subtitle_retry_preserves_edits_and_position() -> Result<(), Box<dyn Error>> {
        use slint::platform;
        let ui = crate::smoke::headless()?;
        ui.set_route("lyric-storyboard".into());
        ui.show()?;
        let _timer = connect(&ui);
        let d = ui.global::<Draft>();
        d.set_source("[00:01]First\n[00:02]Last".into());
        d.set_offset("150".into());
        d.invoke_edit();
        d.invoke_seek(1400);
        d.set_playing(true);
        let draft = snapshot(&d);
        let timeline = lyrics::parse(&draft)?;
        assert!(prepare_subtitles(&d, &timeline, false).is_some());
        assert!(d.get_srt_open() && d.get_srt_checking() && ui.get_history_blocked());
        assert!(!d.get_playing());
        finish_subtitles(&d, Err("Too large.".into()));
        assert!(!ui.get_history_blocked() && !d.get_srt_open());
        assert!(prepare_subtitles(&d, &timeline, false).is_some());
        finish_subtitles(&d, Ok(None));
        assert!(ui.get_history_blocked());
        assert_eq!((d.get_first_cue(), d.get_last_cue()), (0, 1));
        d.set_first_cue(1);
        d.set_shift("-1".into());
        d.invoke_range_changed();
        assert!(!d.get_range_valid());
        assert!(prepare_subtitles(&d, &timeline, true).is_none());
        d.set_shift("100".into());
        d.invoke_range_changed();
        assert!(d.get_range_valid() && d.get_range_message().contains("00:02.250"));
        for result in [
            Ok(Some(Outcome::Cancelled)),
            Err(OUTPUT.into()),
            Ok(Some(Outcome::Saved)),
        ] {
            assert!(prepare_subtitles(&d, &timeline, true).is_some());
            assert!(prepare_subtitles(&d, &timeline, true).is_none());
            finish_subtitles(&d, result);
            assert_eq!(snapshot(&d), draft);
            assert_eq!(d.get_time(), 1400);
            assert!(d.get_dirty());
            assert_eq!(d.get_shift(), "100");
            assert_eq!(d.get_first_cue(), 1);
        }
        assert!(!ui.get_history_blocked() && !d.get_srt_open());
        assert_eq!(d.get_status(), "SRT saved.");
        assert!(prepare_subtitles(&d, &timeline, false).is_some());
        assert_eq!(d.get_shift(), "0");
        assert_eq!(d.get_first_cue(), 0);
        platform::update_timers_and_animations();
        crate::smoke::key(&ui, platform::Key::Escape.into());
        assert!(d.get_srt_open());
        finish_subtitles(&d, Ok(None));
        platform::update_timers_and_animations();
        crate::smoke::key(&ui, platform::Key::Escape.into());
        assert!(!d.get_srt_open());
        ui.set_route("".into());
        ui.set_route("lyric-storyboard".into());
        assert_eq!(snapshot(&d), draft);
        assert_eq!(d.get_time(), 1400);
        ui.hide()?;
        Ok(())
    }

    #[test]
    fn corrected_subtitles_reopen_once_and_never_replace_files() -> Result<(), Box<dyn Error>> {
        let project = Project {
            source: "[offset:100]\n[00:01.10][00:05.10]Lift 2\n[00:02.10]\n[00:03.10]Hall 東"
                .into(),
            offset: "+250".into(),
            ..Project::default()
        };
        let t = lyrics::parse(&project)?;
        assert!(t.subtitle_shift(0, 0, "1001").is_err());
        let bytes = export::subtitles(&t.cues, &t.subtitle_shift(0, 0, "+1000")?)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("corrected.srt");
        assert!(save(path.with_extension("txt"), "srt", &bytes).is_err());
        save(path.with_extension(""), "srt", &bytes)?;
        assert!(save(path.clone(), "srt", b"replacement").is_err());
        let copy = read(&path)?;
        assert_eq!(copy.offset, "0");
        assert_eq!(
            copy.source,
            "1\r\n00:00:02,250 --> 00:00:03,250\r\nLift 2\r\n\r\n2\r\n00:00:03,250 --> 00:00:05,250\r\nHall 東\r\n\r\n3\r\n00:00:05,250 --> 00:00:08,250\r\nLift 2\r\n\r\n"
        );
        assert_eq!(lyrics::parse(&copy)?.cues[0].start, 2250);
        assert_eq!(t.cues[0].start, 1250);
        fs::write(dir.path().join("osu!.db"), [])?;
        assert!(save(dir.path().join("protected.srt"), "srt", &bytes).is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 2);
        Ok(())
    }

    #[test]
    fn clock_accepts_seconds_and_round_trips_preview_times() {
        for t in [0, 1, 1249, 59999, 60000, 14_400_000] {
            assert_eq!(clock_ms(&lyrics::clock(t)), Some(t));
        }
        assert_eq!(clock_ms("1.249"), Some(1249));
        assert_eq!(clock_ms(" 61,2 "), Some(61_200));
        assert_eq!(clock_ms("1:1.02"), Some(61_020));
        assert_eq!(clock_ms("60"), Some(60_000));
    }

    #[test]
    fn clock_rejects_invalid_parts_and_overflow() {
        for input in [
            "",
            "-1",
            "+1",
            "1e3",
            "0:60",
            "1:",
            ":2",
            "1:2:3",
            "2.",
            "1.2345",
            "NaN",
            "2147483.648",
            "99999999:01",
        ] {
            assert_eq!(clock_ms(input), None, "{input}");
        }
    }

    #[test]
    fn cancellation_discards_queued_zip_before_save_as() {
        let cancelled = AtomicBool::new(false);
        let queued = Ok(vec![1, 2, 3]);
        cancelled.store(true, Ordering::Relaxed);
        assert_eq!(
            finish_render(&cancelled, queued).expect_err("invalid or cancelled fixture must fail"),
            "Export cancelled."
        );
        cancelled.store(false, Ordering::Relaxed);
        assert_eq!(finish_render(&cancelled, Ok(vec![4])), Ok(vec![4]));
    }

    #[test]
    fn unfinished_project_reopens_and_existing_file_survives_retry() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let project = Project {
            source: "Unfinished draft".into(),
            offset: "-".into(),
            position: "top".into(),
            ..Project::default()
        };
        save(
            root.path().join("draft"),
            "json",
            project.to_json()?.as_bytes(),
        )?;
        let path = root.path().join("draft.json");
        assert_eq!(read(&path)?, project);
        assert!(save(path.clone(), "json", b"replacement").is_err());
        assert_eq!(read(&path)?, project);
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn storyboard_reopens_as_zip_with_referenced_image() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let project = Project {
            source: "[00:01]Sample".into(),
            ..Project::default()
        };
        let path = root.path().join("storyboard.ZIP");
        save(path.clone(), "zip", &export::archive(&project)?)?;
        let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
        let mut osb = String::new();
        archive
            .by_name("storyboard.osb")?
            .read_to_string(&mut osb)?;
        assert!(osb.contains("sb/lyrics/0001.png"));
        let mut signature = [0; 8];
        archive
            .by_name("sb/lyrics/0001.png")?
            .read_exact(&mut signature)?;
        assert_eq!(&signature, b"\x89PNG\r\n\x1a\n");
        Ok(())
    }

    #[test]
    fn invalid_names_and_missing_folders_leave_no_files() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        for name in [
            "draft.zip",
            "draft.json.",
            "bad:stream.json",
            "NUL.json",
            "LPT1.json",
            "missing/draft.json",
        ] {
            assert!(
                save(root.path().join(name), "json", b"{}").is_err(),
                "{name}"
            );
        }
        assert_eq!(fs::read_dir(root.path())?.count(), 0);
        Ok(())
    }
}
