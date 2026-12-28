//! Shared replay engine for the native desktop host and measurement tools.
#![forbid(unsafe_code)]
/// CPU and GPU measurement entry points.
pub mod probe;
/// Shared chart, skins, CPU renderer and native GPU textures.
pub use replay_renderer as replay_native;
