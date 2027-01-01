//! Bounded .osr and .osu input for local playback. No filesystem or game access.

pub mod wire;
pub use wire::{MAX_REPLAY_BYTES, Sections, sections};

#[cfg(feature = "playback")]
mod frames;
#[cfg(feature = "playback")]
mod health;
#[cfg(feature = "playback")]
pub use health::{HealthCurve, HealthInput, Kind as HealthKind, health_curve};
#[cfg(feature = "playback")]
mod map;
#[cfg(feature = "playback")]
pub mod mapping;
#[cfg(feature = "playback")]
mod performance;
#[cfg(feature = "playback")]
mod scoring;
#[cfg(feature = "playback")]
pub use performance::{DifficultySettings, Progress, difficulty_timeline, live_performance};
#[cfg(feature = "playback")]
pub use scoring::{ScoreInput, score_curve};
#[cfg(feature = "playback")]
mod replay;
#[cfg(feature = "playback")]
pub use map::{Beatmap, HitObject, TimingPoint, beatmap, beatmap_with_cancel};
#[cfg(feature = "playback")]
pub use replay::{Replay, decode, decode_with_cancel, fixed_rate};

/// Input failures safe to show without disclosing scores or filenames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Invalid binary layout or unsupported version.
    #[error("invalid or incomplete replay header")]
    Invalid,
    /// File, decompression or work budget exceeded.
    #[error("this file exceeds the replay viewer’s size or complexity limits")]
    Limit,
    /// An exact map revision cannot be identified.
    #[error("this replay has no valid beatmap checksum")]
    Checksum,
    /// Empty compressed section or no usable frames.
    #[error("this replay contains no recorded inputs")]
    Empty,
    /// Corrupt frame data.
    #[error("invalid or incomplete replay frames")]
    Frames,
    /// Corrupt lazer metadata.
    #[error("invalid or incomplete lazer replay details")]
    Extension,
    /// Invalid difficulty data.
    #[error("invalid or incomplete beatmap")]
    Beatmap,
    /// The caller cancelled a superseded request.
    #[error("replay loading was cancelled")]
    Cancelled,
}
