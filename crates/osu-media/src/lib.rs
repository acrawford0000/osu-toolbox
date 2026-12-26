#![doc = include_str!("../README.md")]

mod files;
mod metadata;

pub use files::{
    database_size, directory, matches_directory, missing_indexed_file, observe_file, open_file,
    pinned_directory, read_file, read_indexed_map, read_map, safe_file, selected_directory,
};
pub use metadata::{Metadata, parse, relative_asset};

/// Maximum .osu file size accepted by the original Score Explorer map index.
pub const MAX_MAP_BYTES: usize = 20_000_000;
