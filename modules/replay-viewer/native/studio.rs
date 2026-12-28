//! Independent, silent gameplay stage for Skin Studio. No profile or game discovery.
use crate::{
    Toolbox,
    bindings::StudioState,
    replay_native::{ReplayRenderer, Strategy},
};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString};
use std::{cell::RefCell, io::Read, path::Path, sync::mpsc, time::Instant};

type Result<T> = std::result::Result<T, &'static str>;
const MAP_LIMIT: usize = 8 << 20;
const BAD_MAP: &str = "Choose a readable .osu difficulty with playable objects.";
const CANCEL: &str = "Selection cancelled.";
type Buffer = SharedPixelBuffer<Rgba8Pixel>;

struct Play {
    renderer: ReplayRenderer,
    hash: String,
    title: String,
    replay: Option<osu_replay::Replay>,
}

impl Play {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let map = osu_replay::beatmap(bytes).map_err(|_| BAD_MAP)?;
        let title = format!("{} [{}]", map.title, map.version);
        Ok(Self {
            renderer: ReplayRenderer::new(map).ok_or(BAD_MAP)?,
            title,
            hash: format!("{:x}", md5::compute(bytes)),
            replay: None,
        })
    }

    fn attach(&mut self, bytes: &[u8]) -> Result<()> {
        let replay = osu_replay::decode(bytes).map_err(|_| "Cannot read this recording.")?;
        if replay.hash != self.hash || replay.mode != self.renderer.mode() {
            return Err("Choose the exact difficulty and ruleset used for this recording.");
        }
        if replay.mods != 0 || replay.rate != 1. || replay.frames.is_empty() {
            return Err("Choose a No Mod recording with input frames.");
        }
        self.replay = Some(replay);
        Ok(())
    }

    fn draw(&mut self, time: f32, width: u32, height: u32) -> Result<Output> {
        let frames = self
            .replay
            .as_ref()
            .map_or(&[][..], |r| r.frames.as_slice());
        let mut pixels = Buffer::new(width, height);
        if !self.renderer.render_into(
            time.into(),
            frames,
            Strategy::Cached,
            width,
            height,
            pixels.make_mut_bytes(),
        ) {
            return Err("Could not draw the preview.");
        }
        let keys = if self.renderer.mode() == 0 {
            frames
                .partition_point(|f| f.0 <= f64::from(time))
                .checked_sub(1)
                .map_or(-1, |i| (frames[i].3 & 15) as i32)
        } else {
            -1
        };
        let count = self
            .renderer
            .objects()
            .partition_point(|o| o.time <= f64::from(time));
        Ok(Output::Frame(pixels, keys, count))
    }
}

#[derive(Default)]
struct Session {
    play: Option<Play>,
    charts: Vec<(String, Vec<u8>)>,
}

fn read_set(path: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let file = osu_media::open_file(path).map_err(|_| "Cannot open this mapset.")?;
    let mut zip = score_engine::archive::open(file, 512 << 20, 8192)?;
    let mut charts = Vec::new();
    let mut budget = 32 << 20;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| "Unreadable mapset entry.")?;
        if entry.is_dir() || !entry.name().to_ascii_lowercase().ends_with(".osu") {
            continue;
        }
        let limit = MAP_LIMIT.min(budget);
        if charts.len() >= 128 || entry.size() > limit as u64 {
            return Err("This mapset is too large. Open a single .osu file.");
        }
        let name = format!(
            "{} · {}",
            charts.len() + 1,
            entry
                .name()
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("Difficulty")
        );
        let mut bytes = Vec::new();
        entry
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD_MAP)?;
        if bytes.len() > limit {
            return Err(BAD_MAP);
        }
        budget -= bytes.len();
        charts.push((name, bytes));
    }
    if charts.is_empty() {
        return Err("No .osu difficulties in this archive.");
    }
    Ok(charts)
}

enum Output {
    Choices(Vec<String>),
    Loaded {
        title: String,
        duration: f32,
        replay: bool,
        lazer: bool,
        score: String,
        combo: String,
    },
    Frame(Buffer, i32, usize),
}

struct Request {
    action: String,
    index: i32,
    time: f32,
    width: u32,
    height: u32,
}

