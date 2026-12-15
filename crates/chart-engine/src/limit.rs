//! Limit concurrent body buffers and decoders even when active modes churn.
use super::Error;
use std::sync::{Condvar, Mutex};

// Each response can reach 32 MiB before decoding up to 100k observations.
const MAX_RUNNING: usize = 2;

#[derive(Default)]
pub(super) struct Workers {
    active: Mutex<usize>,
    available: Condvar,
}

impl Workers {
    pub fn enter(&self) -> Result<Permit<'_>, Error> {
        let active = self.active.lock().map_err(|_| Error::Unavailable)?;
        let mut active = self
            .available
            .wait_while(active, |n| *n >= MAX_RUNNING)
            .map_err(|_| Error::Unavailable)?;
        *active += 1;
        Ok(Permit(self))
    }
}

pub(super) struct Permit<'a>(&'a Workers);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.0.active.lock() {
            *active -= 1;
        }
        self.0.available.notify_one();
    }
}
