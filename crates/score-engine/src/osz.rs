//! Shared stored-ZIP encoder. Callers authorize the output and select the map assets.
use crate::downloads;
use std::{
    collections::BTreeSet,
    io::{self, Seek, Write},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

/// Write an .osz directly to a fresh, empty, seekable destination.
///
/// Supply validated, bounded members in archive order with slash-separated relative
/// names. The encoder borrows the input and returns the finalized writer. For file
/// exports use a private staging file, discard it on error and publish it only after
/// all destination checks pass. The caller owns syncing and publication.
///
/// # Errors
/// Returns an error for a nonempty destination, invalid or colliding names,
/// missing difficulty, or failed write, seek, flush or ZIP finalization.
///
/// # Examples
/// ```
/// # fn main() -> std::io::Result<()> {
/// let map = b"osu file format v14\n[Metadata]\nTitle:Example\n";
/// let output = score_engine::write_osz(tempfile::tempfile()?, [("map.osu", map.as_slice())])?;
/// assert!(output.metadata()?.len() > map.len() as u64);
/// # Ok(()) }
/// ```
pub fn write_osz<'a, W: Write + Seek>(
    output: W,
    members: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> io::Result<W> {
    let mut archive = Encoder::new(output)?;
    for (name, data) in members {
        archive.start(name)?.write_all(data)?;
    }
    archive.finish()
}

// Incremental form for grouped sets and downloads where the next member is
// discovered while reading. A failed encoder is always dropped with its staging file.
pub(crate) struct Encoder<W: Write + Seek> {
    zip: ZipWriter<W>,
    names: BTreeSet<String>,
    has_chart: bool,
}

impl<W: Write + Seek> Encoder<W> {
    pub(crate) fn new(mut output: W) -> io::Result<Self> {
        if output.seek(io::SeekFrom::End(0))? != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "nonempty .osz destination",
            ));
        }
        Ok(Self {
            zip: ZipWriter::new(output),
            names: BTreeSet::new(),
            has_chart: false,
        })
    }

    pub(crate) fn start(&mut self, name: &str) -> io::Result<&mut impl Write> {
        // A file cannot double as a directory, even across sibling difficulties.
        // Store only complete names, so deep paths cannot multiply memory use.
        let key = name.to_lowercase();
        let prefix = format!("{key}/");
        if name.contains(['\\', '"'])
            || name.trim() != name
            || name.split('/').any(|part| part.is_empty() || part == ".")
            || downloads::asset(name).is_err()
            || key
                .match_indices('/')
                .any(|(i, _)| self.names.contains(&key[..i]))
            || self
                .names
                .range(prefix.clone()..)
                .next()
                .is_some_and(|entry| entry.starts_with(&prefix))
            || !self.names.insert(key)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsafe or duplicate .osz member",
            ));
        }
        self.has_chart |= name.to_ascii_lowercase().ends_with(".osu");
        self.zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        Ok(&mut self.zip)
    }

    pub(crate) fn finish(self) -> io::Result<W> {
        if !self.has_chart {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "missing .osu difficulty",
            ));
        }
        let mut output = self.zip.finish()?;
        output.flush()?;
        Ok(output)
    }
}
