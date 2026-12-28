//! Public history reads, shared username lookup and explicitly requested snapshots.
use super::{ChartState, Session, Toolbox};
use chart_data::Snapshot;
use osu_api::OsuApi;
use osu_scores::Ruleset;
use osu_track::TrackClient;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{OnceLock, mpsc},
};

static CLIENT: OnceLock<TrackClient> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    slot: usize,
    id: u32,
    mode: Ruleset,
}

fn client() -> Result<&'static TrackClient, String> {
    if CLIENT.get().is_none() {
        let _ = CLIENT.set(TrackClient::new().map_err(|e| e.to_string())?);
    }
    CLIENT
        .get()
        .ok_or_else(|| "Could not initialize osu!track.".into())
}

fn read(target: Target) -> Result<Vec<Snapshot>, String> {
    let rows = client()?
        .history(target.id, target.mode)
        .map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Err("No saved history for this player and mode.".into());
    }
    if rows.len() > 10_000 {
        return Err("This history exceeds the 10,000 snapshot limit.".into());
    }
    if rows
        .iter()
        .any(|r| [r.level, r.pp_raw].into_iter().flatten().any(|v| v > 1e20))
    {
        return Err("A metric is outside the supported range.".into());
    }
    Ok(rows)
}

enum Lookup {
    Id(u32),
    Username(String),
}

fn lookup(input: &str) -> Result<Lookup, &'static str> {
    let input = input.trim();
    if input.bytes().all(|b| b.is_ascii_digit()) {
        return input
            .parse::<u32>()
            .ok()
            .filter(|&id| id != 0)
            .map(Lookup::Id)
            .ok_or("Enter a username or positive player ID.");
    }
    let name = input.strip_prefix('@').unwrap_or(input);
    if name.is_empty()
        || name.len() > 32
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _-[]".contains(&b))
    {
        return Err("Enter an osu! username or player ID.");
    }
    Ok(Lookup::Username(name.into()))
}

enum Request {
    Add {
        lookup: Lookup,
        mode: Ruleset,
        ids: [Option<u32>; super::SIZE],
        free: Option<usize>,
    },
    Existing(Target),
}

fn add_slot(
    ids: &[Option<u32>],
    free: Option<usize>,
    id: u32,
    update: bool,
) -> Result<usize, &'static str> {
    match ids.iter().position(|&existing| existing == Some(id)) {
        Some(_) if update => {
            Err("Player already added. Choose Update on their row to request a snapshot.")
        }
        Some(slot) => Ok(slot),
        None => free.ok_or("Remove a player before adding another."),
    }
}

struct Response {
    target: Target,
    name: Option<String>,
    rows: Result<Vec<Snapshot>, String>,
    warning: String,
}

fn request_snapshot(target: Target) -> Result<(), String> {
    // osu!track never receives the shared credentials. Check the connection
    // again before recording, including for numeric IDs.
    if !OsuApi::default()
        .status()
        .map_err(|e| e.to_string())?
        .connected
    {
        return Err("Connect to the osu! API in Settings before requesting an update.".into());
    }
    client()?
        .update(target.id, target.mode)
        .map_err(|e| e.to_string())
}

impl Request {
    fn run(self, update: bool) -> Result<Response, String> {
        let (target, name) = match self {
            Self::Existing(target) => (target, None),
            Self::Add {
                lookup,
                mode,
                ids,
                free,
            } => {
                let (id, name) = match lookup {
                    Lookup::Id(id) => (id, None),
                    Lookup::Username(username) => {
                        let profile = OsuApi::default()
                            .user(&username, mode)
                            .map_err(|e| e.to_string())?;
                        (profile.id, Some(profile.username))
                    }
                };
                let slot = add_slot(&ids, free, id, update)?;
                (Target { slot, id, mode }, name)
            }
        };
        let warning = if update {
            match request_snapshot(target) {
                Ok(()) => String::new(),
                Err(e) => format!("Update failed. {e}"),
            }
        } else {
            String::new()
        };
        Ok(Response {
            target,
            name,
            rows: read(target),
            warning,
        })
    }
}

impl Session {
    fn request(&self, index: i32, input: &str, mode: i32) -> Result<Request, &'static str> {
        if self.sample {
            return Err("Exit the sample first.");
        }
        if index == -1 {
            return Ok(Request::Add {
                lookup: lookup(input)?,
                mode: Ruleset::try_from(u8::try_from(mode).map_err(|_| "Choose a game mode.")?)?,
                ids: self.players.each_ref().map(|p| p.id),
                free: self.present.iter().position(|p| !*p),
            });
        }
        let slot = index as usize;
        let id = self
            .players
            .get(slot)
            .and_then(|p| p.id)
            .ok_or("Choose an osu!track player.")?;
        let mode = Ruleset::try_from(self.modes[slot] as u8)?;
        Ok(Request::Existing(Target { slot, id, mode }))
    }

    fn apply(&mut self, response: Response, adding: bool) {
        let Response {
            target,
            name,
            rows,
            warning,
        } = response;
        let i = target.slot;
        if adding {
            if self.present[i] && self.players[i].id != Some(target.id) {
                return;
            }
            if !self.present[i] {
                self.visible[i] = true;
                self.players[i].name = format!("#{}", target.id);
            }
            if let Some(name) = name {
                self.players[i].name = name;
            }
            self.players[i].id = Some(target.id);
            self.modes[i] = target.mode as i32;
            self.present[i] = true;
        }
        self.finish(target, rows, warning);
    }
    fn finish(&mut self, target: Target, result: Result<Vec<Snapshot>, String>, warning: String) {
        let player = &mut self.players[target.slot];
        if player.id != Some(target.id) || self.modes[target.slot] != target.mode as i32 {
            return;
        }
        let mode = target.mode as usize;
        match result {
            Ok(rows) => {
                player.histories[mode] = rows;
                player.status[mode] = warning;
            }
            Err(message) => {
                player.status[mode] = if warning.is_empty() {
                    message
                } else {
                    format!("{warning} {message}")
                }
            }
        }
    }
}

