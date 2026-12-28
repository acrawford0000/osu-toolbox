//! One in-memory soundtrack per Toolbox window, independent of the active route.
#![forbid(unsafe_code)]

use crate::{
    audio::{AudioController, AudioStatus},
    bindings::{Draft, MusicState, Player, StudioState, Toolbox},
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    hash::{BuildHasher, RandomState},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

const MAX_FILES: usize = 128;
const AUTO_ATTEMPTS: u8 = 3;

// Only explicitly selected paths are retained. A one-off song never moves the queue cursor.
#[derive(Clone, Default)]
struct Queue {
    files: Vec<PathBuf>,
    matches: Vec<usize>,
    order: Vec<usize>,
    cursor: usize,
    temporary: Option<PathBuf>,
}

impl Queue {
    fn select(&mut self, mut paths: Vec<PathBuf>) {
        if paths.is_empty() || paths.len() > MAX_FILES {
            return;
        }
        let mut seen = HashSet::new();
        paths.retain(|path| seen.insert(path.clone()));
        if paths.len() == 1 && !self.order.is_empty() {
            if let Some(path) = paths.pop() {
                self.take_over(path);
            }
            return;
        }
        self.files = paths;
        self.filter("");
        self.play_all(false);
    }

    fn filter(&mut self, query: &str) {
        let key = query
            .trim()
            .chars()
            .take(256)
            .collect::<String>()
            .to_lowercase();
        self.matches = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, path)| title(path).to_lowercase().contains(&key))
            .map(|(index, _)| index)
            .collect();
    }

    fn play_all(&mut self, shuffle: bool) {
        if self.matches.is_empty() {
            return;
        }
        self.order.clone_from(&self.matches);
        if shuffle {
            let seed = RandomState::new();
            self.order.sort_by_cached_key(|index| seed.hash_one(index));
        }
        self.temporary = None;
        self.cursor = 0;
    }

    fn queued(&self) -> Option<&PathBuf> {
        self.files.get(*self.order.get(self.cursor)?)
    }

    fn selected(&self) -> Option<&PathBuf> {
        self.temporary.as_ref().or_else(|| self.queued())
    }

    fn take_over(&mut self, path: PathBuf) {
        self.temporary = (self.queued() != Some(&path)).then_some(path);
    }

    fn can_previous(&self) -> bool {
        self.queued().is_some() && (self.temporary.is_some() || self.cursor > 0)
    }

    fn step(&mut self, forward: bool, automatic: bool) -> bool {
        if forward {
            let mut next = self.cursor + 1;
            if automatic
                && let Some(path) = &self.temporary
                && self.order.get(next).and_then(|i| self.files.get(*i)) == Some(path)
            {
                next += 1;
            }
            if next >= self.order.len() {
                return false;
            }
            self.cursor = next;
        } else if !self.can_previous() {
            return false;
        } else if self.temporary.is_none() {
            let Some(previous) = self.cursor.checked_sub(1) else {
                return false;
            };
            self.cursor = previous;
        }
        self.temporary = None;
        true
    }

    fn publish_matches(&self, ui: &Toolbox) {
        let names: Vec<slint::SharedString> = self
            .matches
            .iter()
            .filter_map(|i| self.files.get(*i))
            .map(|path| title(path).into())
            .collect();
        ui.global::<MusicState>()
            .set_results(Rc::new(slint::VecModel::from(names)).into());
    }
}

fn claim_playback(ui: &Toolbox) {
    ui.global::<Player>().set_playing(false);
    ui.global::<StudioState>().set_playing(false);
    ui.global::<Draft>().set_playing(false);
}

struct Pending {
    queue: Queue,
    retries: u8,
    other_players: u8,
}

