//! Bounded per-window navigation. Scores and artwork stay in their existing models.
use super::{ScoreExplorerState as State, Toolbox};
use slint::{ComponentHandle, ModelRc, SharedString};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub(crate) struct Screen {
    pub(crate) view: i32,
    pub(crate) detail: Option<(crate::ScoreExplorerRow, i32)>,
    mode: i32,
    source: i32,
    sample_player: i32,
    outcome: i32,
    client: i32,
    order: i32,
    page: i32,
    size: i32,
    metric: i32,
    retry_size: i32,
    matching: i32,
    reverse: bool,
    table: bool,
    yearly: bool,
    unique: bool,
    ss_goal: bool,
    filtered: bool,
    query: SharedString,
    period: SharedString,
    active_play: SharedString,
    scroll_y: f32,
    trend_y: f32,
    trend_selection: i32,
    map_list: bool,
    camera_x: f32,
    camera_y: f32,
    camera_zoom: f32,
    map_scroll: f32,
    trend_start: f32,
    trend_span: f32,
    trend_page: i32,
    trend_shown: bool,
    limits: ModelRc<SharedString>,
}

impl Screen {
    pub(crate) fn read(s: &State<'_>) -> Self {
        Self {
            view: s.get_view(),
            detail: s
                .get_details_open()
                .then(|| (s.get_detail_row(), s.get_detail_rank())),
            mode: s.get_mode(),
            source: s.get_source(),
            sample_player: s.get_sample_player(),
            outcome: s.get_outcome(),
            client: s.get_client(),
            order: s.get_order(),
            page: s.get_page(),
            size: s.get_size(),
            metric: s.get_metric(),
            retry_size: s.get_retry_size(),
            matching: s.get_matching(),
            reverse: s.get_reverse(),
            table: s.get_table(),
            yearly: s.get_yearly(),
            unique: s.get_unique(),
            ss_goal: s.get_ss_goal(),
            filtered: s.get_filtered(),
            query: s.get_query(),
            period: s.get_period(),
            active_play: s.get_active_play(),
            scroll_y: s.get_scroll_y(),
            trend_y: s.get_trend_y(),
            trend_selection: s.get_trend_selection(),
            map_list: s.get_map_list(),
            camera_x: s.get_camera_x(),
            camera_y: s.get_camera_y(),
            camera_zoom: s.get_camera_zoom(),
            map_scroll: s.get_map_scroll(),
            trend_start: s.get_trend_start(),
            trend_span: s.get_trend_span(),
            trend_page: s.get_trend_page(),
            trend_shown: s.get_trend_shown(),
            limits: s.get_limits(),
        }
    }
    pub(crate) fn restore(self, s: &State<'_>) {
        s.set_view(self.view);
        s.set_mode(self.mode);
        s.set_source(self.source);
        s.set_sample_player(self.sample_player);
        s.set_outcome(self.outcome);
        s.set_client(self.client);
        s.set_order(self.order);
        s.set_size(self.size);
        s.set_metric(self.metric);
        s.set_retry_size(self.retry_size);
        s.set_matching(self.matching);
        s.set_reverse(self.reverse);
        s.set_table(self.table);
        s.set_yearly(self.yearly);
        s.set_unique(self.unique);
        s.set_ss_goal(self.ss_goal);
        s.set_filtered(self.filtered);
        s.set_query(self.query);
        s.set_period(self.period);
        s.set_active_play(self.active_play);
        s.set_limits(self.limits);
        s.set_pending_y(self.scroll_y);
        s.set_pending_trend(self.trend_y);
        s.set_trend_selection(self.trend_selection);
        s.set_map_list(self.map_list);
        s.set_camera_x(self.camera_x);
        s.set_camera_y(self.camera_y);
        s.set_camera_zoom(self.camera_zoom);
        s.set_map_scroll(self.map_scroll);
        s.set_trend_start(self.trend_start);
        s.set_trend_span(self.trend_span);
        s.set_trend_page(self.trend_page);
        s.set_trend_shown(self.trend_shown);
        s.set_restoring(true);
        s.set_page(0);
        s.invoke_refresh(self.page);
    }
}

pub(crate) fn connect(ui: &Toolbox, last_map: Rc<RefCell<Option<Screen>>>) {
    let state = ui.global::<State>();
    let weak = ui.as_weak();
    state.on_checkpoint_page(move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_checkpoint();
        }
    });
    let weak = ui.as_weak();
    state.on_visit(move |view, period, outcome| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<State>();
        if !s.get_loaded() || s.get_busy() || s.get_searching() || s.get_search_pending() {
            return;
        }
        s.set_nearby(false);
        s.set_editing_filters(false);
        s.set_choosing(false);
        if view >= 0
            && view == s.get_view()
            && period == s.get_period()
            && outcome >= 0
            && outcome == s.get_outcome()
        {
            return;
        }
        if view == 4 && s.get_view() == 4 {
            return;
        }
        if s.get_view() == 4 {
            last_map.replace(Some(Screen::read(&s)));
        }
        let resume = if view == 4 {
            last_map.borrow().clone()
        } else {
            None
        };
        ui.invoke_checkpoint();
        if let Some(screen) = resume {
            screen.restore(&s);
            return;
        }
        s.set_active_play(Default::default());
        s.set_scroll_y(0.);
        s.set_trend_y(0.);
        s.set_restoring(false);
        if view < 0 {
            return;
        } // Saved search will supply the next filters.
        if view == 4 {
            // Score Map starts with its own player, ruleset and result filters.
            s.set_query(Default::default());
            s.set_mode(0);
            s.set_sample_player(0);
            s.set_source(0);
            s.set_client(0);
            s.set_outcome(0);
            s.set_limits(Default::default());
            s.set_filtered(false);
            s.set_matching(0);
            s.set_map_list(false);
            s.set_map_scroll(0.);
            s.set_camera_x(550.);
            s.set_camera_y(310.);
            s.set_camera_zoom(1.);
            s.set_reverse(false);
            s.set_order(1);
        }
        s.set_view(view);
        s.set_period(period);
        if outcome >= 0 {
            s.set_outcome(outcome);
        }
        s.invoke_refresh(0);
    });
}
