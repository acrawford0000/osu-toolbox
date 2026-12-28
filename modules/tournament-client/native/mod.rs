//! Native tournament operator and read-only audience window.
mod export;
mod series;
mod storage;
use crate::{Toolbox, TournamentClientState as State, bindings::TournamentBoard};
use series::{Game, Slot, calculate, names_ok, parse_slots};
use slint::{ComponentHandle, ModelRc, SharedString};
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Session {
    names: [String; 2],
    format: i32,
    layout: i32,
    started: bool,
    paused: bool,
    swapped: bool,
    games: Vec<Game>,
    draft: Game,
    pool: String,
    slots: Vec<Slot>,
    rounds: BTreeMap<String, Vec<Slot>>,
}

#[derive(Default)]
struct Operator {
    session: Session,
    path: Option<PathBuf>,
    original: Option<Vec<u8>>,
    pending: String,
    index: usize,
    board: Option<TournamentBoard>,
}

fn list(rows: impl Iterator<Item = String>) -> ModelRc<SharedString> {
    std::rc::Rc::new(slint::VecModel::from(
        rows.map(SharedString::from).collect::<Vec<_>>(),
    ))
    .into()
}

fn total(value: &str) -> String {
    let n = value.trim_start_matches('0');
    if n.is_empty() {
        return "0".into();
    }
    let mut result = String::new();
    for (i, digit) in n.chars().enumerate() {
        if i > 0 && (n.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

impl Session {
    // The table is newest-first, but all series calculations are chronological.
    fn result_index(&self, row: usize) -> Result<usize, &'static str> {
        self.games
            .len()
            .checked_sub(row.saturating_add(1))
            .ok_or("Missing result.")
    }

    fn correct(&mut self, index: usize, game: Game) -> Result<(), &'static str> {
        if !self.started || self.paused {
            return Err("Resume the match before correcting a result.");
        }
        let old = std::mem::replace(self.games.get_mut(index).ok_or("Missing result.")?, game);
        if let Err(reason) = calculate(&self.games, self.format + 1) {
            self.games[index] = old;
            return Err(reason);
        }
        Ok(())
    }

    fn sync_input(&mut self, s: &State<'_>) {
        if !self.started {
            self.names = [s.get_left().to_string(), s.get_right().to_string()];
            self.format = s.get_format();
        }
        self.layout = s.get_layout();
        self.pool = s.get_pool().to_string();
        self.draft = Game {
            title: s.get_title().to_string(),
            totals: [s.get_a().to_string(), s.get_b().to_string()],
        };
    }

    fn present(&self, s: &State<'_>, private: bool) {
        let Ok(score) = calculate(&self.games, self.format + 1) else {
            return;
        };
        s.set_started(self.started);
        if !private && !self.started {
            return;
        }
        s.set_format(self.format);
        s.set_layout(self.layout);
        s.set_swapped(self.swapped);
        s.set_left(self.names[0].as_str().into());
        s.set_right(self.names[1].as_str().into());
        s.set_lp(score.points[0]);
        s.set_rp(score.points[1]);
        s.set_phase(
            match score.champion {
                Some(i) => format!("{} wins", self.names[i]),
                None if self.paused => "Intermission".into(),
                None => "Live".into(),
            }
            .into(),
        );
        s.set_next(if score.champion.is_some() {
            "Final".into()
        } else if matches!(score.rows.last(), Some((_, None))) {
            format!("Replay map {}", score.map).into()
        } else {
            format!("Map {}", score.map).into()
        });
        let rows = self.games.iter().zip(score.rows.iter()).rev();
        let winner_name = |winner: Option<usize>| winner.map_or("Tie", |i| self.names[i].as_str());
        if let Some((game, (map, winner))) = rows.clone().next() {
            let outcome = if winner.is_some() {
                format!("{} won", winner_name(*winner))
            } else {
                "Tie".to_owned()
            };
            let title = if game.title.is_empty() {
                String::new()
            } else {
                format!(" · {}", game.title)
            };
            s.set_detail(format!("Map {map}{title} · {outcome}").into());
            s.set_last_a(total(&game.totals[0]).into());
            s.set_last_b(total(&game.totals[1]).into());
        } else {
            s.set_detail("".into());
            s.set_last_a("".into());
            s.set_last_b("".into());
        }
        if !private {
            return;
        }
        s.set_scores_a(list(rows.clone().map(|(g, _)| total(&g.totals[0]))));
        s.set_scores_b(list(rows.clone().map(|(g, _)| total(&g.totals[1]))));
        s.set_winners(list(
            rows.clone().map(|(_, (_, w))| winner_name(*w).to_owned()),
        ));
        s.set_history(list(
            rows.map(|(g, (map, _))| format!("{map}    {}", g.title)),
        ));
        s.set_paused(self.paused);
        s.set_final_game(score.champion.is_some());
        s.set_title(self.draft.title.as_str().into());
        s.set_a(self.draft.totals[0].as_str().into());
        s.set_b(self.draft.totals[1].as_str().into());
        s.set_pool(self.pool.as_str().into());
        s.set_slots(list(self.slots.iter().map(|slot| {
            format!(
                "{}  ·  {}  {}   {}",
                slot.label, slot.id, slot.title, slot.status
            )
        })));
        let selection = s.get_selection();
        s.set_saved(list(self.rounds.keys().cloned()));
        s.set_selection(selection.max(0).min(self.rounds.len() as i32 - 1));
        self.validate(s);
    }

    fn validate(&self, s: &State<'_>) {
        s.set_ready(names_ok(&self.names));
        let result = self.draft.winner();
        s.set_valid(self.started && !self.paused && !s.get_final_game() && result.is_ok());
        s.set_prediction(if s.get_final_game() {
            "Series complete".into()
        } else if self.paused {
            "Resume to enter scores.".into()
        } else {
            match result {
                Ok(Some(i)) => format!("Draft winner · {}", self.names[i]).into(),
                Ok(None) => "Tie · Replay this map".into(),
                Err(reason) => reason.into(),
            }
        });
    }
}

impl Operator {
    fn restore(&mut self) -> Result<(), &'static str> {
        let data = storage::read(self.path.as_deref().ok_or("Local storage unavailable.")?)?;
        let session: Session = match &data {
            Some(bytes) => serde_json::from_slice(bytes)
                .map_err(|_| "Unreadable save. Keep mine to replace it.")?,
            None => Session {
                format: 2,
                ..Session::default()
            },
        };
        if !(0..=7).contains(&session.format)
            || !(0..=2).contains(&session.layout)
            || session.started && !names_ok(&session.names)
            || !session.started && (!session.games.is_empty() || session.paused)
            || session.slots.len() > 32
            || session.rounds.values().any(|slots| slots.len() > 32)
            || calculate(&session.games, session.format + 1).is_err()
        {
            return Err("Invalid saved match. Keep mine to replace it.");
        }
        self.original = data;
        self.session = session;
        Ok(())
    }

    fn persist(&mut self, replace: bool) -> Result<(), &'static str> {
        let path = self.path.as_deref().ok_or("Local storage unavailable.")?;
        self.original = Some(storage::persist(
            path,
            &self.session,
            self.original.as_deref(),
            replace,
        )?);
        Ok(())
    }

    fn board(&mut self, ui: &Toolbox) -> Result<(), String> {
        let s = ui.global::<State>();
        if let Some(board) = &self.board {
            board.hide().map_err(|e| e.to_string())?;
            self.board = None;
            s.set_showing(false);
        } else {
            let board = TournamentBoard::new().map_err(|e| e.to_string())?;
            self.session.present(&board.global::<State>(), false);
            board.set_theme(s.get_theme());
            let weak = ui.as_weak();
            board.window().on_close_requested(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<State>().invoke_act("closed".into(), 0);
                }
                slint::CloseRequestResponse::HideWindow
            });
            board.show().map_err(|e| e.to_string())?;
            board
                .window()
                .set_size(slint::PhysicalSize::new(1920, 1080));
            self.board = Some(board);
            s.set_showing(true);
        }
        Ok(())
    }

    fn act(&mut self, ui: &Toolbox, request: &str, index: usize) -> Result<(), String> {
        let s = ui.global::<State>();
        if request == "theme" {
            if let Some(board) = &self.board {
                board.set_theme(s.get_theme());
            }
            return Ok(());
        }
        if request == "closed" {
            self.board = None;
            s.set_showing(false);
            return Ok(());
        }
        if request == "board" {
            return self.board(ui);
        }
        self.session.sync_input(&s);
        if matches!(request, "results" | "charts" | "player") {
            return export::start(ui, &self.session, request);
        }
        if request == "draft" {
            self.session.validate(&s);
            if s.get_edit().is_empty() {
                self.save(&s, false);
            }
            return Ok(());
        }
        s.set_message("".into());
        if request == "cancel" {
            self.pending.clear();
            s.set_confirm("".into());
            s.set_edit("".into());
            return Ok(());
        }
        let confirmed = request == "confirm";
        let pending = std::mem::take(&mut self.pending);
        let (action, i) = if confirmed {
            s.set_confirm("".into());
            (pending.as_str(), self.index)
        } else {
            (request, index)
        };
        let m = &mut self.session;
        if !confirmed {
            let question = match action {
                "fresh-pool" => Some("Clear the current round? Saved rounds will stay available."),
                "delete-pool" => {
                    Some("Delete this saved round? The current slots will stay in the editor.")
                }
                "new" => Some("Clear this match and its results?"),
                "undo" if m.draft != Game::default() => {
                    Some("Replace the current draft with the last result?")
                }
                "replace" => Some("Overwrite the local save with this copy?"),
                "reload" => Some("Discard your changes and load the local save?"),
                "load" => Some("Replace the current mappool with the saved round?"),
                "save" if m.rounds.contains_key(m.pool.trim()) => Some("Replace this saved round?"),
                "remove" => Some("Remove this slot?"),
                _ => None,
            };
            if let Some(question) = question {
                self.pending = action.into();
                self.index = i;
                s.set_confirm(question.into());
                return Ok(());
            }
        }
        match action {
            "start" if names_ok(&m.names) => {
                m.names = m.names.clone().map(|name| name.trim().to_owned());
                m.started = true;
            }
            "pause" => m.paused = !m.paused,
            "swap" => {
                m.swapped = !m.swapped;
                m.names.swap(0, 1);
                m.draft.totals.swap(0, 1);
                for game in &mut m.games {
                    game.totals.swap(0, 1);
                }
            }
            "record" if s.get_valid() => {
                let replay = m.draft.winner()?.is_none();
                let game = std::mem::take(&mut m.draft);
                if replay {
                    m.draft.title.clone_from(&game.title);
                }
                m.games.push(game);
            }
            "undo" if !m.paused => m.draft = m.games.pop().ok_or("No results to undo.")?,
            "new" => {
                m.names = Default::default();
                m.started = false;
                m.paused = false;
                m.swapped = false;
                m.draft = Game::default();
                m.games.clear();
                m.format = 2;
            }
            "rename" => {
                s.set_first(m.names[0].as_str().into());
                s.set_second(m.names[1].as_str().into());
                s.set_edit("Edit teams".into());
                return Ok(());
            }
            "correct" if !m.paused => {
                self.index = m.result_index(i)?;
                let game = &m.games[self.index];
                s.set_correction(game.title.as_str().into());
                s.set_first(game.totals[0].as_str().into());
                s.set_second(game.totals[1].as_str().into());
                s.set_edit("Correct result".into());
                return Ok(());
            }
            "edit-slot" => {
                let slot = m.slots.get(i).ok_or("Missing slot.")?;
                self.index = i;
                s.set_first(slot.label.as_str().into());
                s.set_second(slot.id.to_string().into());
                s.set_correction(slot.title.as_str().into());
                s.set_edit("Edit slot".into());
                return Ok(());
            }
            "apply" => {
                let pair = [s.get_first().to_string(), s.get_second().to_string()];
                if s.get_edit() == "Edit slot" {
                    series::edit_slot(
                        &mut m.slots,
                        self.index,
                        &pair[0],
                        &pair[1],
                        &s.get_correction(),
                    )?;
                } else if s.get_edit() == "Edit teams" {
                    if !names_ok(&pair) {
                        return Err("Use distinct team names of up to 40 characters.".into());
                    }
                    m.names = pair.map(|name| name.trim().to_owned());
                } else if s.get_edit() == "Correct result" {
                    m.correct(
                        self.index,
                        Game {
                            title: s.get_correction().to_string(),
                            totals: pair,
                        },
                    )?;
                } else {
                    return Err("Choose a result to correct.".into());
                }
                s.set_edit("".into());
            }
            "add" => {
                m.slots = parse_slots(&m.slots, &s.get_paste())?;
                s.set_paste("".into());
            }
            "fresh-pool" => {
                m.pool.clear();
                m.slots.clear();
                s.set_paste("".into());
            }
            "delete-pool" => {
                let key = m
                    .rounds
                    .keys()
                    .nth(i)
                    .cloned()
                    .ok_or("Choose a saved round.")?;
                m.rounds.remove(&key);
            }
            "save" => {
                let name = m.pool.trim();
                if name.is_empty() || name.chars().count() > 80 || m.slots.is_empty() {
                    return Err("Name the round (up to 80 characters) and add maps.".into());
                }
                m.rounds.insert(name.into(), m.slots.clone());
            }
            "load" => {
                let (name, slots) = m.rounds.iter().nth(i).ok_or("Choose a saved round.")?;
                m.pool.clone_from(name);
                m.slots.clone_from(slots);
            }
            "pick" | "ban" | "clear" => {
                let slot = m.slots.get_mut(i).ok_or("Missing slot.")?;
                slot.status = match action {
                    "pick" => "Picked",
                    "ban" => "Banned",
                    _ => "",
                }
                .into();
                if action == "pick"
                    && m.started
                    && !m.paused
                    && !s.get_final_game()
                    && m.draft.title.is_empty()
                {
                    m.draft.title = if slot.title.is_empty() {
                        format!("{} · {}", slot.label, slot.id)
                    } else {
                        slot.title.clone()
                    };
                }
            }
            "remove" if i < m.slots.len() => {
                m.slots.remove(i);
            }
            "reset" => {
                for slot in &mut m.slots {
                    slot.status.clear();
                }
            }
            "layout" | "retry" | "replace" => {}
            "reload" => {
                self.restore()?;
                s.set_failure("".into());
                s.set_edit("".into());
            }
            _ => return Err("Check your entries and try again.".into()),
        }
        self.session.present(&s, true);
        if let Some(board) = &self.board {
            self.session.present(&board.global::<State>(), false);
        }
        if action != "reload" {
            self.save(&s, action == "replace");
        }
        if action == "save" && s.get_failure().is_empty() {
            if let Some(pos) = self
                .session
                .rounds
                .keys()
                .position(|name| name == self.session.pool.trim())
            {
                s.set_selection(pos as i32);
            }
            s.set_message("Round saved.".into());
        }
        Ok(())
    }

    fn save(&mut self, s: &State<'_>, replace: bool) {
        match self.persist(replace) {
            Ok(()) => s.set_failure("".into()),
            Err(e) => s.set_failure(e.into()),
        }
    }
}

