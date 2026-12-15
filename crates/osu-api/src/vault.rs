//! A single versioned credential for the OS account. No profile paths or host IDs.
use crate::Error;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    path::Path,
};
use zeroize::{Zeroize, Zeroizing};

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    pub id: String,
    pub secret: String,
    pub enabled: bool,
}

impl Drop for Saved {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

impl Saved {
    pub fn validate(&self) -> Result<(), Error> {
        if self.id.len() > 20
            || !self.id.bytes().all(|b| b.is_ascii_digit())
            || !self.id.parse::<u64>().is_ok_and(|id| id > 0)
            || self.secret.is_empty()
            || self.secret.len() > 512
            || !self.secret.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::InvalidDetails);
        }
        Ok(())
    }

    // Don't keep a second long-lived copy of the client secret with the token.
    pub fn fingerprint(&self) -> [u8; 32] {
        Sha256::new()
            .chain_update(&self.id)
            .chain_update([0])
            .chain_update(&self.secret)
            .finalize()
            .into()
    }
}

pub(super) trait Vault: Send + Sync {
    fn lock_updates(&self) -> Result<Option<File>, Error>;
    fn read(&self) -> Result<Option<Vec<u8>>, Error>;
    fn write(&self, bytes: &[u8]) -> Result<(), Error>;
    fn remove(&self) -> Result<(), Error>;

    fn load(&self) -> Result<Option<Saved>, Error> {
        let Some(bytes) = self.read()?.map(Zeroizing::new) else {
            return Ok(None);
        };
        if bytes.len() > 2048 {
            return Err(Error::InvalidEntry);
        }
        let entry: Saved = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidEntry)?;
        entry.validate().map_err(|_| Error::InvalidEntry)?;
        Ok(Some(entry))
    }

    fn save(&self, entry: &Saved) -> Result<(), Error> {
        entry.validate()?;
        let bytes = Zeroizing::new(serde_json::to_vec(entry).map_err(|_| Error::InvalidDetails)?);
        self.write(&bytes)
    }
}

pub(super) struct Native;

// Serialize the read/modify/write step across independently installed hosts.
// Never put a client ID, preference or key into this zero-byte lock file.
// Release the OS lock by dropping the handle. Never unlink the file on exit.
fn update_lock(home: &Path) -> Result<File, Error> {
    let root = home.join("dev.acrawford.osu-toolbox");
    fs::create_dir_all(&root).map_err(|_| Error::Storage)?;
    let root = osu_media::directory(&root).ok_or(Error::Storage)?;
    let path = root.join("api-v1.lock");
    let file = match File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            osu_media::open_file(&path).map_err(|_| Error::Storage)?
        }
        Err(_) => return Err(Error::Storage),
    };
    if file.metadata().map_err(|_| Error::Storage)?.len() != 0 {
        return Err(Error::Storage);
    }
    file.try_lock().map_err(|error| match error {
        fs::TryLockError::WouldBlock => Error::Changed,
        fs::TryLockError::Error(_) => Error::Storage,
    })?;
    Ok(file)
}

// The provider's error might contain secret material. Keep only the distinction
// between a missing entry and a locked or unavailable store.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn entry() -> Result<keyring::Entry, Error> {
    keyring::Entry::new("dev.acrawford.osu-toolbox.api", "public-v1").map_err(|_| Error::Storage)
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
impl Vault for Native {
    fn lock_updates(&self) -> Result<Option<File>, Error> {
        update_lock(&dirs::data_local_dir().ok_or(Error::Storage)?).map(Some)
    }
    fn read(&self) -> Result<Option<Vec<u8>>, Error> {
        match entry()?.get_secret() {
            Ok(bytes) => Ok(Some(bytes)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(Error::Storage),
        }
    }
    fn write(&self, bytes: &[u8]) -> Result<(), Error> {
        entry()?.set_secret(bytes).map_err(|_| Error::Storage)
    }
    fn remove(&self) -> Result<(), Error> {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(Error::Storage),
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
impl Vault for Native {
    fn lock_updates(&self) -> Result<Option<File>, Error> {
        update_lock(&dirs::data_local_dir().ok_or(Error::Storage)?).map(Some)
    }
    fn read(&self) -> Result<Option<Vec<u8>>, Error> {
        Err(Error::Storage)
    }
    fn write(&self, _: &[u8]) -> Result<(), Error> {
        Err(Error::Storage)
    }
    fn remove(&self) -> Result<(), Error> {
        Err(Error::Storage)
    }
}

#[cfg(any(test, feature = "test-helpers"))]
#[derive(Default)]
pub(super) struct MockVault {
    pub entry: std::sync::Mutex<Option<Vec<u8>>>,
    pub locked: std::sync::atomic::AtomicBool,
    pub read_only: std::sync::atomic::AtomicBool,
}

#[cfg(any(test, feature = "test-helpers"))]
impl Vault for MockVault {
    fn lock_updates(&self) -> Result<Option<File>, Error> {
        Ok(None)
    }
    fn read(&self) -> Result<Option<Vec<u8>>, Error> {
        if self.locked.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Storage);
        }
        Ok(self.entry.lock().map_err(|_| Error::Storage)?.clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), Error> {
        if self.locked.load(std::sync::atomic::Ordering::Relaxed)
            || self.read_only.load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(Error::Storage);
        }
        *self.entry.lock().map_err(|_| Error::Storage)? = Some(bytes.into());
        Ok(())
    }

    fn remove(&self) -> Result<(), Error> {
        if self.locked.load(std::sync::atomic::Ordering::Relaxed)
            || self.read_only.load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(Error::Storage);
        }
        *self.entry.lock().map_err(|_| Error::Storage)? = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_writer_can_update_the_vault_and_no_data_reaches_the_lock() {
        let home = tempfile::tempdir().unwrap();
        let writer = update_lock(home.path()).unwrap();
        assert!(update_lock(home.path()).is_err());
        drop(writer);
        let writer = update_lock(home.path()).unwrap();
        assert_eq!(writer.metadata().unwrap().len(), 0);
        drop(writer);
        let path = home.path().join("dev.acrawford.osu-toolbox/api-v1.lock");
        fs::write(&path, b"foreign data").unwrap();
        assert!(update_lock(home.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"foreign data");
    }
}