fn update_on_add(index: i32, checked: bool) -> bool {
    index == -1 && checked
}

pub(super) fn connect(ui: &Toolbox, session: Rc<RefCell<Session>>) {
    let (send, recv) = mpsc::sync_channel(1);
    let weak = ui.as_weak();
    let start = session.clone();
    ui.global::<ChartState>().on_request_history(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ChartState>();
        s.invoke_load_history(index, update_on_add(index, s.get_update_on_add()));
    });
    let weak = ui.as_weak();
    ui.global::<ChartState>()
        .on_load_history(move |index, update| {
            let Some(ui) = weak.upgrade() else { return };
            let s = ui.global::<ChartState>();
            if s.get_busy() {
                return;
            }
            let request =
                match start
                    .borrow()
                    .request(index, s.get_player_id().as_str(), s.get_new_mode())
                {
                    Ok(t) => t,
                    Err(e) => {
                        s.set_notice(e.into());
                        return;
                    }
                };
            s.set_busy(true);
            if index == -1 {
                s.set_update_on_add(false);
            }
            s.set_notice(
                if update {
                    "Requesting a public snapshot and reading history…"
                } else {
                    "Loading saved history…"
                }
                .into(),
            );
            let sender = send.clone();
            let window = ui.as_weak();
            if std::thread::Builder::new()
                .spawn(move || {
                    let result = request.run(update);
                    if sender.send((index == -1, result)).is_ok() {
                        let _ = window.upgrade_in_event_loop(|ui| {
                            ui.global::<ChartState>().invoke_history_ready()
                        });
                    }
                })
                .is_err()
            {
                s.set_busy(false);
                s.set_notice("Could not start the reader. Try again.".into());
            }
        });
    let weak = ui.as_weak();
    ui.global::<ChartState>().on_history_ready(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Ok((adding, result)) = recv.try_recv() else {
            return;
        };
        let s = ui.global::<ChartState>();
        let mut state = session.borrow_mut();
        match result {
            Ok(response) => {
                state.apply(response, adding);
                state.refresh(&s);
                s.set_notice("".into());
            }
            Err(message) => s.set_notice(message.into()),
        }
        s.set_busy(false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn add_opt_in_never_applies_to_retry_or_mode_changes() {
        assert!(!update_on_add(-1, false));
        assert!(update_on_add(-1, true));
        for slot in 0..super::super::SIZE as i32 {
            assert!(!update_on_add(slot, true));
        }
    }

    #[test]
    fn numeric_names_require_an_explicit_prefix() {
        assert!(matches!(lookup(" 042 "), Ok(Lookup::Id(42))));
        assert!(matches!(lookup("@042"), Ok(Lookup::Username(n)) if n == "042"));
        assert!(matches!(lookup("Player One"), Ok(Lookup::Username(n)) if n == "Player One"));
        for bad in ["", "0", "@", "4294967296", "a/b"] {
            assert!(lookup(bad).is_err());
        }
    }

    #[test]
    fn duplicate_account_cannot_update_on_add() {
        let ids = [None, Some(42)];
        assert!(add_slot(&ids, None, 42, true).is_err());
        assert_eq!(add_slot(&ids, None, 42, false), Ok(1));
        assert!(add_slot(&ids, None, 43, true).is_err());
        assert_eq!(add_slot(&ids, Some(0), 43, true), Ok(0));
    }

    #[test]
    fn exact_target_preserves_files_other_modes_and_last_good_history() {
        let mut s = Session::default();
        s.insert("42".into(), 2, vec![Snapshot::default()])
            .expect("file");
        let Request::Add {
            free, ids, mode, ..
        } = s.request(-1, "Nori", 2).expect("account")
        else {
            panic!("expected add")
        };
        let t = Target {
            slot: add_slot(&ids, free, 42, false).expect("slot"),
            id: 42,
            mode,
        };
        assert_eq!(mode, Ruleset::Catch);
        assert_ne!(t.slot, 0);
        s.apply(
            Response {
                target: t,
                name: Some("Nori".into()),
                rows: Ok(vec![Snapshot {
                    timestamp: 5,
                    ..Snapshot::default()
                }]),
                warning: "Update failed".into(),
            },
            true,
        );
        assert_eq!(s.players[t.slot].status[2], "Update failed");
        s.finish(t, Err("Offline".into()), String::new());
        let other = Target {
            mode: Ruleset::Mania,
            ..t
        };
        s.apply(
            Response {
                target: other,
                name: None,
                rows: Err("Offline".into()),
                warning: String::new(),
            },
            true,
        );
        assert_eq!(s.players[t.slot].name, "Nori");
        assert!(
            matches!(s.request(t.slot as i32, "99", 0), Ok(Request::Existing(target)) if target == other)
        );
        s.finish(t, Ok(vec![]), String::new());
        assert_eq!(s.players[t.slot].histories[2][0].timestamp, 5);
        assert_eq!(s.players[0].histories[2][0].timestamp, 0);
        assert!(s.players[t.slot].histories[3].is_empty());
    }
}
