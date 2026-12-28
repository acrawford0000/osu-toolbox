use super::{Job, Play, ScoreExplorerRow, ScoreExplorerState, Toolbox};
use crate::{MedalBrowserState, bindings::Preferences};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::{Arc, mpsc::SyncSender};

const MINUTES: [i64; 6] = [5, 15, 30, 60, 180, 720];
const SIZE: usize = 12;

fn utc(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::AutoSi, true)
        .trim_end_matches('Z')
        .replace('T', " ")
}

fn verified(player: &str, current: &str, id: &str) -> Option<u32> {
    if player.is_empty() || player != current {
        return None;
    }
    id.parse().ok().filter(|&id| id > 1)
}

pub(super) struct Request {
    ticket: i32,
    account: u32,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    page: usize,
}

struct Candidates {
    known: bool,
    total: usize,
    page: usize,
    rows: Vec<(DateTime<Utc>, Arc<Play>)>,
}

impl Request {
    fn new(ticket: i32, account: u32, earned: &str, index: i32, page: i32) -> Option<Self> {
        let center = DateTime::parse_from_rfc3339(earned).ok()?.to_utc();
        let radius = TimeDelta::minutes(*MINUTES.get(index as usize)?);
        Some(Self {
            ticket,
            account,
            from: center.checked_sub_signed(radius)?,
            to: center.checked_add_signed(radius)?,
            page: page.max(0) as usize,
        })
    }

    // Only the worker's imported history is eligible. Display aliases, Explore
    // filters and the separate sample data never participate in this query.
    fn find(&self, history: &[Arc<Play>]) -> Candidates {
        let mut known = false;
        let mut matches = Vec::new();
        for play in history {
            if play.player_id != Some(u64::from(self.account)) {
                continue;
            }
            known = true;
            if let Ok(time) = DateTime::parse_from_rfc3339(&play.date) {
                let time = time.to_utc();
                if (self.from..=self.to).contains(&time) {
                    matches.push((time, play));
                }
            }
        }
        matches.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        let total = matches.len();
        let page = self.page.min(total.saturating_sub(1) / SIZE);
        let rows = matches
            .into_iter()
            .skip(page * SIZE)
            .take(SIZE)
            .map(|(time, play)| (time, Arc::clone(play)))
            .collect();
        Candidates {
            known,
            total,
            page,
            rows,
        }
    }

    pub(super) fn run(self, ui: &slint::Weak<Toolbox>, history: &[Arc<Play>]) {
        let result = self.find(history);
        let _ = ui.upgrade_in_event_loop(move |ui| {
            let s = ui.global::<ScoreExplorerState>();
            if !s.get_nearby() || s.get_nearby_ticket() != self.ticket || s.get_busy() {
                return;
            }
            s.set_nearby_pending(false);
            if !s.get_verified_player() {
                return;
            }
            let rows: Vec<_> = result
                .rows
                .into_iter()
                .map(|(time, play)| {
                    let title = if play.title.is_empty() || play.title == "Unmatched beatmap" {
                        format!("Unmatched beatmap · {}", play.map_hash)
                    } else {
                        format!("{} – {} [{}]", play.artist, play.title, play.difficulty)
                    };
                    ScoreExplorerRow {
                        title: title.into(),
                        subtitle: format!(
                            "{} · {} · {} · {}",
                            play.player,
                            play.clients(),
                            play.mode(),
                            play.mods()
                        )
                        .into(),
                        meta: utc(time).into(),
                        accuracy: play
                            .accuracy
                            .map_or_else(|| "—".to_owned(), |a| format!("{a:.2}%"))
                            .into(),
                        ..Default::default()
                    }
                })
                .collect();
            s.set_nearby_rows(ModelRc::new(VecModel::from(rows)));
            s.set_nearby_total(result.total as i32);
            s.set_nearby_page(result.page as i32);
            s.set_nearby_message(match result.total {
                0 if !result.known => "No local plays assigned to this account".into(),
                0 => "No plays in this interval".into(),
                1 => "1 candidate play · Newest first".into(),
                n => format!("{n} candidate plays · Newest first").into(),
            });
        });
    }
}

pub(super) fn connect(ui: &Toolbox, tx: SyncSender<Job>) {
    let s = ui.global::<ScoreExplorerState>();
    let weak = ui.as_weak();
    s.on_find_nearby(move |page| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ScoreExplorerState>();
        let ticket = s.get_nearby_ticket().wrapping_add(1);
        s.set_nearby_ticket(ticket);
        s.set_nearby_rows(ModelRc::default());
        s.set_nearby_total(0);
        s.set_nearby_pending(false);
        s.set_nearby_failed(false);
        let Some(id) = verified(
            &s.get_award_player(),
            &ui.global::<Preferences>().get_username(),
            &s.get_award_id(),
        ) else {
            return;
        };
        let Some(request) = Request::new(ticket, id, &s.get_earned(), s.get_radius(), page) else {
            s.set_nearby_message("Invalid award time or interval.".into());
            return;
        };
        s.set_interval(format!("UTC · {} – {}", utc(request.from), utc(request.to)).into());
        if s.get_busy() || s.get_import_count() == 0 || !s.get_nearby_local() {
            return;
        }
        if tx.try_send(Job::Nearby(request)).is_err() {
            s.set_nearby_failed(true);
            s.set_nearby_message("Couldn’t read nearby plays. Try again.".into());
        } else {
            s.set_nearby_pending(true);
        }
    });
    s.set_nearby_ready(true);
}

