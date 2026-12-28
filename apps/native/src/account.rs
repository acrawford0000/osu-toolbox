//! Shared public osu! API settings for either native host.
//! Only explicit user actions may start a worker, including a vault status read.
#![forbid(unsafe_code)]

use osu_api::{Error, OsuApi, State};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};
use zeroize::Zeroizing;

// Keep the submit payload out of diagnostics, preferences and the UI snapshot.
pub(crate) enum Action {
    Status,
    Connect {
        id: String,
        secret: Zeroizing<String>,
    },
    Restore,
    Disconnect,
    Forget,
    Register,
}

impl Action {
    /// Take ownership on submit. The host must also clear its masked editor.
    pub(crate) fn connect(id: String, secret: String) -> Self {
        Self::Connect {
            id,
            secret: Zeroizing::new(secret),
        }
    }

    fn run(self) -> Update {
        let api = OsuApi::default();
        match self {
            Self::Status => Update::Session(api.status()),
            Self::Restore => Update::Session(api.restore()),
            Self::Disconnect => Update::Session(api.disconnect()),
            Self::Forget => Update::Session(api.forget()),
            Self::Register => Update::Browser(OsuApi::register()),
            Self::Connect { id, mut secret } => {
                // OsuApi immediately wraps the moved allocation in Zeroizing.
                match api.connect(&id, std::mem::take(&mut *secret)) {
                    Ok(state) => Update::Session(Ok(state)),
                    Err(error) => Update::ConnectFailed(error),
                }
            }
        }
    }
}

enum Update {
    Session(Result<State, Error>),
    ConnectFailed(Error),
    Browser(Result<(), Error>),
}

/// UI-thread owner shared across settings views. The snapshot is for display
/// only. API consumers must let OsuApi check the shared vault on every use.
#[derive(Default)]
pub(crate) struct Account {
    state: Option<State>,
    message: String,
    pending: Option<Receiver<Update>>,
}

impl Account {
    pub(crate) fn state(&self) -> Option<&State> {
        self.state.as_ref()
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Reject overlapping actions instead of queuing a credential or mutation.
    pub(crate) fn start(&mut self, action: Action) -> Result<(), &'static str> {
        if self.busy() {
            return Err("Wait for the current osu! API action to finish.");
        }
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("osu-api-settings".into())
            .spawn(move || {
                // A closed window no longer needs the redacted result.
                let _ = sender.send(action.run());
            })
            .map_err(|_| "Could not start the osu! API worker. Try again.")?;
        self.pending = Some(receiver);
        self.message.clear();
        Ok(())
    }

    /// Called by the host timer. Returns true once per completed action.
    pub(crate) fn poll(&mut self) -> bool {
        let Some(receiver) = &self.pending else {
            return false;
        };
        let result = receiver.try_recv();
        self.message = match result {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.state = None;
                "Could not confirm the osu! API action. Check connection status.".into()
            }
            Ok(Update::Session(Ok(state))) => {
                let message = state.message.clone();
                self.state = Some(state);
                message
            }
            Ok(Update::Session(Err(error))) => {
                // A failed disconnect/forget can still suspend this process.
                self.state = None;
                error.to_string()
            }
            Ok(Update::ConnectFailed(error)) => {
                // Failed replacements preserve the previous connection unless
                // another host changed it or the store cannot be trusted.
                if matches!(error, Error::Changed | Error::Storage | Error::InvalidEntry) {
                    self.state = None;
                }
                error.to_string()
            }
            Ok(Update::Browser(result)) => result.err().map(|e| e.to_string()).unwrap_or_default(),
        };
        self.pending = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Inject worker completions without ever constructing a native API handle.
    fn finish(account: &mut Account, update: Update) {
        let (sender, receiver) = mpsc::channel();
        account.pending = Some(receiver);
        assert!(sender.send(update).is_ok());
        assert!(account.poll());
        assert!(!account.busy());
        assert!(!account.poll());
    }

    #[test]
    fn idle_and_busy_do_not_start_an_action() {
        let mut account = Account::default();
        assert!(!account.poll());
        assert!(!account.busy());
        assert!(account.state().is_none());
        let (sender, receiver) = mpsc::channel();
        account.pending = Some(receiver);
        assert!(
            account
                .start(Action::connect(String::new(), String::new()))
                .is_err()
        );
        assert!(!account.poll());
        drop(sender);
        assert!(account.poll());
        assert!(!account.busy());
        assert!(!account.message().is_empty());
    }

    #[test]
    fn failed_replacement_preserves_session_but_unknown_storage_does_not() {
        let mut account = Account::default();
        finish(
            &mut account,
            Update::Session(Ok(State {
                connected: true,
                saved: true,
                enabled: true,
                ..State::default()
            })),
        );
        finish(&mut account, Update::ConnectFailed(Error::Rejected));
        assert!(account.state().is_some_and(|s| s.connected));
        assert_eq!(account.message(), Error::Rejected.to_string());
        finish(&mut account, Update::Session(Err(Error::Storage)));
        assert!(account.state().is_none());
        assert_eq!(account.message(), Error::Storage.to_string());
    }

    #[test]
    fn offline_enabled_disabled_and_forgotten_are_distinct() {
        let mut account = Account::default();
        finish(
            &mut account,
            Update::Session(Ok(State {
                enabled: true,
                saved: true,
                message: Error::Network.to_string(),
                ..State::default()
            })),
        );
        assert!(account.state().is_some_and(|s| s.enabled && !s.connected));
        assert_eq!(account.message(), Error::Network.to_string());
        finish(
            &mut account,
            Update::Session(Ok(State {
                saved: true,
                ..State::default()
            })),
        );
        assert!(account.state().is_some_and(|s| s.saved && !s.enabled));
        assert!(account.message().is_empty());
        finish(&mut account, Update::Session(Ok(State::default())));
        assert!(account.state().is_some_and(|s| !s.saved));
    }
}
