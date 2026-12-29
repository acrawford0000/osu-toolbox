//! Layout and painting stay on the existing score worker. Only the selected
//! row and a bounded frame cross into the UI, even with a large library.
use super::{
    atlas::{Atlas, Camera},
    *,
};
use crate::bindings::MapLabel;

pub(super) struct Request {
    ticket: usize,
    width: u32,
    height: u32,
    gesture: (i32, f32, f32, f32),
    query: Option<Query>,
    selected: String,
    camera: Camera,
}

pub(super) struct Scene {
    imported: bool,
    sample: History,
    atlas: Atlas,
    selected: Option<usize>,
    groups: Vec<(usize, usize)>,
}

pub(super) fn connect(ui: &Toolbox, tx: mpsc::SyncSender<Job>, revision: Arc<AtomicUsize>) {
    let s = ui.global::<ScoreExplorerState>();
    let weak = ui.as_weak();
    s.on_map_action(move |kind, x, y, factor| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ScoreExplorerState>();
        if kind == 0 {
            s.set_map_width(x);
            s.set_map_height(y);
        }
        if s.get_view() != 4 || s.get_map_list() || s.get_busy() {
            return;
        }
        if kind >= 0 && (s.get_searching() || s.get_map_pending()) {
            // Collapse rapid pointer events while a frame is being painted.
            if kind == 2 && s.get_next_action() == 2 {
                s.set_next_x(s.get_next_x() + x);
                s.set_next_y(s.get_next_y() + y);
            } else {
                s.set_next_action(kind);
                s.set_next_x(x);
                s.set_next_y(y);
                s.set_next_factor(if kind == 3 && s.get_next_factor() > 0. {
                    (s.get_next_factor() * factor).clamp(0.05, 20.)
                } else {
                    factor
                });
            }
            return;
        }
        let ticket = revision.fetch_add(1, Ordering::Relaxed) + 1;
        let request = Request {
            ticket,
            width: s.get_map_width().clamp(1., 2560.) as u32,
            height: s.get_map_height().clamp(1., 1440.) as u32,
            gesture: (kind, x, y, factor),
            query: (kind < 0).then(|| Query::current(&ui)),
            selected: s.get_active_play().to_string(),
            camera: Camera {
                x: s.get_camera_x(),
                y: s.get_camera_y(),
                zoom: s.get_camera_zoom(),
            },
        };
        s.set_next_action(-1);
        s.set_next_factor(0.);
        s.set_map_pending(true);
        if tx.try_send(Job::Map(Box::new(request))).is_err() {
            s.set_map_pending(false);
            s.set_searching(false);
            s.set_restoring(false);
            s.set_error("Score map busy. Retry the search.".into());
        }
    });
}