#[derive(Debug, PartialEq, Eq)]
enum Resolution {
    Wait,
    Retry(PathBuf),
    Failed(&'static str),
    Commit { new_library: bool },
}

#[derive(Default)]
struct Music {
    queue: RefCell<Queue>,
    pending: RefCell<Option<Pending>>,
    live: Cell<usize>,
    audio: [OnceCell<AudioController>; 2],
    timer: Timer,
    playing_since: Cell<Option<(Instant, f64)>>,
    discard_pick: Cell<bool>,
}

fn other_players(ui: &Toolbox) -> u8 {
    u8::from(ui.global::<Player>().get_playing())
        | (u8::from(ui.global::<StudioState>().get_playing()) << 1)
        | (u8::from(ui.global::<Draft>().get_playing()) << 2)
}

fn occupied(ui: &Toolbox) -> bool {
    other_players(ui) != 0
}

fn problem(message: &str) -> &'static str {
    match message {
        "Audio output unavailable" => "No audio output",
        "Audio worker unavailable" => "Audio unavailable",
        "Cannot read audio file (64 MiB maximum)" => "Unreadable or >64 MiB",
        "Audio exceeds the playback limits" => "Audio too large",
        _ => "Cannot play file",
    }
}

fn title(path: &Path) -> String {
    path.file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && !name.contains(char::is_control))
        .unwrap_or("Local audio")
        .to_owned()
}

fn position(start_ms: f64, elapsed: Duration, duration_ms: f64) -> f64 {
    (start_ms + elapsed.as_secs_f64() * 1000.0).clamp(0.0, duration_ms)
}

impl Music {
    fn watch(self: &Rc<Self>, ui: &Toolbox) {
        let window = ui.as_weak();
        let weak = Rc::downgrade(self);
        self.timer
            .start(TimerMode::Repeated, Duration::from_millis(32), move || {
                if let (Some(ui), Some(music)) = (window.upgrade(), weak.upgrade()) {
                    music.tick(&ui);
                }
            });
    }

    fn active(&self) -> Option<&AudioController> {
        self.audio[self.live.get()].get()
    }

    fn standby(&self) -> &OnceCell<AudioController> {
        &self.audio[1 - self.live.get()]
    }

    fn advance(self: &Rc<Self>, ui: &Toolbox, forward: bool, automatic: bool) {
        let mut candidate = self.queue.borrow().clone();
        if candidate.step(forward, automatic) {
            self.stage(ui, candidate, automatic);
        }
    }

    fn stage(self: &Rc<Self>, ui: &Toolbox, queue: Queue, skip_unavailable: bool) {
        let Some(path) = queue.selected() else { return };
        // Reusing the inactive worker coalesces rapid selections. Its open() invalidates
        // any older decode and resets the report before the next UI poll.
        let audio = self.standby().get_or_init(AudioController::default);
        audio.open(path.clone());
        self.pending.replace(Some(Pending {
            queue,
            retries: if skip_unavailable {
                AUTO_ATTEMPTS - 1
            } else {
                0
            },
            other_players: other_players(ui),
        }));
        let state = ui.global::<MusicState>();
        state.set_problem(Default::default());
        state.set_loading(true);
        self.watch(ui);
    }

    fn cancel_pending(&self) {
        if self.pending.take().is_some()
            && let Some(audio) = self.standby().get()
        {
            audio.clear();
        }
    }

    // This is the only commit point for both the queue and the device slot.
    fn resolve(&self, status: AudioStatus) -> Resolution {
        let mut slot = self.pending.borrow_mut();
        let Some(request) = slot.as_mut() else {
            return Resolution::Wait;
        };
        match status {
            AudioStatus::Idle | AudioStatus::Loading => Resolution::Wait,
            AudioStatus::Ready => {
                let new_library = self.queue.borrow().files != request.queue.files;
                self.queue.replace(std::mem::take(&mut request.queue));
                self.live.set(1 - self.live.get());
                *slot = None;
                Resolution::Commit { new_library }
            }
            AudioStatus::Failed(message) => {
                if request.retries > 0
                    && !matches!(
                        message,
                        "Audio output unavailable" | "Audio worker unavailable"
                    )
                    && request.queue.step(true, true)
                    && let Some(path) = request.queue.selected().cloned()
                {
                    request.retries -= 1;
                    return Resolution::Retry(path);
                }
                *slot = None;
                Resolution::Failed(message)
            }
        }
    }

