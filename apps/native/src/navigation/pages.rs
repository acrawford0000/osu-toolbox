use super::Screen;
use crate::bindings::*;
use slint::{ComponentHandle, Model, SharedString};

pub(super) struct Page {
    pub key: SharedString,
    pub route: SharedString,
    return_route: SharedString,
    section: SharedString,
    settings: bool,
    pub content: Content,
}

// Actions capture only navigation parameters. Never retain a window, a full
// result set, authorization, or a command that makes changes to user data.
pub(super) enum Content {
    Scores(Box<Screen>),
    Restore(Box<dyn FnOnce(&Toolbox)>),
    Retained,
}

pub(super) fn blocked(ui: &Toolbox) -> bool {
    match ui.get_route().as_str() {
        "score-explorer" => {
            let s = ui.global::<ScoreExplorerState>();
            s.get_busy()
                || s.get_searching()
                || s.get_search_pending()
                || s.get_editing_filters()
                || s.get_export_open()
                || s.get_choosing()
        }
        "score-downloader" => {
            let s = ui.global::<ScoreDownloaderState>();
            s.get_running() || s.get_busy()
        }
        "replay-manager" => {
            let s = ui.global::<ReplayManagerState>();
            s.get_busy() || !s.get_editor().is_empty()
        }
        "beatmap-explorer" => ui.global::<BeatmapExplorerState>().get_busy(),
        "collection-manager" => ui.global::<CollectionManagerState>().get_busy(),
        "skin-studio" => ui.global::<SkinStudioState>().get_busy(),
        "replay-viewer" => {
            ui.global::<Player>().get_skin_picker() || ui.global::<Player>().get_loading()
        }
        "mapset-verifier" => ui.global::<MapsetVerifierState>().get_busy(),
        _ => false,
    }
}

impl Page {
    pub fn read(ui: &Toolbox) -> Self {
        let route = ui.get_route();
        let settings = ui.get_settings_open();
        let content = if settings {
            Content::Retained
        } else {
            snapshot(ui, route.as_str())
        };
        Self {
            key: ui.get_page_key(),
            route,
            return_route: ui.get_return_route(),
            section: ui.get_viewer_section(),
            settings,
            content,
        }
    }

    pub fn restore(self, ui: &Toolbox) {
        if self.route != ui.get_route() || self.settings || self.section != ui.get_viewer_section()
        {
            if self.settings
                || self.route != ui.get_route()
                || self.route != "replay-viewer"
                || !matches!(self.section.as_str(), "viewer" | "compare" | "inputs")
            {
                ui.global::<Player>().set_playing(false);
            }
            ui.global::<StudioState>().set_playing(false);
            ui.global::<Draft>().set_playing(false);
        }
        ui.set_route(self.route);
        ui.set_return_route(self.return_route);
        if ui.get_route() == "replay-viewer" && ui.get_return_route() == "collection-manager" {
            ui.global::<CollectionManagerState>()
                .set_resume_preview(true);
        }
        ui.set_viewer_section(self.section);
        ui.set_settings_open(self.settings);
        match self.content {
            Content::Retained => {}
            Content::Restore(f) => f(ui),
            Content::Scores(screen) => {
                let s = ui.global::<ScoreExplorerState>();
                s.set_nearby(false);
                if let Some((row, rank)) = screen.detail {
                    s.set_detail_rank(rank);
                    s.set_inspected(row.play_id.clone());
                    s.set_detail_row(row);
                    s.set_reopen(s.get_reopen().wrapping_add(1));
                    return;
                }
                s.set_editing_filters(false);
                s.set_choosing(false);
                screen.restore(&s);
            }
        }
        ui.invoke_focus_page();
    }
}

fn restore(f: impl FnOnce(&Toolbox) + 'static) -> Content {
    Content::Restore(Box::new(f))
}

