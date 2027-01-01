//! Headless services for Score Explorer. See THIRD_PARTY_NOTICES.md for provenance.
//! The only writable library is a dedicated Toolbox profile.
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod archive;
mod osz;
pub use osz::write_osz;
mod game_import;
pub mod storyboard;
pub mod tablet;
pub mod tournament;
pub use game_import::{ImportGrant, PreparedPlay, PublicRecording, install_stable};
mod audio;
pub use audio::{MAX_TRACK_BYTES, is_track};
pub mod catalog;
pub mod collection_copies;
mod collections;
mod music;
pub use collections::CollectionInfo;
pub use music::{MusicReport, Song, SongPage, SongQuery};
mod calculators;
pub use calculators::{PlayRating, play_rating};
mod difficulty;
pub use difficulty::PlayedDifficulty;
pub use library::MapStats;
mod downloads;
pub use downloads::collection::{CollectionDownload, DownloadEntry};
pub use downloads::mirrors::{MirrorChange, MirrorProbe, MirrorState, beatmap_mirrors};
pub use downloads::pool_chart;
mod lazer;
mod library;
mod links;
pub mod mapping;
mod maps;
pub mod mapsets;
mod online_replays;
pub use online_replays::{ReplayDestination, ReplayDownloadError, replay_from_link};
mod player_flags;
mod player_profiles;
pub use player_flags::{FlagAction, FlagTarget, PlayerFlag, player_flag};
mod players;
mod readings;
mod recovery;
mod replay_actions;
mod replays;
mod scan;
pub use scan::BeatmapRefresh;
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
pub use replays::{
    LocalReplays, Recording, RecordingCopy, RecordingInventory, RecordingListEdit, RecordingLists,
    RecordingScan, ReplayAttempt, ReplayComparison, ReplayModFilter, ReplayNameLink, ReplayOrder,
    ReplayPlayer, ReplayScope, ReplaySearchPage, ReplaySort,
};
pub use services::{Recovery, Service};