impl Request {
    pub(super) fn run(
        self,
        ui: &slint::Weak<Toolbox>,
        history: &History,
        players: &[String],
        cache: &mut Option<Scene>,
        revision: &Arc<AtomicUsize>,
    ) {
        let ticket = self.ticket;
        if revision.load(Ordering::Relaxed) != ticket {
            return;
        }
        if let Some(q) = &self.query
            && cache
                .as_ref()
                .is_none_or(|scene| scene.imported != q.imported)
        {
            let sample = if q.imported {
                Vec::new()
            } else {
                preview().unwrap_or_default()
            };
            let atlas = Atlas::new(if q.imported { history } else { &sample });
            *cache = Some(Scene {
                imported: q.imported,
                sample,
                atlas,
                selected: None,
                groups: Vec::new(),
            });
        }
        let Some(scene) = cache.as_mut() else { return };
        let plays = if scene.imported {
            history
        } else {
            &scene.sample
        };
        let a = &mut scene.atlas;
        if let Some(q) = &self.query {
            let hits = q.all(plays, players);
            let index: HashMap<_, _> = plays
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id.as_str(), i))
                .collect();
            let matches: Vec<_> = hits
                .iter()
                .filter_map(|p| index.get(p.id.as_str()).copied())
                .collect();
            a.filter(&matches);
            a.set_camera(self.camera);
            scene.selected = matches
                .iter()
                .copied()
                .find(|&i| plays[i].id == self.selected)
                .or_else(|| matches.first().copied());
            scene.groups = (0..4)
                .filter_map(|mode| {
                    let mut group = matches.iter().copied().filter(|&i| plays[i].mode == mode);
                    group.next().map(|i| (i, 1 + group.count()))
                })
                .collect();
        }
        let (kind, x, y, factor) = self.gesture;
        match kind {
            1 => {
                if let Some(i) = a.hit(x, y) {
                    scene.selected = Some(i)
                }
            }
            2 => a.pan(x, y),
            3 => a.zoom(factor, x, y),
            4 => a.reset(),
            5 => {
                if let Some(i) = a.neighbor(scene.selected, x as i32, y as i32) {
                    scene.selected = Some(i);
                    if a.position(i).is_none() {
                        a.focus(i, a.zoom_level());
                    }
                }
            }
            6 => {
                if let Some(&(i, _)) = scene.groups.get(x as usize) {
                    scene.selected = Some(i);
                    a.focus(i, 3.);
                }
            }
            _ => {}
        }
        if revision.load(Ordering::Relaxed) != ticket {
            return;
        }
        let frame = a.render(self.width, self.height, scene.selected);
        let camera = a.camera();
        let labels = a.labels();
        let total = a.count() as i32;
        let position = scene
            .selected
            .and_then(|i| a.position(i))
            .unwrap_or((-1., -1.));
        let selected = scene.selected.map(|i| plays[i].clone());
        let attempts = selected
            .as_ref()
            .filter(|p| p.id != self.selected || self.query.is_some())
            .map(|p| {
                let key = p.map_key();
                plays.iter().filter(|other| other.map_key() == key).count() as i32
            });
        let group = scene
            .groups
            .iter()
            .position(|&(i, _)| selected.as_ref().is_some_and(|p| p.mode == plays[i].mode))
            .unwrap_or_default() as i32;
        let groups: Vec<_> = scene
            .groups
            .iter()
            .map(|&(i, n)| {
                format!(
                    "{} / Untagged ({n})",
                    ["osu!standard", "osu!taiko", "osu!catch", "osu!mania"][plays[i].mode]
                )
            })
            .collect();
        let refresh = self.query.is_some();
        let revision = revision.clone();
        let _ = ui.upgrade_in_event_loop(move |ui| {
            let s = ui.global::<ScoreExplorerState>();
            if revision.load(Ordering::Relaxed) != ticket || s.get_view() != 4 || s.get_map_list() {
                return;
            }
            s.set_map_pending(false);
            s.set_camera_x(camera.x);
            s.set_camera_y(camera.y);
            s.set_camera_zoom(camera.zoom);
            s.set_map_raster(slint::Image::from_rgba8_premultiplied(frame));
            s.set_map_labels(ModelRc::new(VecModel::from(
                labels
                    .into_iter()
                    .map(|(title, x, y)| MapLabel {
                        title: title.into(),
                        x,
                        y,
                    })
                    .collect::<Vec<_>>(),
            )));
            s.set_map_px(position.0);
            s.set_map_py(position.1);
            s.set_map_group(group);
            if refresh {
                s.set_map_groups(ModelRc::new(VecModel::from(
                    groups
                        .into_iter()
                        .map(slint::SharedString::from)
                        .collect::<Vec<_>>(),
                )));
            }
            if refresh
                || selected
                    .as_ref()
                    .is_some_and(|p| p.id != s.get_active_play().as_str())
            {
                s.set_active_play(
                    selected
                        .as_ref()
                        .map(|p| p.id.as_str().into())
                        .unwrap_or_default(),
                );
                s.set_map_attempts(attempts.unwrap_or_default());
                s.set_map_caption(
                    selected
                        .as_ref()
                        .map(|p| {
                            let date = chrono::DateTime::parse_from_rfc3339(&p.date)
                                .map(|dt| {
                                    dt.with_timezone(&chrono::Utc)
                                        .format("%-d %b %Y, %H:%M UTC")
                                        .to_string()
                                })
                                .unwrap_or_default();
                            format!("{} · {} · {} · {date}", p.artist, p.difficulty, p.player)
                                .into()
                        })
                        .unwrap_or_default(),
                );
                s.set_map_misses(
                    selected
                        .as_ref()
                        .map(|p| p.misses.to_string().into())
                        .unwrap_or_default(),
                );
                display(
                    &ui,
                    Page {
                        library_total: s.get_library_total(),
                        coverage: String::new(),
                        periods: Vec::new(),
                        pins: s.get_pins().iter().map(|id| id.to_string()).collect(),
                        total,
                        page: 0,
                        pages: 1,
                        rows: selected.into_iter().map(|p| (p, String::new())).collect(),
                    },
                );
            }
            if s.get_next_action() >= 0 {
                s.invoke_map_action(
                    s.get_next_action(),
                    s.get_next_x(),
                    s.get_next_y(),
                    s.get_next_factor(),
                );
            }
        });
    }
}
