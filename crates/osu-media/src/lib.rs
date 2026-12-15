#![doc = include_str!("../README.md")]

mod files;
mod metadata;

pub use files::{directory, open_file, read_file, read_map, safe_file};
pub use metadata::{Metadata, parse, relative_asset};

/// Maximum .osu file size accepted by the original Score Explorer map index.
pub const MAX_MAP_BYTES: usize = 20_000_000;
