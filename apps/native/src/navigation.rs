//! One chronological, bounded trail per native window. No persisted paths or media.
mod input;
mod pages;
use crate::{
    ScoreExplorerState as Scores, Toolbox,
    score_explorer::history::{self, Screen},
};
use pages::{Content, Page};
use slint::ComponentHandle;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

#[derive(Default)]
struct Trail {
    current: Option<Page>,
    back: VecDeque<Page>,
    forward: VecDeque<Page>,
}

fn push(stack: &mut VecDeque<Page>, entry: Page) {
    if stack.len() == 64 {
        stack.pop_front();
    }
    stack.push_back(entry);
}

impl Trail {
    fn update(&self, ui: &Toolbox) {
        let s = ui.global::<Scores>();
        s.set_can_back(!self.back.is_empty());
        s.set_can_forward(!self.forward.is_empty());
    }
    // Observe before controls mutate their models and again when the destination
    // changes. Edits and scrolling update the entry without growing the stack.
    fn observe(&mut self, ui: &Toolbox) {
        // A worker restores the list and its offset in a single reply. Do not
        // record the transient old offset as a new destination on the way.
        if self.current.is_none() && !ui.get_settings_open() && pages::blocked(ui) {
            return;
        }
        let next = Page::read(ui);
        if let Some(previous) = self.current.replace(next)
            && previous.key != ui.get_page_key()
        {
            push(&mut self.back, previous);
            self.forward.clear();
            self.update(ui);
        }
    }
    fn checkpoint(&mut self, ui: &Toolbox) {
        self.observe(ui);
        if let Some(entry) = self.current.take() {
            push(&mut self.back, entry);
        }
        self.forward.clear();
        self.update(ui);
    }
    fn step(&mut self, ui: &Toolbox, dir: i32) -> Option<Page> {
        self.observe(ui);
        let s = ui.global::<Scores>();
        if ui.get_route() == "score-explorer" && !ui.get_settings_open() && s.get_details_open() {
            if dir < 0 {
                push(&mut self.forward, Page::read(ui));
                self.update(ui);
                s.set_dismiss(s.get_dismiss().wrapping_add(1));
            }
            return None;
        }
        if dir == -2 {
            let index = self
                .back
                .iter()
                .rposition(|p| matches!(&p.content,Content::Scores(screen) if screen.view==0))?;
            let skipped = self.back.split_off(index + 1);
            push(&mut self.forward, Page::read(ui));
            for page in skipped.into_iter().rev() {
                push(&mut self.forward, page);
            }
            self.current = None;
            return self.back.pop_back();
        }
        let (from, to) = if dir > 0 {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        let target = from.pop_back()?;
        if !matches!(&target.content,Content::Scores(screen) if screen.detail.is_some()) {
            push(to, Page::read(ui));
        }
        // Let the restored page settle (including asynchronous library requests)
        // before sampling it. Restoring must never branch the trail.
        self.current = None;
        Some(target)
    }
}

pub(super) fn connect(ui: &Toolbox) {
    let trail = Rc::new(RefCell::new(Trail::default()));
    let map = Rc::new(RefCell::new(None));
    history::connect(ui, map.clone());
    let s = ui.global::<Scores>();
    let weak = ui.as_weak();
    let h = trail.clone();
    ui.on_observe_page(move || {
        if let Some(ui) = weak.upgrade() {
            h.borrow_mut().observe(&ui)
        }
    });
    let weak = ui.as_weak();
    let h = trail.clone();
    ui.on_checkpoint(move || {
        if let Some(ui) = weak.upgrade() {
            h.borrow_mut().checkpoint(&ui)
        }
    });
    let weak = ui.as_weak();
    let h = trail.clone();
    let last = map.clone();
    s.on_clear_history(move || {
        if let Some(ui) = weak.upgrade() {
            let s = ui.global::<Scores>();
            last.take();
            let mut h = h.borrow_mut();
            h.current = None;
            h.back.retain(|p| p.route != "score-explorer");
            h.forward.clear();
            h.update(&ui);
            s.set_active_play(Default::default());
            s.set_restoring(false);
            s.set_scroll_y(0.);
            s.set_trend_y(0.);
        }
    });
    let weak = ui.as_weak();
    let h = trail.clone();
    s.on_detail_branch(move || {
        if let Some(ui) = weak.upgrade() {
            let mut h = h.borrow_mut();
            h.forward.clear();
            h.update(&ui);
        }
    });
    let weak = ui.as_weak();
    s.on_traverse(move |dir| {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_history_blocked() {
            return;
        }
        if ui.get_drawer() {
            ui.set_drawer(false);
            ui.invoke_focus_page();
            return;
        }
        if !ui.get_settings_open() && pages::blocked(&ui) {
            return;
        }
        let scores = ui.global::<Scores>();
        if ui.get_route() == "score-explorer" && scores.get_view() == 4 {
            map.replace(Some(Screen::read(&scores)));
        }
        let target = trail.borrow_mut().step(&ui, dir);
        trail.borrow().update(&ui);
        if let Some(page) = target {
            page.restore(&ui);
        } else if dir == -2 {
            scores.invoke_visit(0, Default::default(), -1);
        }
    });
    ui.invoke_observe_page();
    input::connect(ui);
}
