//! Explicit lookups, bounded library reads and the default-client difficulty link.
use super::{Managed, Reply, media_library};
use score_engine::catalog::recommendations::Candidate;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::Window;

fn main_window(window: &Window) -> Reply<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Use PP Recommender in the main Toolbox window.")
    }
}

#[derive(Serialize)]
struct Best {
    id: u32,
    stars: Option<f64>,
    mods: Vec<String>,
    pp: Option<f64>,
}

/// Minimal, resolved public sample. No raw API objects or credentials.
#[derive(Serialize)]
pub struct Player {
    name: String,
    plays: Vec<Best>,
}

/// Resolve one user-requested public best page, without touching score storage.
/// # Errors
/// Reports invalid identity, connection, quota or cancellation errors.
#[tauri::command]
pub async fn pp_player(
    window: Window,
    state: tauri::State<'_, Managed>,
    username: String,
    mode: u8,
) -> Result<Player, String> {
    main_window(&window)?;
    if username.trim().is_empty() || username.len() > 64 || mode > 3 {
        return Err("Check the player and game mode.".into());
    }
    let generation = state.pp_cancel.load(Ordering::Acquire);
    super::blocking(window, move |state, _| {
        let _job = state
            .pp_reader
            .try_lock()
            .map_err(|_| "Wait for the previous request to finish, then retry.")?;
        let cancelled = || state.pp_cancel.load(Ordering::Acquire) != generation;
        if cancelled() {
            return Err("Lookup cancelled.");
        }
        let page = osu_api::OsuApi::default().user_scores(
            username.trim(),
            mode,
            osu_api::ScoreCategory::Best,
            0,
            cancelled,
        );
        if cancelled() {
            return Err("Lookup cancelled.");
        }
        Ok(page)
    })
    .await?
    .map(|page| Player {
        name: page.player.username,
        plays: page
            .scores
            .into_iter()
            .map(|s| Best {
                id: s.beatmap_id,
                stars: s.stars,
                mods: s.mods,
                pp: s.pp,
            })
            .collect(),
    })
    .map_err(|err| match err {
        osu_api::Error::Http(404) => "No player found. Check the name and mode.".into(),
        _ => err.to_string(),
    })
}

/// Rebuild the session candidate list, retaining no file handles.
/// # Errors
/// Reports an unpublished, cancelled or unreadable catalog.
#[tauri::command]
pub async fn pp_pool(
    window: Window,
    state: tauri::State<'_, Managed>,
    mode: u8,
    revisions: Vec<String>,
) -> Reply<Vec<Candidate>> {
    main_window(&window)?;
    let generation = state.pp_cancel.load(Ordering::Acquire);
    media_library(window,move|p,state,_|{
        let _job=state.pp_reader.try_lock().map_err(|_|"Wait for the previous request to finish, then retry.")?;
        let cancelled=||state.pp_cancel.load(Ordering::Acquire)!=generation;
        if cancelled(){return Err("Refresh cancelled.");}
        let result=p.pp_candidates(mode,&revisions,cancelled);
        if cancelled(){return Err("Refresh cancelled.");}
        result.map_err(|e|match e{
            score_engine::Error::Operation(reason) if reason=="PP read limit"=>"Read limit reached. Try a smaller pool.",
            _=>"Library unavailable. Check your folders and refresh the library in Beatmap Explorer."
        })
    }).await
}

/// Cancel only PP Recommender work.
/// # Errors
/// Rejects requests from secondary windows.
#[tauri::command]
pub fn pp_cancel(window: Window, state: tauri::State<'_, Managed>) -> Reply<()> {
    main_window(&window)?;
    state.pp_cancel.fetch_add(1, Ordering::Release);
    Ok(())
}

fn link(id: u32) -> Reply<String> {
    if id == 0 {
        return Err("Invalid difficulty ID.");
    }
    Ok(format!("osu://b/{id}"))
}

/// Hand off a numeric difficulty only after an explicit action.
/// # Errors
/// Rejects stale installed revisions and missing system handlers.
#[tauri::command]
pub async fn pp_open_beatmap(
    window: Window,
    client: String,
    id: u32,
    set: u32,
    revision: Option<String>,
) -> Reply<()> {
    main_window(&window)?;
    let url = link(id)?;
    if let Some(hash) = revision {
        media_library(window, move |p, _, _| {
            let valid = p
                .pp_installed(&hash, id, set, &client)
                .map_err(|_| "Check the library or copy the link.")?;
            if !valid {
                return Err("Installed difficulty changed. Refresh the pool or copy the link.");
            }
            Ok(())
        })
        .await?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        opener::open(url)
            .map_err(|_| "No osu! handler responded. Copy the difficulty link instead.")
    })
    .await
    .map_err(|_| "Could not send the link.")?
}

#[test]
fn opens_the_difficulty_and_rejects_zero() {
    assert_eq!(link(902).as_deref(), Ok("osu://b/902"));
    assert!(link(0).is_err());
}