fn snapshot(ui: &Toolbox, route: &str) -> Content {
    match route {
        "" => {
            let (query, selected, favorites, order) = (
                ui.get_home_query(),
                ui.get_home_selection(),
                ui.get_home_favorites(),
                ui.get_home_alphabetical(),
            );
            restore(move |ui| {
                ui.set_home_query(query);
                ui.set_home_favorites(favorites);
                ui.set_home_alphabetical(order);
                ui.set_home_selection(selected);
            })
        }
        "score-explorer" => {
            let s = ui.global::<ScoreExplorerState>();
            if s.get_nearby() {
                let (award, player, id, earned, radius, page) = (
                    s.get_award(),
                    s.get_award_player(),
                    s.get_award_id(),
                    s.get_earned(),
                    s.get_radius(),
                    s.get_nearby_page(),
                );
                return restore(move |ui| {
                    let s = ui.global::<ScoreExplorerState>();
                    // Re-enter through the validated medal handoff. If the player
                    // changed, stay on the medal with the normal recovery message.
                    ui.set_route("medal-browser".into());
                    ui.global::<MedalBrowserState>()
                        .invoke_open_nearby(award, player, id, earned);
                    if s.get_nearby() && (radius != s.get_radius() || page != 0) {
                        s.set_radius(radius);
                        s.invoke_find_nearby(page);
                    }
                });
            }
            if !s.get_loaded() {
                return Content::Retained;
            }
            Content::Scores(Box::new(Screen::read(&s)))
        }
        "chart" => {
            let s = ui.global::<ChartState>();
            let (chart, username) = (s.get_chart(), s.get_username());
            restore(move |ui| {
                let s = ui.global::<ChartState>();
                s.set_chart(chart);
                s.set_username(username);
            })
        }
        "playstyle-analyzer" => {
            let s = ui.global::<PlaystyleAnalyzerState>();
            let (offset, jump, recording, selected) = (
                s.get_offset(),
                s.get_jump_offset(),
                s.get_recording(),
                s.get_selected(),
            );
            let (page, mode, period) = (s.get_page(), s.get_mode(), s.get_period());
            restore(move |ui| {
                let s = ui.global::<PlaystyleAnalyzerState>();
                s.set_page(page);
                s.set_mode(mode);
                s.set_period(period);
                s.set_offset(offset);
                s.set_jump_offset(jump);
                s.set_recording(recording);
                s.set_selected(selected);
                s.invoke_run("navigate".into());
            })
        }
        "mapset-verifier" => {
            let s = ui.global::<MapsetVerifierState>();
            let (page, query) = (s.get_page(), s.get_query());
            restore(move |ui| {
                let s = ui.global::<MapsetVerifierState>();
                s.set_query(query);
                s.invoke_run("page".into(), page);
            })
        }
        "score-downloader" => {
            let s = ui.global::<ScoreDownloaderState>();
            let (category, offset, public) =
                (s.get_category(), s.get_offset(), s.get_online_offset());
            let (online, query, mode) = (s.get_online(), s.get_query(), s.get_mode());
            restore(move |ui| {
                let s = ui.global::<ScoreDownloaderState>();
                s.set_online(online);
                if online {
                    if public != s.get_online_offset() {
                        s.invoke_public_action("navigate".into(), public);
                    }
                } else if offset != s.get_offset()
                    || category != s.get_category()
                    || query != s.get_query()
                    || mode != s.get_mode()
                {
                    s.set_query(query);
                    s.set_mode(mode);
                    if s.get_category() != category {
                        s.invoke_action("category".into(), category);
                    }
                    s.invoke_action("navigate".into(), offset);
                }
            })
        }
        "skin-studio" => {
            let s = ui.global::<SkinStudioState>();
            let (library, filter) = (s.get_library(), s.get_filter());
            restore(move |ui| {
                let s = ui.global::<SkinStudioState>();
                s.set_library(library);
                s.set_filter(filter);
            })
        }
        "replay-viewer" => {
            let p = ui.global::<Player>();
            let criteria = (
                p.get_limits(),
                p.get_matching(),
                p.get_result(),
                p.get_mode(),
                p.get_order(),
            );
            let client = p.get_library_client();
            let (maps, reverse) = (p.get_include_maps(), p.get_reverse_sort());
            let selection = (
                p.get_collection_id(),
                p.get_collection_revision(),
                p.get_library_origin(),
            );
            let player = p.get_library_player();
            let names = p.get_library_players();
            let offsets = p.get_library_offsets();

            let (visible, kind, query, slot) = (
                p.get_library_visible(),
                p.get_library_kind(),
                p.get_library_query(),
                p.get_library_slot(),
            );
            restore(move |ui| {
                let p = ui.global::<Player>();
                if visible {
                    let unchanged = p.get_library_visible()
                        && p.get_library_client() == client
                        && p.get_collection_id() == selection.0
                        && p.get_collection_revision() == selection.1
                        && p.get_library_origin() == selection.2
                        && p.get_include_maps() == maps
                        && p.get_reverse_sort() == reverse
                        && p.get_library_slot() == slot
                        && p.get_library_player() == player
                        && p.get_library_players().row_data(player as usize)
                            == names.row_data(player as usize)
                        && p.get_library_kind() == kind
                        && p.get_library_query() == query
                        && p.get_library_offsets().iter().eq(offsets.iter())
                        && criteria.0.iter().eq(p.get_limits().iter())
                        && criteria.1 == p.get_matching()
                        && criteria.2 == p.get_result()
                        && criteria.3 == p.get_mode()
                        && criteria.4 == p.get_order();
                    p.set_library_visible(true);
                    p.set_library_kind(kind);
                    p.set_library_client(client);
                    p.set_include_maps(maps);
                    p.set_collection_id(selection.0);
                    p.set_collection_revision(selection.1);
                    p.set_library_origin(selection.2);
                    p.set_reverse_sort(reverse);
                    p.set_library_players(names);
                    p.set_library_player(player);
                    p.set_limits(criteria.0);
                    p.set_matching(criteria.1);
                    p.set_result(criteria.2);
                    p.set_mode(criteria.3);
                    p.set_order(criteria.4);
                    p.set_editing_filters(false);
                    p.set_library_query(query);
                    p.set_library_slot(slot);
                    if !unchanged {
                        p.set_library_offsets(offsets);
                        p.invoke_library(4, 0);
                    }
                } else if p.get_library_visible() {
                    p.invoke_library(3, 0);
                }
            })
        }
        "medal-browser" => medals(ui),
        "replay-manager" => recordings(ui),
        "beatmap-explorer" => maps(ui),
        "collection-manager" => {
            let s = ui.global::<CollectionManagerState>();
            let (mode, page, query) = (s.get_mode(), s.get_page_index(), s.get_query());
            let option = s.get_option();
            let (size, sort, reverse, missing) = (
                s.get_page_size(),
                s.get_sorting(),
                s.get_descending(),
                s.get_missing(),
            );
            restore(move |ui| {
                let s = ui.global::<CollectionManagerState>();
                if mode == s.get_mode()
                    && option == s.get_option()
                    && query == s.get_query()
                    && page == s.get_page_index()
                    && size == s.get_page_size()
                    && sort == s.get_sorting()
                    && reverse == s.get_descending()
                    && missing == s.get_missing()
                {
                    return;
                }
                let action = if mode == s.get_mode() {
                    "navigate-current"
                } else {
                    match mode.as_str() {
                        "edit" => "navigate-edit",
                        "game" => "navigate-game",
                        "catalog" => "navigate-catalog",
                        "history" => "navigate-history",
                        _ => return,
                    }
                };
                s.set_query(query);
                s.set_page_size(size);
                s.set_option(option);
                s.set_sorting(sort);
                s.set_descending(reverse);
                s.set_missing(missing);
                s.invoke_run(action.into(), page);
            })
        }
        _ => Content::Retained,
    }
}