impl Session {
    fn run(&mut self, req: Request) -> Result<Output> {
        match req.action.as_str() {
            "draw" => {
                return self
                    .play
                    .as_mut()
                    .ok_or(BAD_MAP)?
                    .draw(req.time, req.width, req.height);
            }
            "sample" => {
                let text = include_str!("../../../crates/replay-renderer/src/demo.osu")
                    .replace("Mode:0", &format!("Mode:{}", req.index.clamp(0, 3)));
                self.play = Some(Play::parse(text.as_bytes())?);
            }
            "map" => {
                let path = rfd::FileDialog::new()
                    .add_filter("Beatmap", &["osu", "osz"])
                    .pick_file()
                    .ok_or(CANCEL)?;
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("osz"))
                {
                    self.charts = read_set(&path)?;
                    return Ok(Output::Choices(
                        self.charts.iter().map(|(name, _)| name.clone()).collect(),
                    ));
                }
                self.play = Some(Play::parse(
                    &osu_media::read_file(&path, MAP_LIMIT).map_err(|_| BAD_MAP)?,
                )?);
            }
            "choose" => {
                let (_, bytes) = self.charts.get(req.index as usize).ok_or(BAD_MAP)?;
                self.play = Some(Play::parse(bytes)?);
            }
            "cancel" => {
                self.charts.clear();
                return Ok(Output::Choices(Vec::new()));
            }
            "auto" => self.play.as_mut().ok_or(BAD_MAP)?.replay = None,
            "replay" => {
                let play = self.play.as_mut().ok_or(BAD_MAP)?;
                let path = rfd::FileDialog::new()
                    .add_filter("Recording", &["osr"])
                    .pick_file()
                    .ok_or(CANCEL)?;
                let bytes = osu_media::read_file(&path, osu_replay::MAX_REPLAY_BYTES)
                    .map_err(|_| "Unreadable recording.")?;
                play.attach(&bytes)?;
            }
            _ => return Err("Unknown preview action."),
        }
        self.charts.clear();
        let play = self.play.as_ref().ok_or(BAD_MAP)?;
        let recording = play.replay.as_ref();
        let mode = ["osu!", "Taiko", "Catch", "Mania"][usize::from(play.renderer.mode())];
        Ok(Output::Loaded {
            title: format!("{mode} · {}", play.title),
            duration: play.renderer.duration_ms() as f32 + 600.,
            replay: recording.is_some(),
            lazer: recording.is_some_and(|r| r.lazer.is_some()),
            score: recording.map_or_else(String::new, |r| format!("Final {}", r.score)),
            combo: recording.map_or_else(String::new, |r| format!("Peak {}×", r.combo)),
        })
    }
}

fn publish(state: StudioState<'_>, result: Result<Output>, draw: bool) {
    if draw {
        state.set_drawing(false);
    } else {
        state.set_busy(false);
    }
    match result {
        Ok(Output::Choices(names)) => {
            state.set_status(
                if names.is_empty() {
                    CANCEL
                } else {
                    "Choose a difficulty."
                }
                .into(),
            );
            state.set_choices(ModelRc::from(
                names
                    .into_iter()
                    .map(SharedString::from)
                    .collect::<Vec<_>>()
                    .as_slice(),
            ));
        }
        Ok(Output::Loaded {
            title,
            duration,
            replay,
            lazer,
            score,
            combo,
        }) => {
            state.set_title(title.into());
            state.set_choices(ModelRc::default());
            state.set_replay(replay);
            state.set_lazer(lazer);
            state.set_score(score.into());
            state.set_combo(combo.into());
            state.set_duration(duration);
            state.set_position(0.);
            state.set_dirty(true);
            state.set_frame(Image::default());
            state.set_status("Silent preview · Changes to placement are temporary.".into());
        }
        Ok(Output::Frame(pixels, keys, count)) => {
            state.set_keys(keys);
            state.set_count(count as i32);
            state.set_frame(Image::from_rgba8_premultiplied(pixels));
        }
        Err(message) => {
            state.set_playing(false);
            state.set_status(message.into());
        }
    }
}

