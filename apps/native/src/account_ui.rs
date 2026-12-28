//! Explicit account actions shared by the native hosts.

use crate::{
    Toolbox,
    account::{Account, Action},
    bindings::Preferences,
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};

fn refresh(ui: &Toolbox, account: &Account) {
    let prefs = ui.global::<Preferences>();
    let state = account.state();
    prefs.set_api_known(state.is_some());
    prefs.set_api_saved(state.is_some_and(|s| s.saved));
    prefs.set_api_enabled(state.is_some_and(|s| s.enabled));
    prefs.set_api_connected(state.is_some_and(|s| s.connected));
    prefs.set_api_id(state.map_or("", |s| s.client_id.as_str()).into());
    prefs.set_api_message(account.message().into());
    prefs.set_api_busy(account.busy());
}

#[must_use]
pub(crate) fn connect(ui: &Toolbox) -> Timer {
    let account = Rc::new(RefCell::new(Account::default()));
    let start = {
        let account = Rc::clone(&account);
        let weak = ui.as_weak();
        move |action| {
            let Some(ui) = weak.upgrade() else { return };
            let mut account = account.borrow_mut();
            match account.start(action) {
                Ok(()) => refresh(&ui, &account),
                Err(message) => ui.global::<Preferences>().set_api_message(message.into()),
            }
        }
    };

    let prefs = ui.global::<Preferences>();
    let run = start.clone();
    prefs.on_api_status(move || run(Action::Status));
    let run = start.clone();
    prefs.on_api_restore(move || run(Action::Restore));
    let run = start.clone();
    prefs.on_api_disconnect(move || run(Action::Disconnect));
    let run = start.clone();
    prefs.on_api_forget(move || run(Action::Forget));
    let run = start.clone();
    prefs.on_api_register(move || run(Action::Register));
    prefs.on_api_connect(move |id, secret| {
        start(Action::connect(id.to_string(), secret.to_string()))
    });

    // This only polls the local receiver. Opening settings never reads the vault.
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
        let mut account = account.borrow_mut();
        if account.poll()
            && let Some(ui) = weak.upgrade()
        {
            refresh(&ui, &account);
        }
    });
    timer
}
