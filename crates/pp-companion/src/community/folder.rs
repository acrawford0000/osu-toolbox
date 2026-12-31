use super::{Entry, HashMap, Package, Provider, Result, Serialize, entries};
use same_file::Handle;
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

const RECEIPT: &str = ".toolbox-overlay.json";
const CHANGED: &str = "This folder is unavailable or changed. Choose the companion folder again.";
const EXISTS: &str =
    "That overlay folder already exists. Archive your copy or choose another destination.";
const PARTIAL: &str = "Copy interrupted. Inspect the new overlay directory before trying again.";

/// Filesystem state observed under a picker grant. No paths are included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// No existing copy.
    Available,
    /// The provider ships its own original. A separate Toolbox copy can coexist.
    Bundled,
    /// A Toolbox copy exists, possibly with user modifications.
    Downloaded,
    /// Name reserved by another folder, a partial copy or an unsafe path.
    Conflict,
}

/// An open handle pins the identity of a directory selected in a native picker.
pub struct Destination {
    path: PathBuf,
    handle: Handle,
}
impl Destination {
    /// Grant a regular local folder for this session.
    ///
    /// # Errors
    /// Rejects inaccessible folders, links and non-directories.
    pub fn new(path: PathBuf) -> Result<Self> {
        if !osu_media::pinned_directory(&path) {
            return Err(CHANGED);
        }
        let handle = Handle::from_path(&path).map_err(|_| CHANGED)?;
        Ok(Self { path, handle })
    }
    /// Recheck the grant before any access.
    ///
    /// # Errors
    /// The folder was moved, redirected or replaced.
    pub fn path(&self) -> Result<&Path> {
        if !osu_media::pinned_directory(&self.path)
            || Handle::from_path(&self.path).map_err(|_| CHANGED)? != self.handle
        {
            return Err(CHANGED);
        }
        Ok(&self.path)
    }
    fn status_at(root: &Path, entry: &Entry) -> Status {
        let dir = root.join(entry.folder());
        match dir.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                if entry.provider == Provider::Stream
                    && osu_media::safe_file(root, &root.join(&entry.folder).join("index.html"))
                        .is_some()
                {
                    Status::Bundled
                } else {
                    Status::Available
                }
            }
            Ok(_)
                if osu_media::pinned_directory(&dir)
                    && osu_media::safe_file(&dir, &dir.join("index.html")).is_some() =>
            {
                let receipt = osu_media::safe_file(&dir, &dir.join(RECEIPT))
                    .and_then(|p| osu_media::read_file(&p, 1024).ok());
                if receipt.as_deref() == Some(entry.receipt().as_slice()) {
                    Status::Downloaded
                } else {
                    Status::Conflict
                }
            }
            _ => Status::Conflict,
        }
    }
    /// Reconcile catalog items in the selected folder without reading arbitrary copies.
    ///
    /// # Errors
    /// The folder or embedded catalog is unavailable.
    pub fn scan(&self, provider: Provider) -> Result<HashMap<String, Status>> {
        let root = self.path()?;
        Ok(entries(provider)?
            .into_iter()
            .map(|e| {
                let status = Self::status_at(root, &e);
                (e.id, status)
            })
            .collect())
    }
    /// Refuse to replace a matching or unrelated folder.
    ///
    /// # Errors
    /// The grant changed or a conflicting copy exists.
    pub fn available(&self, entry: &Entry) -> Result<()> {
        match Self::status_at(self.path()?, entry) {
            Status::Available | Status::Bundled => Ok(()),
            _ => Err(EXISTS),
        }
    }
    /// Locate the downloaded copy or an existing provider folder for inspection.
    ///
    /// # Errors
    /// The folder is absent, unsafe or changed.
    pub fn inspect(&self, entry: &Entry) -> Result<PathBuf> {
        let root = self.path()?;
        let path = if Self::status_at(root, entry) == Status::Bundled {
            root.join(&entry.folder)
        } else {
            root.join(entry.folder())
        };
        if !osu_media::pinned_directory(&path) {
            return Err(CHANGED);
        }
        Ok(path)
    }
    /// Move a whole confirmed copy, including edits, to a new directory on the
    /// same volume outside the library. There is no recursive deletion fallback.
    ///
    /// # Errors
    /// Rejects foreign copies, nested destinations and failed moves.
    pub fn archive(
        &self,
        entry: &Entry,
        confirmed: &Destination,
        archive: &Destination,
    ) -> Result<()> {
        let root = self.path()?;
        let target = archive.path()?;
        if confirmed.path()? != root.join(entry.folder())
            || Self::status_at(root, entry) != Status::Downloaded
        {
            return Err("Only a downloaded Toolbox copy can be archived.");
        }
        if target
            .ancestors()
            .any(|p| same_file::is_same_file(p, root).unwrap_or(true))
        {
            return Err("Choose an archive folder outside the companion library.");
        }
        let home = tempfile::Builder::new()
            .prefix("Toolbox-archive-")
            .tempdir_in(target)
            .map_err(|_| CHANGED)?
            .keep();
        let archive_dir = Self::new(home)?;
        let source = self.inspect(entry)?;
        if Self::status_at(self.path()?, entry) != Status::Downloaded {
            return Err(CHANGED);
        }
        let dest = archive_dir.path()?.join(entry.folder());
        if !matches!(dest.symlink_metadata(),Err(e) if e.kind()==ErrorKind::NotFound) {
            return Err(EXISTS);
        }
        if confirmed.path()? != source || !archive_dir.path()?.starts_with(archive.path()?) {
            return Err(CHANGED);
        }
        fs::rename(source,dest).map_err(|_| {
            "Could not move this copy. Close it in the companion and choose a folder on the same drive."
        })
    }
}
impl Entry {
    fn receipt(&self) -> Vec<u8> {
        serde_json::json!({"providerId":self.id,"tree":self.tree,"version":1})
            .to_string()
            .into_bytes()
    }
}
impl Package {
    /// Publish only to a newly created directory, after the complete download.
    ///
    /// # Errors
    /// Never overwrites another file. An interrupted copy lacks the final receipt.
    pub fn publish(mut self, folder: &Destination) -> Result<()> {
        folder.available(&self.entry)?;
        let dest = folder.path()?.join(self.entry.folder());
        fs::create_dir(&dest).map_err(|_| EXISTS)?;
        let root = Destination::new(dest)?;
        // Publish entry points last. Don't activate a partial overlay in the provider.
        self.files.sort_by_key(|(name, _)| match name.as_str() {
            "metadata.txt" => 3,
            "index.html" => 2,
            s if s.ends_with("/index.html") => 1,
            _ => 0,
        });
        self.files.push((RECEIPT.into(), self.entry.receipt()));
        for (name, bytes) in self.files {
            let mut dir = root.path()?.to_owned();
            let mut parts = name.split('/').peekable();
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|_| PARTIAL)?;
                    file.write_all(&bytes)
                        .and_then(|()| file.as_file().sync_all())
                        .map_err(|_| PARTIAL)?;
                    root.path()?;
                    if !osu_media::pinned_directory(&dir) {
                        return Err(PARTIAL);
                    }
                    file.persist_noclobber(dir.join(part))
                        .map_err(|_| PARTIAL)?;
                } else {
                    dir.push(part);
                    if let Err(e) = fs::create_dir(&dir)
                        && e.kind() != ErrorKind::AlreadyExists
                    {
                        return Err(PARTIAL);
                    }
                    if !osu_media::pinned_directory(&dir) {
                        return Err(PARTIAL);
                    }
                }
            }
        }
        Ok(())
    }
}
