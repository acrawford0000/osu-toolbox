//! One API connection per library, protected by the current OS account.
use crate::{
    library,
    online_replays::{Credentials, Service},
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::path::Path;
use vault::{Native, Profile};
#[derive(Serialize, Deserialize)]
struct Saved {
    credentials: Credentials,
    auto_connect: bool,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub connected: bool,
    pub saved: bool,
    pub client_id: String,
    pub message: String,
}

fn load(path: &Path) -> Result<Option<Saved>, String> {
    read_saved(path, &library::db(path)?)
}
// The library records only the reconnect preference. In particular, a database
// copy cannot direct a lookup or deletion to another profile's keychain entry.
mod vault {
    use super::*;
    use rusqlite::Connection;
    use sha2::{Digest, Sha256};

    pub(super) const KEY: &str = "osu_api_connection_keyring_v1";
    const LOCKED: &str = "Could not access saved API details. Unlock secure storage and try again.";

    pub(super) trait Secrets {
        fn get(&self, account: &str) -> Result<Vec<u8>, ()>;
        fn put(&self, account: &str, bytes: &[u8]) -> Result<(), ()>;
        fn remove(&self, account: &str) -> Result<(), ()>;
    }

    pub(super) struct Native;

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    fn entry(account: &str) -> Result<keyring::Entry, ()> {
        keyring::Entry::new("dev.acrawford.osu-toolbox.score-explorer.api", account).map_err(|_| ())
    }

    // Never include an OS error in a response or log. Some providers attach
    // credential data to errors. The account label is a hash, never a client ID.
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    impl Secrets for Native {
        fn get(&self, account: &str) -> Result<Vec<u8>, ()> {
            entry(account)?.get_secret().map_err(|_| ())
        }

        fn put(&self, account: &str, bytes: &[u8]) -> Result<(), ()> {
            entry(account)?.set_secret(bytes).map_err(|_| ())
        }

        fn remove(&self, account: &str) -> Result<(), ()> {
            match entry(account)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err(()),
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    impl Secrets for Native {
        fn get(&self, _: &str) -> Result<Vec<u8>, ()> {
            Err(())
        }
        fn put(&self, _: &str, _: &[u8]) -> Result<(), ()> {
            Err(())
        }
        fn remove(&self, _: &str) -> Result<(), ()> {
            Err(())
        }
    }

    pub(super) struct Profile<'a, S> {
        pub path: &'a Path,
        pub secrets: &'a S,
    }

    impl<S: Secrets> Profile<'_, S> {
        fn account(&self) -> Result<String, String> {
            let path = self
                .path
                .canonicalize()
                .map_err(|_| "Could not identify the library")?;
            Ok(format!(
                "{:x}",
                Sha256::digest(path.as_os_str().as_encoded_bytes())
            ))
        }

        pub fn read(&self, db: &Connection) -> Result<Option<Saved>, String> {
            let mode: Option<String> = db
                .query_row("SELECT data FROM metadata WHERE key=?1", [KEY], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(|e| e.to_string())?;
            let auto_connect = match mode.as_deref() {
                None => return Ok(None),
                Some("auto") => true,
                Some("manual") => false,
                _ => return Err("Invalid saved connection. Forget it and connect again.".into()),
            };
            let mut bytes = self.secrets.get(&self.account()?).map_err(|_| LOCKED)?;
            let credentials = serde_json::from_slice(&bytes);
            bytes.fill(0);
            Ok(Some(Saved {
                credentials: credentials
                    .map_err(|_| "Invalid saved API details. Forget them and connect again.")?,
                auto_connect,
            }))
        }

        // Reserve the profile before writing the external secret. Leave a new
        // entry disconnected if the app exits before the last database write.
        pub fn save(&self, credentials: &Credentials, auto_connect: bool) -> Result<bool, String> {
            let db = library::db(self.path)?;
            let account = self.account()?;
            let added = db
                .execute(
                    "INSERT OR IGNORE INTO metadata(key,data) VALUES(?1,'manual')",
                    [KEY],
                )
                .map_err(|e| e.to_string())?
                != 0;
            if !added && !auto_connect {
                return Err("A connection is already saved here. It was left unchanged.".into());
            }
            let mut bytes = serde_json::to_vec(credentials).map_err(|_| "Invalid API details")?;
            let result = self.secrets.put(&account, &bytes);
            bytes.fill(0);
            if result.is_err() {
                if !added {
                    return Err("Could not replace your saved API details. Unlock secure storage and try again.".into());
                }
                db.execute("DELETE FROM metadata WHERE key=?1 AND data='manual'", [KEY])
                    .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            if auto_connect {
                db.execute("UPDATE metadata SET data='auto' WHERE key=?1", [KEY])
                    .map_err(
                        |_| "API details saved, but automatic reconnection could not be enabled.",
                    )?;
            }
            Ok(true)
        }

        pub fn stop(&self, service: &Service, forget: bool) -> Result<State, String> {
            // Disable future automatic access before requesting deletion. On a
            // locked store, the marker survives so Forget can be retried.
            let db = library::db(self.path)?;
            let has_entry = db
                .execute("UPDATE metadata SET data='manual' WHERE key=?1", [KEY])
                .map_err(|e| e.to_string())?
                != 0;
            service.disconnect();
            if !has_entry {
                return Ok(State::default());
            }
            if !forget {
                return Ok(match self.read(&db) {
                    Ok(Some(saved)) => State {
                        saved: true,
                        client_id: saved.credentials.client_id,
                        ..State::default()
                    },
                    Ok(None) => State::default(),
                    Err(message) => unavailable(&message),
                });
            }
            if self.secrets.remove(&self.account()?).is_err() {
                return Ok(unavailable(
                    "Disconnected. Could not forget saved details. Unlock secure storage and retry Forget saved connection.",
                ));
            }
            db.execute("DELETE FROM metadata WHERE key=?1", [KEY])
                .map_err(|e| e.to_string())?;
            Ok(State::default())
        }
    }
}

fn read_saved(path: &Path, db: &rusqlite::Connection) -> Result<Option<Saved>, String> {
    Profile {
        path,
        secrets: &Native,
    }
    .read(db)
}
pub fn connect(
    path: &Path,
    service: &Service,
    mut credentials: Credentials,
) -> Result<State, String> {
    credentials.client_id = credentials.client_id.trim().into();
    credentials.client_secret = credentials.client_secret.trim().into();
    if credentials.client_secret.is_empty() {
        credentials.client_secret = load(path)?
            .filter(|s| s.credentials.client_id == credentials.client_id)
            .map(|s| s.credentials.client_secret)
            .ok_or("Enter the client secret for this Client ID")?;
    }
    let mut state = State {
        connected: true,
        saved: true,
        client_id: credentials.client_id.clone(),
        message: String::new(),
    };
    service.connect_committing(credentials, |c| {
        {
            state.saved = Profile {
                path,
                secrets: &Native,
            }
            .save(c, true)?;
        }
        Ok(())
    })?;
    if !state.saved {
        state.message = "Secure storage is unavailable. Connected for this session only. Unlock secure storage and reconnect to save your details.".into();
    }
    Ok(state)
}
pub fn restore(path: &Path, service: &Service) -> Result<State, String> {
    let db = library::db(path)?;
    restore_saved(read_saved(path, &db), service)
}

fn unavailable(message: &str) -> State {
    State {
        saved: true,
        message: message.into(),
        ..State::default()
    }
}

fn restore_saved(
    result: Result<Option<Saved>, String>,
    service: &Service,
) -> Result<State, String> {
    let saved = match result {
        Ok(None) => return Ok(State::default()),
        Err(message) => return Ok(unavailable(&message)),
        Ok(Some(saved)) => saved,
    };
    let client_id = saved.credentials.client_id.clone();
    if !saved.auto_connect {
        return Ok(State {
            saved: true,
            client_id,
            ..State::default()
        });
    }
    match service.connect(saved.credentials) {
        Ok(()) => Ok(State {
            connected: true,
            saved: true,
            client_id,
            message: String::new(),
        }),
        Err(e) => Ok(State {
            saved: true,
            client_id,
            message: format!("Your saved API details are available. Could not reconnect: {e}"),
            ..State::default()
        }),
    }
}
pub fn disconnect(path: &Path, service: &Service) -> Result<State, String> {
    Profile {
        path,
        secrets: &Native,
    }
    .stop(service, false)
}

pub fn forget(path: &Path, service: &Service) -> Result<State, String> {
    Profile {
        path,
        secrets: &Native,
    }
    .stop(service, true)
}
pub fn open_registration() -> Result<(), String> {
    crate::links::open_registration()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
    };

    #[derive(Default)]
    struct FakeSecrets {
        locked: Cell<bool>,
        entries: RefCell<HashMap<String, Vec<u8>>>,
    }

    impl vault::Secrets for FakeSecrets {
        fn get(&self, account: &str) -> Result<Vec<u8>, ()> {
            if self.locked.get() {
                return Err(());
            }
            self.entries.borrow().get(account).cloned().ok_or(())
        }

        fn put(&self, account: &str, bytes: &[u8]) -> Result<(), ()> {
            if self.locked.get() {
                return Err(());
            }
            self.entries
                .borrow_mut()
                .insert(account.into(), bytes.to_vec());
            Ok(())
        }

        fn remove(&self, account: &str) -> Result<(), ()> {
            if self.locked.get() {
                return Err(());
            }
            self.entries.borrow_mut().remove(account);
            Ok(())
        }
    }

    fn fixture_credentials() -> Credentials {
        Credentials {
            client_id: "139728461".into(),
            client_secret: "fixture-secret".into(),
        }
    }

    #[test]
    fn locked_store_preserves_saved_data_and_blocks_reconnect_after_failed_forget() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("library.sqlite");
        let secrets = FakeSecrets::default();
        let profile = vault::Profile {
            path: &path,
            secrets: &secrets,
        };
        let service = Service::default();
        let db = library::db(&path).unwrap();
        secrets.locked.set(true);
        assert!(!profile.save(&fixture_credentials(), true).unwrap());
        assert!(profile.read(&db).unwrap().is_none());
        secrets.locked.set(false);
        assert!(profile.save(&fixture_credentials(), true).unwrap());
        assert!(profile.read(&db).unwrap().unwrap().auto_connect);
        secrets.locked.set(true);
        let state = restore_saved(profile.read(&db), &service).unwrap();
        assert!(state.saved && !state.connected && state.client_id.is_empty());
        assert!(!state.message.is_empty());
        let replacement = Credentials {
            client_secret: "other-secret".into(),
            ..fixture_credentials()
        };
        assert!(profile.save(&replacement, true).is_err());
        let state = profile.stop(&service, true).unwrap();
        assert!(state.saved && !state.connected && state.message.contains("retry"));
        secrets.locked.set(false);
        let saved = profile.read(&db).unwrap().unwrap();
        assert!(!saved.auto_connect);
        assert_eq!(saved.credentials.client_secret, "fixture-secret");
        assert!(!profile.stop(&service, true).unwrap().saved);
        assert!(secrets.entries.borrow().is_empty());
        assert!(profile.read(&db).unwrap().is_none());
    }

    fn roundtrip(secrets: &impl vault::Secrets) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("portable.sqlite");
        let other = root.path().join("native.sqlite");
        let profile = vault::Profile {
            path: &path,
            secrets,
        };
        let copy = vault::Profile {
            path: &other,
            secrets,
        };
        let service = Service::default();
        assert!(profile.save(&fixture_credentials(), true).unwrap());
        let db = library::db(&path).unwrap();
        let marker: String = db
            .query_row(
                "SELECT data FROM metadata WHERE key=?1",
                [vault::KEY],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(marker, "auto");
        let saved = profile.read(&db).unwrap().unwrap();
        assert_eq!(saved.credentials.client_secret, "fixture-secret");
        assert!(saved.auto_connect);
        assert!(copy.save(&saved.credentials, false).unwrap());
        assert!(copy.save(&saved.credentials, false).is_err());
        let state = profile.stop(&service, false).unwrap();
        assert!(state.saved && !state.connected);
        assert!(
            !serde_json::to_string(&state)
                .unwrap()
                .contains("fixture-secret")
        );
        assert!(!profile.read(&db).unwrap().unwrap().auto_connect);
        assert!(!profile.stop(&service, true).unwrap().saved);
        assert!(profile.read(&db).unwrap().is_none());
        let copied = copy.read(&library::db(&other).unwrap()).unwrap().unwrap();
        assert_eq!(copied.credentials.client_secret, "fixture-secret");
        assert!(!copied.auto_connect);
        assert!(!copy.stop(&service, true).unwrap().saved);
    }

    #[test]
    fn external_credentials_are_scoped_to_one_library() {
        let secrets = FakeSecrets::default();
        roundtrip(&secrets);
        assert!(secrets.entries.borrow().is_empty());
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    #[ignore = "requires an isolated, unlocked disposable Keychain or Secret Service"]
    fn isolated_keyring_roundtrip() {
        roundtrip(&vault::Native);
    }
}
