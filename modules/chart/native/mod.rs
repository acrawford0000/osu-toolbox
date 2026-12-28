//! Window-local comparison of imported histories, public osu!track observations or the sample.
mod import;
mod live;
mod projection;
mod sample;
use crate::{ChartState, Toolbox};
use chart_data::Snapshot;
use chart_data::{Metric, Series, Value};
use projection::{Axis, amount};
use sample::{MODES, SPAN, START, history};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, rc::Rc};

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items.collect::<Vec<_>>())).into()
}
fn value(v: Value) -> f64 {
    match v {
        Value::Integer(n) | Value::Score(n) => n as f64,
        Value::Decimal(n) => n,
    }
}

const SIZE: usize = 5;
#[derive(Default)]
struct Player {
    name: String,
    id: Option<u32>,
    status: [String; 4],
    histories: [Vec<Snapshot>; 4],
}
struct Session {
    modes: [i32; SIZE],
    visible: [bool; SIZE],
    present: [bool; SIZE],
    players: [Player; SIZE],
    sample: bool,
    metric: Metric,
    series: [Series; SIZE],
    start: i64,
    span: i64,
    axis: Axis,
    cursor: std::cell::Cell<i64>,
}

// Keep extrema in chronological order for dense plots. The cursor always queries
// the unabridged Series, including observations between these vertices.
fn vertices(points: &[chart_data::Point]) -> Vec<&chart_data::Point> {
    if points.len() <= 512 {
        return points.iter().collect();
    }
    let mut out = vec![&points[0]];
    for bucket in points[1..points.len() - 1].chunks(points.len().div_ceil(255)) {
        let mut lo = 0;
        let mut hi = 0;
        for (i, p) in bucket.iter().enumerate() {
            if value(p.value) < value(bucket[lo].value) {
                lo = i;
            }
            if value(p.value) > value(bucket[hi].value) {
                hi = i;
            }
        }
        out.push(&bucket[lo.min(hi)]);
        if lo != hi {
            out.push(&bucket[lo.max(hi)]);
        }
    }
    out.push(&points[points.len() - 1]);
    out
}

fn date(ms: i64, full: bool) -> String {
    let Ok(d) = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000) else {
        return String::from("—");
    };
    let month = &d.month().to_string()[..3];
    if full {
        let mut text = format!(
            "{month} {}, {} · {:02}:{:02}",
            d.day(),
            d.year(),
            d.hour(),
            d.minute()
        );
        if d.second() != 0 || d.millisecond() != 0 {
            text.push_str(&format!(":{:02}", d.second()));
        }
        if d.millisecond() != 0 {
            text.push_str(&format!(".{:03}", d.millisecond()));
        }
        text
    } else {
        format!("{month} {}", d.day())
    }
}

// The release labels the cursor by minute but keeps each saved time precise.
fn cursor_stamp(ms: i64) -> String {
    date(ms.saturating_sub(ms.rem_euclid(60_000)), true)
}