fn medals(ui: &Toolbox) -> Content {
    let s = ui.global::<MedalBrowserState>();
    let (status, page, order, query, category, mode) = (
        s.get_status(),
        s.get_page(),
        s.get_order(),
        s.get_query(),
        s.get_category(),
        s.get_mode(),
    );
    let (gallery, option, y) = (s.get_gallery(), s.get_page_option(), s.get_history_y());
    let id = s.get_medal_ids().row_data(s.get_selected() as usize);
    restore(move |ui| {
        let s = ui.global::<MedalBrowserState>();
        s.set_status(status);
        s.set_query(query);
        s.set_category(category);
        s.set_mode(mode);
        s.set_order(order);
        s.set_gallery(gallery);
        s.set_page_option(option);
        s.invoke_filter();
        let ids = s.get_medal_ids();
        s.set_page(page.min(ids.row_count().saturating_sub(1) as i32 / s.get_size().max(1)));
        let index = id
            .and_then(|id| ids.iter().position(|i| i == id))
            .map_or(-1, |i| i as i32);
        if index < 0 {
            s.invoke_close_details();
        } else {
            s.set_selected(index);
        }
        s.set_pending_history_y(y);
        s.set_history_restore(s.get_history_restore().wrapping_add(1));
    })
}

fn recordings(ui: &Toolbox) -> Content {
    let s = ui.global::<ReplayManagerState>();
    let criteria = (
        s.get_limits(),
        s.get_matching(),
        s.get_result(),
        s.get_mode(),
        s.get_order(),
    );
    let (query, order, mode, origin, client, install) = (
        s.get_query(),
        s.get_order(),
        s.get_mode(),
        s.get_origin(),
        s.get_client(),
        s.get_installation(),
    );
    let (list, page, row, y) = (
        s.get_library(),
        s.get_page_index(),
        s.get_current(),
        s.get_history_y(),
    );
    let size = s.get_page_size();
    let label = s.get_list_names().row_data(list as usize);
    let file = s.get_files().row_data(row as usize);
    restore(move |ui| {
        let s = ui.global::<ReplayManagerState>();
        if !s.get_loaded() || s.get_busy() {
            return;
        }
        let changed = query != s.get_query()
            || order != s.get_order()
            || mode != s.get_mode()
            || origin != s.get_origin()
            || client != s.get_client()
            || install != s.get_installation()
            || !(criteria.0.iter().eq(s.get_limits().iter())
                && criteria.1 == s.get_matching()
                && criteria.2 == s.get_result()
                && criteria.3 == s.get_mode()
                && criteria.4 == s.get_order());
        s.set_query(query);
        s.set_order(order);
        s.set_mode(mode);
        s.set_origin(origin);
        s.set_client(client);
        s.set_installation(install);
        s.set_limits(criteria.0);
        s.set_matching(criteria.1);
        s.set_result(criteria.2);
        s.set_mode(criteria.3);
        s.set_order(criteria.4);
        s.set_editing_filters(false);
        let list = if s.get_list_names().row_data(list as usize) == label {
            list
        } else {
            0
        };
        if size != s.get_page_size() {
            s.invoke_resize(match size {
                24 => 1,
                48 => 2,
                _ => 0,
            });
        }
        if changed || s.get_library() != list {
            s.invoke_open_list(list);
        }
        if page != s.get_page_index() {
            s.invoke_page(page);
        }
        if row < 0 && s.get_current() >= 0 {
            s.invoke_inspect(-1);
        }
        if row != s.get_current() && file.is_some() && s.get_files().row_data(row as usize) == file
        {
            s.invoke_inspect(row);
        }
        s.set_pending_history_y(y);
        s.set_history_restore(s.get_history_restore().wrapping_add(1));
    })
}

fn maps(ui: &Toolbox) -> Content {
    let s = ui.global::<BeatmapExplorerState>();
    let (y, size) = (s.get_history_y(), s.get_page_size());
    let (list, inspect, collection, search, mode, source, tag, estimates, page, selected) = (
        s.get_list_view(),
        s.get_inspecting(),
        s.get_collection(),
        s.get_search(),
        s.get_mode(),
        s.get_source(),
        s.get_tag(),
        s.get_estimates(),
        s.get_page_index(),
        s.get_selected(),
    );
    restore(move |ui| {
        let s = ui.global::<BeatmapExplorerState>();
        s.set_list_view(list);
        s.set_inspecting(inspect);
        s.set_collection(collection);
        s.set_search(search);
        s.set_mode(mode);
        s.set_source(source);
        s.set_tag(tag);
        s.set_estimates(estimates);
        if s.get_linked() && !s.get_busy() {
            s.set_pending_history_y(y);
            s.set_page_size(size);
            s.set_selected(selected);
            s.invoke_run("restore".into(), page, 0., 0.);
        }
    })
}