fn worker(ui: slint::Weak<Toolbox>) -> std::io::Result<mpsc::Sender<Request>> {
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .name("studio-preview".into())
        .spawn(move || {
            let mut session = Session::default();
            for req in rx {
                let draw = req.action == "draw";
                let result = session.run(req);
                if ui
                    .upgrade_in_event_loop(move |ui| {
                        publish(ui.global::<StudioState>(), result, draw)
                    })
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(tx)
}

fn advance(time: f32, duration: f32, looping: bool) -> (f32, bool) {
    if time < duration {
        (time, true)
    } else if looping && duration > 0. {
        (time % duration, true)
    } else {
        (duration, false)
    }
}

/// Install callbacks once per host. A serial worker starts on first use.
pub fn connect(ui: &crate::Toolbox) {
    let weak = ui.as_weak();
    let channel = RefCell::new(None::<mpsc::Sender<Request>>);
    let last = std::cell::Cell::new(Instant::now());
    ui.global::<StudioState>().on_request(move |action, index| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<StudioState>();
        if s.get_busy() {
            return;
        }
        if action == "start" {
            last.set(Instant::now());
            return;
        }
        let draw = action == "draw";
        let delta = last
            .replace(Instant::now())
            .elapsed()
            .as_secs_f32()
            .min(0.1);
        if draw {
            if s.get_playing() {
                let (t, playing) = advance(
                    s.get_position() + delta * 1000. * s.get_speed(),
                    s.get_duration(),
                    s.get_looping(),
                );
                s.set_position(t);
                s.set_playing(playing);
                s.set_dirty(true);
            }
            if !s.get_dirty() || s.get_drawing() || s.get_duration() <= 0. {
                return;
            }
            s.set_drawing(true);
            s.set_dirty(false);
        } else {
            s.set_playing(false);
            s.set_busy(true);
        }
        let ratio = s.get_ratio().clamp(0.5, 4.);
        let height = (960.0_f32 / ratio).min(720.);
        let req = Request {
            action: action.to_string(),
            index,
            time: s.get_position(),
            width: (height * ratio).round() as u32,
            height: height.round() as u32,
        };
        let mut tx = channel.borrow_mut();
        if tx.is_none() {
            *tx = worker(ui.as_weak()).ok();
        }
        if !tx.as_ref().is_some_and(|sender| sender.send(req).is_ok()) {
            *tx = None;
            s.set_duration(0.);
            s.set_frame(Image::default());
            s.set_drawing(false);
            publish(
                s,
                Err("Preview unavailable. Try opening the beatmap again."),
                draw,
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_overrun_and_stop() {
        assert_eq!(advance(1025., 500., true), (25., true));
        assert_eq!(advance(500., 500., false), (500., false));
        assert_eq!(advance(0., 0., true), (0., false));
    }

    #[test]
    fn malformed_inputs_preserve_sample() -> Result<()> {
        let mut play = Play::parse(include_bytes!(
            "../../../crates/replay-renderer/src/demo.osu"
        ))?;
        assert!(play.attach(b"broken").is_err());
        assert!(play.replay.is_none());
        assert!(matches!(
            play.draw(1120., 320, 180)?,
            Output::Frame(_, -1, 1)
        ));
        Ok(())
    }

    #[test]
    fn all_sample_modes_render() -> Result<()> {
        for mode in 0..4 {
            let text = include_str!("../../../crates/replay-renderer/src/demo.osu")
                .replace("Mode:0", &format!("Mode:{mode}"));
            let mut play = Play::parse(text.as_bytes())?;
            assert_eq!(play.renderer.mode(), mode);
            play.draw(1700., 320, 180)?;
        }
        Ok(())
    }
    #[test]
    fn archive_reads_only_chart_entries() -> std::result::Result<(), Box<dyn std::error::Error>> {
        use std::io::Write;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.osz");
        let mut archive = zip::ZipWriter::new(std::fs::File::create(&path)?);
        let options = zip::write::SimpleFileOptions::default();
        archive.start_file("ignored.txt", options)?;
        archive.write_all(b"ignored")?;
        archive.start_file("test/Practice.OSU", options)?;
        archive.write_all(include_bytes!(
            "../../../crates/replay-renderer/src/demo.osu"
        ))?;
        drop(archive.finish()?);
        let charts = read_set(&path)?;
        assert_eq!(charts.len(), 1);
        assert_eq!(charts[0].0, "1 · Practice.OSU");
        assert_eq!(
            charts[0].1.as_slice(),
            include_bytes!("../../../crates/replay-renderer/src/demo.osu")
        );
        Ok(())
    }
}