pub(crate) fn connect(ui: &Toolbox) {
    let path = crate::data_root().map(|root| storage::location(&root, ui.get_standalone()));
    let mut op = Operator {
        path,
        ..Operator::default()
    };
    let s = ui.global::<State>();
    if let Err(error) = op.restore() {
        op.session.format = 2;
        s.set_failure(error.into());
    }
    op.session.present(&s, true);
    let op = RefCell::new(op);
    let weak = ui.as_weak();
    s.on_act(move |request, index| {
        if let Some(ui) = weak.upgrade()
            && let Ok(mut op) = op.try_borrow_mut()
            && let Err(error) = op.act(&ui, &request, index.max(0) as usize)
        {
            ui.global::<State>().set_message(error.into());
        }
    });
}

#[cfg(test)]
mod recovery {
    use super::*;
    use std::fs;

    fn game(left: u32, right: u32) -> Game {
        Game {
            title: "Test".into(),
            totals: [left.to_string(), right.to_string()],
        }
    }

    fn finished() -> Session {
        Session {
            names: ["Blue".into(), "Gold".into()],
            started: true,
            format: 1,
            games: vec![game(3, 1), game(1, 2), game(2, 0)],
            ..Session::default()
        }
    }

    #[test]
    fn correction_reopens_and_renumbers_or_rolls_back() -> Result<(), &'static str> {
        let mut m = finished();
        let original = m.games.clone();
        let middle = m.result_index(1)?;
        assert!(m.correct(middle, game(4, 0)).is_err());
        assert_eq!(m.games, original);
        let first = m.result_index(2)?;
        m.correct(first, game(1, 1))?;
        let score = calculate(&m.games, m.format + 1)?;
        assert_eq!(score.points, [1, 1]);
        assert_eq!(score.champion, None);
        assert_eq!(score.rows, vec![(1, None), (1, Some(1)), (2, Some(0))]);
        assert_eq!(score.map, 3);
        m.correct(first, game(3, 1))?;
        assert_eq!(calculate(&m.games, m.format + 1)?.champion, Some(0));
        assert!(m.correct(first, game(0, 1)).is_err());
        assert_eq!(m.games, original);
        Ok(())
    }

    #[test]
    fn correcting_an_early_tie_can_decide_the_last_map() -> Result<(), &'static str> {
        let mut m = finished();
        m.games = vec![game(3, 1), game(2, 2), game(0, 1)];
        let middle = m.result_index(1)?;
        m.correct(middle, game(0, 2))?;
        let score = calculate(&m.games, m.format + 1)?;
        assert_eq!(
            (score.champion, score.points, score.map),
            (Some(1), [1, 2], 3)
        );
        Ok(())
    }

    #[test]
    fn fresh_operator_restores_corrected_series_in_only_its_host()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let operator = |standalone| Operator {
            path: Some(storage::location(&root, standalone)),
            ..Operator::default()
        };
        {
            let mut op = operator(false);
            op.session = finished();
            op.persist(false)?;
            op.session.correct(0, game(1, 1))?;
            op.session.draft = game(9, 8);
            op.session.paused = true;
            op.session.swapped = true;
            op.session.layout = 1;
            op.session.pool = "Final".into();
            op.session.slots = parse_slots(&[], "NM1 1234 Example")?;
            op.session
                .rounds
                .insert("Final".into(), op.session.slots.clone());
            op.persist(false)?;
        }
        let mut standalone = operator(true);
        standalone.restore()?;
        assert!(!standalone.session.started);
        assert!(standalone.session.games.is_empty());
        standalone.persist(false)?;
        let mut resumed = operator(false);
        resumed.restore()?;
        let m = resumed.session;
        assert_eq!(m.names, ["Blue", "Gold"]);
        assert_eq!(m.draft, game(9, 8));
        assert!(m.started && m.paused && m.swapped);
        assert_eq!(m.layout, 1);
        assert_eq!(m.format, 1);
        assert_eq!(m.rounds["Final"][0].id, 1234);
        assert_eq!(m.slots[0].label, "NM1");
        let score = calculate(&m.games, m.format + 1)?;
        assert_eq!((score.points, score.map, score.champion), ([1, 1], 3, None));
        Ok(())
    }

    #[test]
    fn stale_save_cannot_replace_a_new_draft() {
        let temp = tempfile::tempdir().expect("temporary storage");
        let operator = || Operator {
            path: Some(temp.path().join("session.json")),
            ..Operator::default()
        };
        let mut first = operator();
        let mut second = operator();
        first.restore().expect("new match");
        second.restore().expect("new match");
        first.session.names = ["Blue".into(), "Gold".into()];
        first.session.started = true;
        first.session.paused = true;
        first.session.swapped = true;
        first.session.layout = 2;
        first.session.draft.totals[0] = "12345".into();
        first.persist(false).expect("write draft");
        assert!(second.persist(false).is_err());
        second.restore().expect("restore new draft");
        assert!(second.session.paused && second.session.swapped);
        assert_eq!(second.session.layout, 2);
        assert_eq!(second.session.draft.totals[0], "12345");
    }

    #[test]
    fn invalid_save_requires_explicit_replacement() {
        let temp = tempfile::tempdir().expect("temporary storage");
        let path = temp.path().join("session.json");
        fs::write(&path, b"{").expect("fixture");
        let mut op = Operator {
            path: Some(path.clone()),
            ..Operator::default()
        };
        assert!(op.restore().is_err());
        assert!(op.persist(false).is_err());
        assert_eq!(fs::read(&path).expect("original"), b"{");
        op.persist(true).expect("confirmed replacement");
        op.restore().expect("read replacement");
    }
}