    fn poll_pending(&self, ui: &Toolbox) {
        let state = ui.global::<MusicState>();
        let others = other_players(ui);
        {
            let mut pending = self.pending.borrow_mut();
            let Some(request) = pending.as_mut() else {
                return;
            };
            // A newer viewer/editor Play takes precedence over a slow selection.
            if others & !request.other_players != 0 {
                drop(pending);
                self.cancel_pending();
                state.set_loading(false);
                return;
            }
            request.other_players = others;
        }
        let Some(audio) = self.standby().get() else {
            return;
        };
        let report = audio.sync(0.0, 1.0, false, true, false);
        match self.resolve(report.status) {
            Resolution::Wait => {}
            Resolution::Retry(path) => audio.open(path),
            Resolution::Failed(message) => {
                audio.clear();
                state.set_loading(false);
                state.set_problem(problem(message).into());
            }
            Resolution::Commit { new_library } => {
                if new_library {
                    state.set_query(Default::default());
                }
                if let Some(previous) = self.standby().get() {
                    previous.clear();
                }
                claim_playback(ui);
                audio.levels(state.get_volume(), 0.0);
                state.set_loading(false);
                state.set_problem(Default::default());
                state.set_duration_ms(report.duration_ms as f32);
                self.transport(ui, 0.0, true, true);
                let mut queue = self.queue.borrow_mut();
                let count = queue.order.len();
                let label = if queue.temporary.is_some() {
                    "Play now".to_owned()
                } else {
                    format!("{} of {count}", queue.cursor + 1)
                };
                if let Some(path) = queue.selected() {
                    state.set_title(title(path).into());
                }
                state.set_queue_label(label.into());
                state.set_can_previous(queue.can_previous());
                state.set_can_next(queue.cursor + 1 < count);
                queue.filter(state.get_query().as_str());
                queue.publish_matches(ui);
            }
        }
    }

    fn clear_session(&self) {
        self.discard_pick.set(true);
        self.queue.take();
        self.cancel_pending();
        self.timer.stop();
        self.playing_since.set(None);
        if let Some(audio) = self.active() {
            audio.clear();
        }
    }

    fn stop(&self, ui: &Toolbox) {
        self.clear_session();
        let state = ui.global::<MusicState>();
        state.set_title(Default::default());
        state.set_query(Default::default());
        state.set_queue_label(Default::default());
        state.set_results(Default::default());
        state.set_can_previous(false);
        state.set_can_next(false);
        state.set_problem(Default::default());
        state.set_loading(false);
        state.set_playing(false);
        state.set_position(0.0);
        state.set_duration_ms(0.0);
        state.set_expanded(false);
        state.set_floating(false);
    }

    fn transport(&self, ui: &Toolbox, ms: f64, play: bool, seek: bool) {
        let Some(audio) = self.active() else {
            return;
        };
        let state = ui.global::<MusicState>();
        let end = f64::from(state.get_duration_ms());
        let ms = ms.clamp(0.0, end);
        let playing = play && ms < end && !occupied(ui);
        self.playing_since
            .set(playing.then(|| (Instant::now(), ms)));
        state.set_position(ms as f32);
        state.set_playing(playing);
        audio.sync(ms, 1.0, playing, false, seek);
        if !playing && !state.get_loading() {
            self.timer.stop();
        }
    }