impl Default for Session {
    fn default() -> Self {
        Self {
            modes: [0; SIZE],
            players: Default::default(),
            sample: false,
            start: START,
            span: SPAN,
            axis: Axis::new(Metric::default(), 0.0, 1.0),
            cursor: std::cell::Cell::new(START),
            visible: [true; SIZE],
            present: [false; SIZE],
            metric: Metric::default(),
            series: Default::default(),
        }
    }
}
impl Session {
    fn insert(&mut self, name: String, mode: i32, rows: Vec<Snapshot>) -> Result<(), &'static str> {
        let i = self
            .players
            .iter()
            .position(|p| p.id.is_none() && p.name.eq_ignore_ascii_case(&name))
            .or_else(|| self.present.iter().position(|v| !*v))
            .ok_or("Remove a player before adding another. Five players fit in a comparison.")?;
        let player = &mut self.players[i];
        player.name = name;
        player.histories[mode as usize] = rows;
        self.present[i] = true;
        self.visible[i] = true;
        self.modes[i] = mode;
        Ok(())
    }
    fn refresh(&mut self, s: &ChartState<'_>) {
        let meta = self.metric.metadata();
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        let mut earliest = i64::MAX;
        let mut latest = i64::MIN;
        for (i, line) in self.series.iter_mut().enumerate() {
            *line = Series::default();
            if !self.present[i] {
                continue;
            }
            let rows = &self.players[i].histories[self.modes[i] as usize];
            if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
                earliest = earliest.min(first.timestamp);
                latest = latest.max(last.timestamp);
            }
            if !self.visible[i] {
                continue;
            }
            *line = if self.sample {
                Series::new(&history(i, self.modes[i]), self.metric)
            } else {
                Series::new(rows, self.metric)
            };
            for p in line.points() {
                low = low.min(value(p.value));
                high = high.max(value(p.value));
            }
        }
        (self.start, self.span) = if earliest > latest {
            (START, SPAN)
        } else if earliest == latest {
            (earliest - 43200000, 86400000)
        } else {
            (earliest, latest - earliest)
        };
        s.set_revision(s.get_revision().wrapping_add(1));
        s.set_sample(self.sample);
        s.set_names(model(self.players.iter().map(|p| p.name.as_str().into())));
        s.set_online(model(self.players.iter().map(|p| p.id.is_some())));
        s.set_errors(model(
            self.players
                .iter()
                .enumerate()
                .map(|(i, p)| p.status[self.modes[i] as usize].as_str().into()),
        ));
        let count = self.present.iter().filter(|&&p| p).count();
        let total: usize = self
            .players
            .iter()
            .enumerate()
            .filter(|(i, _)| self.present[*i])
            .map(|(i, p)| {
                if self.sample {
                    [182, 96, 121][i]
                } else {
                    p.histories[self.modes[i] as usize].len()
                }
            })
            .sum();
        s.set_summary(
            format!(
                "{count} {}  ·  {total} saved snapshots",
                if count == 1 { "player" } else { "players" }
            )
            .into(),
        );
        s.set_info(model(self.players.iter().enumerate().map(|(i, p)| {
            if self.sample && i < 3 {
                return [
                    "Japan   ·   182 snapshots",
                    "Canada   ·   96 snapshots",
                    "Australia   ·   121 snapshots",
                ][i]
                    .into();
            }
            let n = p.histories[self.modes[i] as usize].len();
            if p.id.is_some() {
                format!("osu!track  ·  {n} snapshots").into()
            } else if n == 0 {
                "Import a history for this mode".into()
            } else {
                format!("Imported  ·  {n} snapshots").into()
            }
        })));
        s.set_present(model(self.present.into_iter()));
        s.set_shown(model(self.visible.into_iter()));
        s.set_modes(model(self.modes.into_iter()));
        let roster = (0..SIZE as i32).filter(|&i| self.present[i as usize]);
        s.set_roster(model(roster.clone()));
        s.set_active(model(roster.filter(|&i| self.visible[i as usize])));
        s.set_empty_reason(
            if (0..SIZE).any(|i| self.visible[i] && self.present[i]) {
                "No saved values for this metric and mode."
            } else {
                "All lines hidden. Select a player above to show a line."
            }
            .into(),
        );
        s.set_description(meta.description.into());
        s.set_has_lines(low.is_finite());
        if !low.is_finite() {
            low = 0.0;
            high = 1.0;
        }
        self.axis = Axis::new(self.metric, low, high);
        s.set_ticks(model(self.axis.ticks().map(|v| {
            let label = if v >= 1e9 {
                format!("{:.2}B", v / 1e9)
            } else if v >= 1e6 {
                format!("{:.2}M", v / 1e6)
            } else if v >= 1e5 {
                format!("{:.1}K", v / 1e3)
            } else {
                amount(Value::Decimal(v), meta.suffix)
            };
            label.into()
        })));
        s.set_lines(model(self.series.iter().map(|line| {
            model(
                vertices(line.points())
                    .into_iter()
                    .flat_map(|p| [self.x(p.timestamp), self.axis.y(p.value)]),
            )
        })));
        self.inspect(s, s.get_position());
    }
    fn x(&self, t: i64) -> f32 {
        ((t - self.start) as f64 / self.span as f64) as f32
    }
    fn timestamp(&self, x: f32) -> i64 {
        self.start + (f64::from(x.clamp(0.0, 1.0)) * self.span as f64).round() as i64
    }
    fn inspect(&self, s: &ChartState<'_>, position: f32) {
        self.show(s, self.hover_time(position));
    }
    fn hover_time(&self, position: f32) -> i64 {
        projection::pointer_time(
            &self.series,
            self.timestamp(position),
            position,
            self.start,
            self.span,
        )
    }
    fn show(&self, s: &ChartState<'_>, time: i64) {
        self.cursor.set(time);
        let nearest = self.series.each_ref().map(|line| line.nearest(time));
        let stamp = cursor_stamp(time);
        let mut description = format!("{stamp} UTC");
        s.set_date(stamp.into());
        s.set_cursor_label(date(time, false).into());
        let suffix = self.metric.metadata().suffix;
        s.set_markers(model(nearest.iter().map(|point| {
            let Some(p) = point else {
                return ModelRc::<f32>::default();
            };
            model([self.x(p.timestamp), self.axis.y(p.value)].into_iter())
        })));
        s.set_saved(model(nearest.iter().map(|point| {
            point
                .map(|p| format!("{} UTC", date(p.timestamp, true)).into())
                .unwrap_or_default()
        })));
        s.set_readings(model(nearest.iter().map(|point| {
            point.map_or_else(
                || SharedString::from("No saved value"),
                |p| amount(p.value, suffix).into(),
            )
        })));
        for (i, p) in nearest.iter().enumerate() {
            if let Some(p) = p {
                description.push_str(&format!(
                    ". {} {} at {} UTC",
                    self.players[i].name,
                    amount(p.value, suffix),
                    date(p.timestamp, true)
                ));
            }
        }
        s.set_cursor_description(description.into());
    }
}
pub(crate) fn connect(ui: &Toolbox) {
    let s = ui.global::<ChartState>();
    let mut initial = Session::default();

    s.set_metrics(model(
        Metric::ALL
            .iter()
            .map(|metric| metric.metadata().label.into()),
    ));
    initial.refresh(&s);
    let session = Rc::new(RefCell::new(initial));
    live::connect(ui, session.clone());
    let cursor = session.clone();
    let weak = ui.as_weak();
    s.on_inspect(move |x| {
        if let Some(ui) = weak.upgrade() {
            cursor.borrow().inspect(&ui.global::<ChartState>(), x);
        }
    });

    let keys = session.clone();
    let weak = ui.as_weak();
    s.on_step(move |forward, active| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ChartState>();
        let state = keys.borrow();
        let from = state.timestamp(s.get_start());
        let to = state.timestamp(s.get_start() + s.get_span());
        let time = projection::next(
            &state.series,
            active.then(|| state.cursor.get()),
            forward,
            from,
            to,
        );
        s.set_position(state.x(time));
        state.show(&s, time);
    });
    let axis = session.clone();
    s.on_day_label(move |x, _, zoom| {
        let state = axis.borrow();
        let ms = state.timestamp(x);
        if f64::from(zoom) * (state.span as f64) < (2 * sample::DAY) as f64 {
            let mins = ms.rem_euclid(sample::DAY) / 60000;
            format!("{:02}:{:02}", mins / 60, mins % 60).into()
        } else if state.span > 365 * sample::DAY {
            date(ms, true)
                .split('·')
                .next()
                .unwrap_or_default()
                .trim()
                .into()
        } else {
            date(ms + 500, false).into()
        }
    });
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let weak = ui.as_weak();
    s.on_import_file(move |name, mode| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ChartState>();
        if s.get_busy() || s.get_sample() || !(0..4).contains(&mode) {
            return;
        }
        let name = name.trim().to_owned();
        if name.is_empty()
            || name.len() > 32
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" _-[]".contains(&b))
        {
            s.set_notice("Enter a username of up to 32 letters, digits, spaces or _ - [ ].".into());
            return;
        }
        s.set_busy(true);
        s.set_notice("Choose a saved osu!track JSON history.".into());
        let path = rfd::FileDialog::new()
            .add_filter("osu!track history", &["json"])
            .pick_file();
        let Some(path) = path else {
            s.set_busy(false);
            s.set_notice("".into());
            return;
        };
        let channel = sender.clone();
        let target = ui.as_weak();
        s.set_notice("Reading history…".into());
        if std::thread::Builder::new()
            .spawn(move || {
                let result = import::load(&path);
                if channel.send((name, mode, result)).is_ok() {
                    let _ = target
                        .upgrade_in_event_loop(|ui| ui.global::<ChartState>().invoke_loaded());
                }
            })
            .is_err()
        {
            s.set_notice("Cannot start the file reader. Try again.".into());
            s.set_busy(false);
        }
    });
    let loaded = session.clone();
    let weak = ui.as_weak();
    s.on_loaded(move || {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ChartState>();
        let Ok((name, mode, result)) = receiver.try_recv() else {
            return;
        };
        s.set_busy(false);
        let mut state = loaded.borrow_mut();
        match result.and_then(|rows| state.insert(name, mode, rows)) {
            Ok(()) => {
                state.refresh(&s);
                s.set_notice("History loaded for this session.".into());
                s.set_username("".into());
            }
            Err(e) => s.set_notice(e.into()),
        }
    });
    let weak = ui.as_weak();
    s.on_edit(move |action, index, arg| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ChartState>();
        if s.get_busy() {
            return;
        }
        let mut state = session.borrow_mut();
        let i = index as usize;
        match action.as_str() {
            "sample" if !state.present.contains(&true) => {
                state.sample = true;
                for (j, name) in ["Nori", "Kiri", "Sumi"].iter().enumerate() {
                    state.present[j] = true;
                    state.players[j].name = (*name).to_owned();
                    state.visible[j] = true;
                    state.modes[j] = MODES[j];
                }
            }
            "clear" => {
                state.present = [false; SIZE];
                state.players = Default::default();
            }
            "metric" if i < Metric::ALL.len() => state.metric = Metric::ALL[i],
            "toggle" if i < SIZE => state.visible[i] = !state.visible[i],
            "remove" if i < SIZE => {
                state.present[i] = false;
                state.players[i] = Player::default();
            }
            "mode" if i < SIZE && (0..4).contains(&arg) => state.modes[i] = arg,
            _ => return,
        }
        if !state.present.contains(&true) {
            state.sample = false;
            s.set_span(1.0);
            s.set_start(0.0);
            s.set_position(85.5 / 122.0);
        }
        let read_mode = action == "mode"
            && state.players[i].id.is_some()
            && state.players[i].histories[arg as usize].is_empty();
        s.set_notice("".into());
        state.refresh(&s);
        drop(state);
        if read_mode {
            s.invoke_request_history(index);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_header_omits_seconds_without_rounding_saved_times() {
        let time = START + 85 * sample::DAY + sample::DAY / 2 + 59_987;
        assert_eq!(cursor_stamp(time), "Nov 25, 2024 · 12:00");
        assert_eq!(date(time, true), "Nov 25, 2024 · 12:00:59.987");
    }

    #[test]
    fn rank_hover_switches_to_the_better_rank_only_after_the_midpoint() {
        let mut session = Session {
            metric: Metric::PpRank,
            axis: Axis::new(Metric::PpRank, 20_000.0, 50_000.0),
            ..Session::default()
        };
        for (i, mode) in MODES.into_iter().enumerate() {
            session.series[i] = Series::new(&history(i, mode), session.metric);
        }
        let noon = START + 85 * sample::DAY + sample::DAY / 2;
        let x = session.x(noon);
        let rank = |position| {
            session.series[1]
                .nearest(session.hover_time(position))
                .expect("Kiri has sample ranks")
        };

        let earlier = rank(x);
        let later = rank(x.next_up());
        assert_eq!(rank(x.next_down()).timestamp, earlier.timestamp);
        assert_eq!(earlier.timestamp, noon - 2 * sample::DAY);
        assert_eq!(later.timestamp, noon + 2 * sample::DAY);
        assert_eq!(amount(earlier.value, ""), "28,378");
        assert_eq!(amount(later.value, ""), "28,027");
        assert!(session.axis.y(later.value) < session.axis.y(earlier.value));
    }

    #[test]
    fn histories_are_kept_separate_by_mode_and_name() {
        let mut state = Session::default();
        state
            .insert("Alpha".into(), 0, history(0, 0))
            .expect("first import");
        state
            .insert("alpha".into(), 1, history(1, 1))
            .expect("second mode");
        assert_eq!(state.present.iter().filter(|&&b| b).count(), 1);
        assert_eq!(state.players[0].histories[0].len(), 182);
        assert_eq!(state.players[0].histories[1].len(), 96);
        assert!(state.players[0].histories[2].is_empty());
        assert_eq!(state.modes[0], 1);
    }
    #[test]
    fn nearest_saved_times() {
        let noon = START + 85 * sample::DAY + sample::DAY / 2;
        for (i, (count, stamp)) in [
            (94, "Nov 25, 2024 · 10:31"),
            (72, "Nov 23, 2024 · 12:00"),
            (47, "Nov 26, 2024 · 09:15"),
        ]
        .into_iter()
        .enumerate()
        {
            let rows = history(i, MODES[i]);
            assert_eq!(rows.len(), [182, 96, 121][i]);
            for metric in Metric::ALL {
                let line = Series::new(&rows, metric);
                let p = line.nearest(noon).expect("fixture has observations");
                assert_eq!(date(p.timestamp, true), stamp);
                if metric == Metric::CountRankSs {
                    assert_eq!(p.value, Value::Integer(count));
                }
            }
        }
    }
}