pub(crate) fn connect_nearby(ui: &Toolbox) {
    if ui.get_standalone() || !ui.global::<ScoreExplorerState>().get_nearby_ready() {
        return;
    }
    let browser = ui.global::<MedalBrowserState>();
    let weak = ui.as_weak();
    browser.on_open_nearby(move |medal, player, id, earned| {
        let Some(ui) = weak.upgrade() else { return };
        let browser = ui.global::<MedalBrowserState>();
        if ui.get_route() != "medal-browser"
            || browser.get_imported()
            || browser.get_player() != player
            || verified(&player, &ui.global::<Preferences>().get_username(), &id).is_none()
        {
            browser.set_progress_error(
                "Nearby plays requires the current default player and a valid osu! ID.".into(),
            );
            return;
        }
        let Ok(center) = DateTime::parse_from_rfc3339(&earned) else {
            browser.set_progress_error("Nearby plays requires a valid award time.".into());
            return;
        };
        let s = ui.global::<ScoreExplorerState>();
        s.set_award(medal);
        s.set_award_player(player);
        s.set_award_id(id);
        s.set_earned(earned);
        s.set_earned_utc(utc(center.to_utc()).into());
        s.set_radius(1);
        s.set_nearby_local(s.get_imported());
        s.set_nearby(true);
        ui.set_route("score-explorer".into());
        s.invoke_find_nearby(0);
    });
    let weak = ui.as_weak();
    ui.global::<ScoreExplorerState>().on_back_to_medal(move || {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ScoreExplorerState>();
        if s.get_nearby() && ui.get_route() == "score-explorer" {
            s.set_nearby(false);
            ui.set_route("medal-browser".into());
        }
    });
    let weak = ui.as_weak();
    ui.global::<ScoreExplorerState>().on_nearby_hidden(move || {
        if let Some(ui) = weak.upgrade()
            && ui.get_route() != "score-explorer"
        {
            ui.global::<ScoreExplorerState>().set_nearby(false);
        }
    });
    browser.set_nearby_available(true);
}

#[cfg(test)]
mod tests {
    use super::super::History;
    use super::*;
    const MIDNIGHT: &str = "2026-06-21T00:00:00.125Z";

    fn play(account: Option<u64>, date: &str) -> serde_json::Result<Arc<Play>> {
        let mut plays: Vec<Play> = serde_json::from_str(include_str!("sample.json"))?;
        let mut play = plays.remove(0);
        play.id = date.into();
        play.player_id = account;
        play.date = date.into();
        Ok(play.indexed())
    }

    #[test]
    fn requires_current_shared_player_and_real_id() {
        assert_eq!(verified("Demo", "Demo", "42"), Some(42));
        assert_eq!(verified("", "", "42"), None);
        assert_eq!(verified("Demo", "Other", "42"), None);
        for id in ["", "0", "1", "4294967296"] {
            assert_eq!(verified("Demo", "Demo", id), None);
        }
        assert!(Request::new(0, 42, "2026-06-21", 1, 0).is_none());
        assert!(Request::new(0, 42, MIDNIGHT, 6, 0).is_none());
    }

    #[test]
    fn inclusive_offsets_across_midnight_ignore_names_and_unassigned_scores()
    -> Result<(), Box<dyn std::error::Error>> {
        let early = "2026-06-20T23:45:00.125Z";
        let late = "2026-06-21T02:15:00.125+02:00";
        let history = vec![
            play(Some(42), early)?,
            play(Some(42), late)?,
            play(Some(42), "2026-06-21T00:15:00.126Z")?,
            play(Some(42), "2026-06-21T00:00:00")?,
            play(None, MIDNIGHT)?,
            play(Some(43), MIDNIGHT)?,
        ];
        let mut request = Request::new(0, 42, MIDNIGHT, 1, 0).ok_or("invalid fixture")?;
        let result = request.find(&history);
        assert_eq!(result.total, 2);
        assert_eq!(result.rows[0].1.date, late);
        assert_eq!(result.rows[1].1.date, early);
        request.account = 44;
        assert!(!request.find(&history).known);
        let narrow = Request::new(0, 42, MIDNIGHT, 0, 0)
            .ok_or("invalid fixture")?
            .find(&history);
        assert!(narrow.known);
        assert_eq!(narrow.total, 0);
        Ok(())
    }

    #[test]
    fn clamps_pages_and_preserves_ties() -> Result<(), Box<dyn std::error::Error>> {
        let history = (0..13)
            .map(|_| play(Some(42), MIDNIGHT))
            .collect::<Result<History, _>>()?;
        let result = Request::new(0, 42, MIDNIGHT, 5, 99)
            .ok_or("invalid fixture")?
            .find(&history);
        assert_eq!(result.page, 1);
        assert_eq!(result.rows.len(), 1);
        assert!(Arc::ptr_eq(&result.rows[0].1, &history[12]));
        Ok(())
    }
}