    fn tick(self: &Rc<Self>, ui: &Toolbox) {
        let state = ui.global::<MusicState>();
        if state.get_playing()
            && let Some(audio) = self.active()
        {
            let end = f64::from(state.get_duration_ms());
            let ms = self.playing_since.get().map_or(0.0, |(since, offset)| {
                position(offset, since.elapsed(), end)
            });
            if occupied(ui) || ms >= end {
                self.transport(ui, ms, false, false);
                // Natural completion must never supersede an explicit selection.
                if !occupied(ui) && !state.get_loading() {
                    self.advance(ui, true, true);
                }
            } else if let AudioStatus::Failed(message) =
                audio.sync(ms, 1.0, true, false, false).status
            {
                audio.clear();
                self.playing_since.set(None);
                state.set_playing(false);
                state.set_duration_ms(0.0);
                state.set_position(0.0);
                state.set_problem(problem(message).into());
            } else {
                state.set_position(ms as f32);
            }
        }
        self.poll_pending(ui);
        if !state.get_playing() && !state.get_loading() {
            self.timer.stop();
        }
    }
}

thread_local! {
    // Each Toolbox event loop runs on its own UI thread. Do not retain the
    // window or decoder when its Slint callback owners go away.
    static TRANSPORT: RefCell<std::rc::Weak<Music>> = const { RefCell::new(std::rc::Weak::new()) };
}

/// Stage a local song selected through an app's validated library grant.
pub(crate) fn play_local(ui: &Toolbox, path: PathBuf) {
    if let Some(player) = TRANSPORT.with(|cell| cell.borrow().upgrade()) {
        player.discard_pick.set(true);
        let mut queue = player.queue.borrow().clone();
        queue.take_over(path);
        player.stage(ui, queue, false);
    }
}

