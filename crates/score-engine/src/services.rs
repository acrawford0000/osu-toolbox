//! Typed native operations. Never register a general-purpose service dispatcher with a webview.
use crate::{
    Control, Error, Profile, audio, calculators, downloads, library, links, online_replays,
    player_profiles, players, profile::encode, replay_actions, replays,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

use osu_scores::Calculator;

/// Trusted native requests that return a single UTF-8 JSON payload.
/// Paths must come from the native picker. Do not deserialize this enum from IPC.
pub enum Service<'a> {
    /// Resolve the selected play's confined audio track and preview details.
    Track(&'a str),
    /// List manually linked accounts.
    Accounts,
    /// Save a local account ID, current name and previous names.
    Link(u64, String, Vec<String>),
    /// Remove a manual link without deleting plays.
    Unlink(u64),
    /// Fetch a public profile and return corrected account assignments.
    RefreshPlayer(u64),
    /// Update only the public metadata cache for a player.
    RefreshMetadata(u64),
    /// Resolve a play's preferred online score URL using canonical IDs and aliases.
    ScoreUrl(&'a str),
    /// Visit a validated online score ID in a ruleset and legacy namespace.
    OpenScore(&'a str, u8, bool),
    /// Visit the official API registration page.
    Register,
    /// Verify a client ID and secret before saving to secure storage.
    Connect(String, String),
    /// Restore the saved connection only if auto-connect was enabled.
    Restore,
    /// Stop online access and disable auto-connect.
    Disconnect,
    /// Remove credentials from secure storage.
    Forget,
    /// Check up to 100 visible plays for local replay availability.
    Replays(&'a [String]),
    /// Query public replay availability for a single play.
    CheckOnline(&'a str),
    /// Export a validated local replay to a chosen folder without overwriting.
    Export(&'a str, &'a Path),
    /// Download and export a verified replay after an explicit online request.
    ExportOnline(&'a str, &'a Path),
    /// Retrieve the saved launcher settings.
    Launchers,
    /// Set or clear a native-selected launcher.
    Launcher(osu_scores::Client, Option<&'a Path>),
    /// Set the preferred replay destination.
    Prefer(replay_actions::Destination),
    /// Open a verified replay exported in this session. None uses the saved destination.
    OpenExport(&'a Path, Option<replay_actions::Destination>),
    /// Reveal a verified replay exported in this session.
    RevealExport(&'a Path),
}

impl Profile {
    /// Return compressed artwork without a base64 round trip.
    ///
    /// # Errors
    /// Returns database or media-index errors.
    pub fn artwork(&self, id: &str) -> Result<Option<Vec<u8>>, Error> {
        self.check_folders()?;
        Ok(library::artwork_read_only(&self.path, id)?)
    }

    /// Execute one explicit native action on a blocking thread.
    ///
    /// # Errors
    /// Rejects conflicting operations, invalid input, failed external services and storage errors.
    pub fn request(&self, action: Service<'_>) -> Result<Vec<u8>, Error> {
        use Service::*;
        let path = &self.path;
        let _job = self.writer()?;
        self.sync_folders_locked()?;
        match action {
            Track(id) => encode(&audio::track_details(path, id)?),
            Accounts => encode(&players::manual_links(&library::db(path)?)?),
            Link(id, name, aliases) => {
                players::save(&library::db(path)?, players::Account { id, name, aliases })?;
                encode(&players::manual_links(&library::db(path)?)?)
            }
            Unlink(id) => {
                players::remove(&library::db(path)?, id)?;
                encode(&players::manual_links(&library::db(path)?)?)
            }
            RefreshPlayer(id) => encode(&player_profiles::refresh(path, id)?),
            RefreshMetadata(id) => {
                player_profiles::refresh_metadata(path, id)?;
                encode(&())
            }
            ScoreUrl(id) => encode(&online_replays::preferred_score_url(path, id)?),
            OpenScore(id, mode, legacy) => {
                links::open_score(id, mode, legacy)?;
                encode(&())
            }
            Register => {
                osu_api::OsuApi::register().map_err(|error| error.to_string())?;
                encode(&())
            }
            Connect(client_id, client_secret) => encode(
                &self
                    .online
                    .api
                    .connect(&client_id, client_secret)
                    .map_err(|e| e.to_string())?,
            ),
            Restore => encode(&self.online.api.restore().map_err(|e| e.to_string())?),
            Disconnect => encode(&self.online.api.disconnect().map_err(|e| e.to_string())?),
            Forget => encode(&self.online.api.forget().map_err(|e| e.to_string())?),
            Replays(ids) => {
                if ids.len() > 100 {
                    return Err(Error::Operation(
                        "Check at most 100 scores at a time".into(),
                    ));
                }
                let warning = replays::refresh_lazer(path).err();
                encode(&replays::availability(path, ids, warning)?)
            }
            CheckOnline(id) => encode(&self.online.check(path, id)?),
            Export(id, folder) | ExportOnline(id, folder) => {
                let exported = if matches!(action, ExportOnline(..)) {
                    self.online.export(path, id, folder)?
                } else {
                    replays::export(path, id, folder)?
                };
                self.exports.record_export(&exported);
                encode(&exported)
            }
            Launchers => encode(&replay_actions::read_settings(&library::db(path)?)?),
            Launcher(client, launcher) => {
                let verified = launcher
                    .map(replay_actions::verified_launcher)
                    .transpose()?;
                encode(&replay_actions::edit_settings(
                    &mut library::db(path)?,
                    |s| {
                        s.set_launcher(client, verified);
                        Ok(())
                    },
                )?)
            }
            Prefer(destination) => encode(&replay_actions::edit_settings(
                &mut library::db(path)?,
                |s| s.prefer(destination),
            )?),
            OpenExport(file, destination) => {
                let settings = replay_actions::read_settings(&library::db(path)?)?;
                if !self.exports.open_with(
                    &settings,
                    destination.unwrap_or_else(|| settings.preferred()),
                    file,
                )? {
                    opener::open(self.exports.exported_path(file)?)
                        .map_err(|_| Error::Operation("Could not open this replay".into()))?;
                }
                encode(&())
            }
            RevealExport(file) => {
                opener::reveal(self.exports.exported_path(file)?)
                    .map_err(|_| Error::Operation("Could not reveal this replay".into()))?;
                encode(&())
            }
        }
    }

    /// Select a calculator without discarding cached results from the other one.
    ///
    /// # Errors
    /// Fails if the database is busy or cannot be updated.
    pub fn select(&self, calculator: Calculator) -> Result<(), Error> {
        let _job = self.writer()?;
        self.sync_folders_locked()?;
        let value = match calculator {
            Calculator::Lazer => "lazer",
            Calculator::Rosu => "rosu",
        };
        let db = library::db(&self.path)?;
        db.execute(
            "INSERT OR REPLACE INTO metadata VALUES('calculator',?1)",
            [value],
        )
        .map_err(|e| Error::Operation(e.to_string()))?;
        self.calculations.stop_and_wait();
        self.calculations.discard_published_updates();
        self.restart_calculator()
    }

    /// Prioritize visible score IDs for background performance calculation.
    pub fn prioritize(&self, ids: Vec<String>) {
        self.calculations.prioritize(ids);
    }

    /// Start or continue pending background work, respecting a saved hold.
    ///
    /// # Errors
    /// Fails if a conflicting operation is active or settings cannot be read.
    pub fn calculate(&self) -> Result<(), Error> {
        let _job = self.writer()?;
        self.sync_folders_locked()?;
        self.restart_calculator()
    }

    /// Wait for the current calculator run to finish on a blocking thread.
    ///
    /// # Errors
    /// Returns the worker failure if calculation stopped unexpectedly.
    pub fn wait_for_calculator(&self) -> Result<(), Error> {
        Ok(self.calculations.wait()?)
    }

    /// Check for pending work without consuming published updates.
    pub fn calculating(&self) -> bool {
        self.calculations.is_running()
    }

    /// Consume at most one batch of 1,000 score updates and the latest progress.
    pub fn calculations(&self) -> impl Serialize {
        self.calculations.status()
    }

    /// Save a calculator hold or resume from committed results.
    ///
    /// # Errors
    /// Fails when the profile is busy or the hold cannot be saved.
    pub fn control_calculator(&self, control: Control) -> Result<(), Error> {
        let _job = self.writer()?;
        if matches!(control, Control::Resume) {
            self.sync_folders_locked()?;
        }
        if calculators::selected(&library::db(&self.path)?) != "lazer" {
            return Err(Error::Operation("Select the lazer calculator first".into()));
        }
        Ok(self.calculations.control(
            self.path.clone(),
            match control {
                Control::Pause => calculators::Action::Pause,
                Control::Resume => calculators::Action::Resume,
                Control::Cancel => calculators::Action::Cancel,
            },
        )?)
    }

    /// Snapshot progress for missing-map recovery.
    pub fn downloads(&self) -> impl Serialize {
        self.downloads.status()
    }

    /// Stop accepting new downloads after in-flight work reaches a checkpoint.
    pub fn pause_downloads(&self) {
        self.downloads.pause();
    }

    /// Run an explicitly authorized missing-map recovery on a blocking thread.
    /// This may access mirrors and install files. A new batch requires the chosen folder.
    ///
    /// # Errors
    /// Fails on unsafe destinations, conflicting jobs, storage or network errors.
    pub fn recover(&self, job: Recovery) -> Result<(), Error> {
        let _job = self.writer()?;
        self.sync_folders_locked()?;
        let automatic = matches!(job, Recovery::Automatic(..));
        let request = match job {
            Recovery::Resume => downloads::Request::Resume,
            Recovery::Selected(folder, player, player_label)
            | Recovery::Automatic(folder, player, player_label) => {
                if !folder.is_absolute() || osu_media::directory(&folder).is_none() {
                    return Err(Error::Operation(
                        "Choose an existing, unlinked destination folder.".into(),
                    ));
                }
                let selection = downloads::Selection {
                    songs: folder
                        .into_os_string()
                        .into_string()
                        .map_err(|_| Error::Operation("Choose a UTF-8 path.".into()))?,
                    player,
                    player_label,
                };
                if automatic {
                    downloads::Request::Automatic(selection)
                } else {
                    downloads::Request::New(selection)
                }
            }
        };
        let options = downloads::Options {
            request,
            api: self.online.api.clone(),
        };
        let mirrors = self
            .download_mirrors()
            .map_err(|e| Error::Operation(e.into()))?;
        self.calculations.stop_and_wait();
        self.downloads.running.store(true, Ordering::Release);
        self.downloads.pause.store(false, Ordering::Release);
        let outcome = downloads::run(&self.path, options, self.downloads.clone(), mirrors);
        downloads::finish(&self.downloads, outcome.clone());
        self.restart_calculator()?;
        Ok(outcome?)
    }
}

/// An authorized recovery choice. Selection arguments are the destination,
/// optional player filter and optional display label.
pub enum Recovery {
    /// Start a new batch from a confirmed selection.
    Selected(PathBuf, Option<String>, Option<String>),
    /// Consider only new missing items after an opted-in scan.
    Automatic(PathBuf, Option<String>, Option<String>),
    /// Continue the previously authorized batch in its recorded directory.
    Resume,
}
