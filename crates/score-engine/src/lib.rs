//! Headless services for Score Explorer. See THIRD_PARTY_NOTICES.md for provenance.
//! The only writable library is a dedicated Toolbox profile.
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod audio;
pub mod catalog;
mod collections;
mod music;
pub use collections::CollectionInfo;
pub use music::{MusicReport, Song, SongPage, SongQuery};
mod calculators;
mod downloads;
mod lazer;
mod library;
mod links;
mod maps;
pub mod mapsets;
mod online_replays;
mod player_profiles;
mod players;
mod recovery;
mod replay_actions;
mod replays;
mod scan;
mod sources;

mod discovery;
pub use discovery::discover;
mod installations;
pub use installations::{FolderError, FolderRegistry};
mod profile;
pub mod ratings;
pub use profile::{
    Control, Error, HistoryChoice, HistoryStatus, Installation, Profile, Report, Scan,
};
pub use sources::GameSource;

mod services;
pub use osu_scores::{Calculator, Client};
pub use replay_actions::Destination;
pub use replays::LocalReplays;
pub use services::{Recovery, Service};
