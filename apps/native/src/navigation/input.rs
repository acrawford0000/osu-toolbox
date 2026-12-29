//! Filter once before focused controls can consume arrows or seek a replay.
use crate::{ScoreExplorerState, Toolbox};
use slint::{
    ComponentHandle,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            event::{ElementState, MouseButton, WindowEvent},
            keyboard::{Key, ModifiersState, NamedKey},
        },
    },
};

pub(super) fn connect(ui: &Toolbox) {
    let weak = ui.as_weak();
    let mut modifiers = ModifiersState::empty();
    ui.window().on_winit_window_event(move |_, event| {
        use EventResult::{PreventDefault, Propagate};
        let (direction, activate) = match event {
            WindowEvent::ModifiersChanged(m) => {
                modifiers = m.state();
                return Propagate;
            }
            WindowEvent::Focused(false) => {
                modifiers = ModifiersState::empty();
                return Propagate;
            }
            WindowEvent::MouseInput { button, state, .. } => (
                match button {
                    MouseButton::Back => -1,
                    MouseButton::Forward => 1,
                    _ => 0,
                },
                state.is_pressed(),
            ),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let dir = match event.logical_key {
                    Key::Named(NamedKey::ArrowLeft) if modifiers == ModifiersState::ALT => -1,
                    Key::Named(NamedKey::ArrowRight) if modifiers == ModifiersState::ALT => 1,
                    Key::Named(NamedKey::BrowserBack) => -1,
                    Key::Named(NamedKey::BrowserForward) => 1,
                    _ => 0,
                };
                (
                    dir,
                    event.state == ElementState::Pressed && !event.repeat && !is_synthetic,
                )
            }
            WindowEvent::Touch(t)
                if t.phase == slint::winit_030::winit::event::TouchPhase::Started =>
            {
                (0, true)
            }
            _ => return Propagate,
        };
        if activate && let Some(ui) = weak.upgrade() {
            if direction == 0 {
                ui.invoke_observe_page();
            } else {
                ui.global::<ScoreExplorerState>().invoke_traverse(direction);
            }
        }
        if direction == 0 {
            Propagate
        } else {
            PreventDefault
        }
    });
}