pub(crate) fn connect(ui: &Toolbox) {
    let state = ui.global::<MusicState>();
    let music = Rc::new(Music::default());
    TRANSPORT.with(|cell| cell.replace(Rc::downgrade(&music)));

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_browse(move || {
        let Some(ui) = window.upgrade() else { return };
        let state = ui.global::<MusicState>();
        if state.get_picking() {
            return;
        }
        state.set_picking(true);
        player.discard_pick.set(false);
        let weak = Rc::downgrade(&player);
        let window = ui.as_weak();
        if slint::spawn_local(async move {
            let files = rfd::AsyncFileDialog::new()
                .set_title("Browse music — choose up to 128 files")
                .add_filter("Local audio", &["mp3", "ogg", "wav", "flac"])
                .pick_files()
                .await;
            if let (Some(ui), Some(player)) = (window.upgrade(), weak.upgrade()) {
                ui.global::<MusicState>().set_picking(false);
                if let Some(files) = files
                    && !player.discard_pick.get()
                {
                    let state = ui.global::<MusicState>();
                    if files.len() > MAX_FILES {
                        state.set_problem("Pick 128 or fewer".into());
                    } else if !files.is_empty() {
                        let paths = files
                            .iter()
                            .map(|handle| handle.path().to_owned())
                            .collect();
                        let mut queue = player.queue.borrow().clone();
                        queue.select(paths);
                        let new_queue = files.len() > 1 && queue.temporary.is_none();
                        player.stage(&ui, queue, new_queue);
                    }
                }
            }
        })
        .is_err()
        {
            state.set_picking(false);
            state.set_problem("Picker unavailable".into());
        }
    });

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_filter(move |query| {
        if let Some(ui) = window.upgrade() {
            let mut queue = player.queue.borrow_mut();
            queue.filter(query.as_str());
            queue.publish_matches(&ui);
        }
    });

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_play_one(move |index| {
        let Some(ui) = window.upgrade() else { return };
        let mut queue = player.queue.borrow().clone();
        let Some(path) = queue
            .matches
            .get(index as usize)
            .and_then(|i| queue.files.get(*i))
            .cloned()
        else {
            return;
        };
        queue.take_over(path);
        player.stage(&ui, queue, false);
    });

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_play_all(move |shuffle| {
        let Some(ui) = window.upgrade() else { return };
        let mut queue = player.queue.borrow().clone();
        if !queue.matches.is_empty() {
            queue.play_all(shuffle);
            player.stage(&ui, queue, true);
        }
    });

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_step(move |forward| {
        if let Some(ui) = window.upgrade()
            && !ui.global::<MusicState>().get_loading()
        {
            player.advance(&ui, forward, false);
        }
    });

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_toggle(move || {
        let Some(ui) = window.upgrade() else { return };
        let state = ui.global::<MusicState>();
        if state.get_duration_ms() <= 0.0 {
            return;
        }
        player.cancel_pending();
        state.set_loading(false);
        if !state.get_playing() {
            claim_playback(&ui);
        }
        state.set_problem(Default::default());
        let restart = state.get_position() >= state.get_duration_ms();
        let ms = if restart {
            0.0
        } else {
            f64::from(state.get_position())
        };
        player.transport(&ui, ms, !state.get_playing(), restart);
        if state.get_playing() {
            player.watch(&ui);
        }
    });

    let player = Rc::clone(&music);
    let window = ui.as_weak();
    state.on_seek(move |value| {
        if let Some(ui) = window.upgrade()
            && value.is_finite()
        {
            let state = ui.global::<MusicState>();
            if state.get_duration_ms() > 0.0 {
                player.transport(&ui, f64::from(value), state.get_playing(), true);
            }
        }
    });

    let player = Rc::clone(&music);
    state.on_gain(move |value| {
        if let Some(audio) = player.active() {
            audio.levels(value, 0.0);
        }
    });

    let window = ui.as_weak();
    state.on_stop(move || {
        if let Some(ui) = window.upgrade() {
            music.stop(&ui);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example_queue() -> Queue {
        let mut queue = Queue::default();
        queue.select(vec![
            "First.wav".into(),
            "Second.ogg".into(),
            "Third.mp3".into(),
        ]);
        queue
    }

    fn request(queue: Queue) -> Pending {
        Pending {
            queue,
            retries: 0,
            other_players: 0,
        }
    }

    #[test]
    fn failed_replacement_preserves_live_slot_cursor_filter_and_clock() {
        let music = Music::default();
        let mut original = example_queue();
        original.step(true, false);
        original.filter("second");
        music.queue.replace(original);
        let clock = (Instant::now(), 2400.0);
        music.playing_since.set(Some(clock));
        let mut replacement = Queue::default();
        replacement.select(vec!["missing.wav".into()]);
        music.pending.replace(Some(request(replacement)));
        assert_eq!(music.resolve(AudioStatus::Loading), Resolution::Wait);
        assert_eq!(
            music.resolve(AudioStatus::Failed("missing")),
            Resolution::Failed("missing")
        );
        assert_eq!(music.resolve(AudioStatus::Ready), Resolution::Wait);
        assert_eq!(music.live.get(), 0);
        assert_eq!(music.queue.borrow().cursor, 1);
        assert_eq!(music.queue.borrow().matches, [1]);
        assert_eq!(music.playing_since.get(), Some(clock));
    }

    #[test]
    fn only_latest_candidate_commits_and_only_once() {
        let music = Music::default();
        music.queue.replace(example_queue());
        let mut first = music.queue.borrow().clone();
        first.step(true, false);
        music.pending.replace(Some(request(first)));
        assert_eq!(music.resolve(AudioStatus::Loading), Resolution::Wait);
        let mut latest = music.queue.borrow().clone();
        latest.take_over("Guest.wav".into());
        music.pending.replace(Some(request(latest)));
        assert_eq!(
            music.resolve(AudioStatus::Ready),
            Resolution::Commit { new_library: false }
        );
        assert_eq!(music.live.get(), 1);
        assert_eq!(music.queue.borrow().cursor, 0);
        assert_eq!(
            music.queue.borrow().temporary.as_deref(),
            Some(Path::new("Guest.wav"))
        );
        assert_eq!(music.resolve(AudioStatus::Ready), Resolution::Wait);
        assert_eq!(music.live.get(), 1);
    }

    #[test]
    fn retry_moves_only_the_candidate_until_ready() {
        let music = Music::default();
        let mut candidate = request(example_queue());
        candidate.retries = AUTO_ATTEMPTS - 1;
        music.pending.replace(Some(candidate));
        assert_eq!(
            music.resolve(AudioStatus::Failed("missing")),
            Resolution::Retry("Second.ogg".into())
        );
        assert!(music.queue.borrow().order.is_empty());
        assert_eq!(music.live.get(), 0);
        assert_eq!(
            music.resolve(AudioStatus::Ready),
            Resolution::Commit { new_library: true }
        );
        assert_eq!(music.queue.borrow().cursor, 1);
        assert_eq!(music.live.get(), 1);
    }

    #[test]
    fn stop_discards_pending_audio_and_picker_results() {
        let music = Music::default();
        music.queue.replace(example_queue());
        music.playing_since.set(Some((Instant::now(), 250.0)));
        music.pending.replace(Some(request(example_queue())));
        music.clear_session();
        assert!(music.discard_pick.get());
        assert!(music.queue.borrow().files.is_empty());
        assert!(music.playing_since.get().is_none());
        assert_eq!(music.resolve(AudioStatus::Ready), Resolution::Wait);
        assert_eq!(music.live.get(), 0);
    }

    #[test]
    fn single_selection_preserves_queue_for_previous_and_next() {
        let mut queue = example_queue();
        assert!(!queue.step(false, false));
        assert!(queue.step(true, false));
        queue.select(vec!["Guest.mp3".into()]);
        assert_eq!(queue.temporary.as_deref(), Some(Path::new("Guest.mp3")));
        assert!(queue.step(false, false));
        assert_eq!(queue.cursor, 1);
        assert!(queue.temporary.is_none());
        queue.select(vec!["Guest.mp3".into()]);
        assert!(queue.step(true, false));
        assert_eq!(queue.cursor, 2);
        assert!(!queue.step(true, false));
    }

    #[test]
    fn explorer_scratch_songs_never_become_resume_targets() {
        let mut queue = Queue::default();
        queue.take_over("A.wav".into());
        queue.take_over("B.wav".into());
        assert!(!queue.can_previous());
        assert!(!queue.step(false, false));
        assert!(queue.queued().is_none());
        assert_eq!(
            queue.selected().map(PathBuf::as_path),
            Some(Path::new("B.wav"))
        );
    }

    #[test]
    fn automatic_advance_skips_an_already_played_takeover() {
        let mut queue = example_queue();
        queue.take_over("Second.ogg".into());
        assert!(queue.step(true, true));
        assert_eq!(queue.cursor, 2);
        assert!(queue.temporary.is_none());
    }

    #[test]
    fn filtering_is_independent_until_play_all_and_shuffle_is_a_permutation() {
        let mut queue = example_queue();
        queue.filter("  iR  ");
        assert_eq!(queue.matches, [0, 2]);
        assert_eq!(queue.order, [0, 1, 2]);
        queue.play_all(true);
        queue.order.sort_unstable();
        assert_eq!(queue.order, [0, 2]);
        queue.filter("missing");
        queue.play_all(false);
        assert_eq!(queue.order, [0, 2]);
    }

    #[test]
    fn duplicate_and_oversized_selections_do_not_expand_the_queue() {
        let mut queue = Queue::default();
        queue.select(vec!["one.wav".into(), "one.wav".into(), "two.wav".into()]);
        assert_eq!(queue.order, [0, 1]);
        queue.select(vec!["other.wav".into(); MAX_FILES + 1]);
        assert_eq!(queue.files.len(), 2);
        assert!(queue.temporary.is_none());
    }

    #[test]
    fn displays_only_the_stem_of_the_selection() {
        assert_eq!(
            title(Path::new("folder/example.track.ogg")),
            "example.track"
        );
        assert_eq!(title(Path::new("bad\nname.wav")), "Local audio");
    }

    #[test]
    fn clock_preserves_seek_offset_and_stops_at_end() {
        assert_eq!(position(250.0, Duration::from_millis(125), 500.0), 375.0);
        assert_eq!(position(250.0, Duration::from_secs(1), 500.0), 500.0);
    }
}
