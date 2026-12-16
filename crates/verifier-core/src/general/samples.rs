//! Resolve object samples once. Repeated objects update per-file frequencies
//! online rather than rescanning all hit objects separately for each sample.
use super::{Assets, Level, Map, Output, path_key, split_extension};
use crate::Object;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Usage {
    pub(super) active: Option<f64>,
    previous: f64,
    score: f64,
    maximum: f64,
    at: f64,
    average: Option<f64>,
    uses: f64,
}

impl Usage {
    pub(super) fn frequent(&self, score: f64, interval: f64) -> bool {
        self.maximum >= score || self.average.is_some_and(|avg| avg <= interval)
    }
    pub(super) fn timestamp(&self, score: f64) -> Option<f64> {
        (self.maximum >= score).then_some(self.at)
    }
}

pub(super) type Samples = BTreeMap<String, Usage>;

#[derive(Default, Clone, Copy)]
struct Bank {
    normal: i32,
    addition: i32,
    index: i32,
}

impl Bank {
    fn at(map: &Map, time: f64, leniency: f64) -> Self {
        let idx = map
            .timing
            .partition_point(|line| line.time <= time + leniency);
        let line = map.timing.get(idx.saturating_sub(1));
        let normal = line.map_or(0, |p| p.sample);
        let normal = if normal != 0 {
            normal
        } else {
            match map.get("SampleSet") {
                "Soft" => 2,
                "Drum" => 3,
                _ => 1,
            }
        };
        Self {
            normal,
            addition: normal,
            index: line.map_or(1, |p| p.index),
        }
    }

    fn override_with(self, values: Self) -> Self {
        let normal = if values.normal > 0 {
            values.normal
        } else {
            self.normal
        };
        Self {
            normal,
            addition: if values.addition > 0 {
                values.addition
            } else if values.normal > 0 {
                normal
            } else {
                self.addition
            },
            index: if values.index > 0 {
                values.index
            } else {
                self.index
            },
        }
    }

    fn parse(input: &str) -> Self {
        let mut values = input.split(':').map(|x| x.parse().unwrap_or_default());
        Self {
            normal: values.next().unwrap_or_default(),
            addition: values.next().unwrap_or_default(),
            index: values.next().unwrap_or_default(),
        }
    }
}

fn stem(taiko: bool, bank: i32, sound: &str, index: i32) -> String {
    let prefix = if taiko { "taiko-" } else { "" };
    let name = match bank {
        2 => "soft",
        3 => "drum",
        _ => "normal",
    };
    if index > 1 {
        format!("{prefix}{name}-{sound}{index}")
    } else {
        format!("{prefix}{name}-{sound}")
    }
}

fn references(
    obj: &Object,
    map: &Map,
    budget: &mut usize,
    mut visit: impl FnMut(&str, bool),
) -> Option<()> {
    let mut fields = obj.raw.split(',').skip(5);
    let slider = obj.kind & 2 != 0;
    let spinner = obj.kind & 8 != 0;
    let hold = obj.kind & 128 != 0;
    let (sounds, banks, extra) = if slider {
        let sounds = fields.nth(3).unwrap_or_default();
        (
            sounds,
            fields.next().unwrap_or_default(),
            fields.next().unwrap_or_default(),
        )
    } else {
        if spinner {
            fields.next();
        }
        let mut extra = fields.next().unwrap_or_default();
        if hold {
            extra = extra.split_once(':').map_or("", |(_, v)| v);
        }
        ("", "", extra)
    };
    if let Some(name) = extra.splitn(5, ':').nth(4).filter(|s| !s.trim().is_empty()) {
        visit(&path_key(name), !spinner);
        return Some(());
    }
    let custom = Bank::parse(extra);
    if map.mode <= 1 {
        let line = Bank::at(map, obj.time, 5.);
        let applied = line.override_with(custom);
        let resolved = match (obj.sound & 10 != 0, obj.sound & 4 != 0) {
            (false, false) => "hitnormal",
            (true, false) => "hitclap",
            (false, true) => "hitfinish",
            (true, true) => "hitwhistle",
        };
        for name in ["hitnormal", "hitclap"] {
            visit(&stem(true, line.normal, name, line.index), false);
        }
        visit(
            &stem(true, applied.addition, resolved, applied.index),
            !spinner,
        );
        if map.mode == 1 {
            return Some(());
        }
    }
    let default_mask = if slider && !sounds.is_empty() {
        0
    } else {
        obj.sound
    };
    let mut sounds = sounds.split('|');
    let mut banks = banks.split('|');
    let spans = if slider { obj.repeats.max(1) } else { 0 };
    *budget = budget.checked_sub(spans as usize + 1)?;
    let duration = (obj.end - obj.time) / f64::from(spans.max(1));
    for i in 0..=spans {
        let time = if spinner {
            obj.end
        } else {
            obj.time + f64::from(i) * duration
        };
        let active = i == 0 && !spinner;
        let bank = Bank::at(map, time, 5.).override_with(if slider {
            // A slider's edge banks refer directly to the timing point when
            // set to Auto. The object sample bank affects its body and ticks.
            let mut edge = Bank::parse(banks.next().unwrap_or_default());
            edge.index = custom.index;
            edge
        } else {
            custom
        });
        let mask = sounds
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(default_mask);
        visit(&stem(false, bank.normal, "hitnormal", bank.index), active);
        for (bit, name) in [(2, "hitwhistle"), (4, "hitfinish"), (8, "hitclap")] {
            if mask & bit != 0 {
                visit(&stem(false, bank.addition, name, bank.index), active);
            }
        }
    }
    if slider && matches!(map.mode, 0 | 2) {
        if map.mode == 0 {
            let start = map.timing.partition_point(|p| p.time <= obj.time);
            let changes = map.timing[start..]
                .iter()
                .take_while(|p| p.time <= obj.end)
                .map(|p| p.time);
            for time in std::iter::once(obj.time).chain(changes) {
                *budget = budget.checked_sub(1)?;
                let line = Bank::at(map, time, 5.);
                let bank = line.override_with(custom);
                visit(&stem(false, bank.normal, "sliderslide", line.index), false);
                if obj.sound & 2 != 0 {
                    visit(
                        &stem(false, bank.addition, "sliderwhistle", line.index),
                        false,
                    );
                }
            }
        }
        crate::hitsounds::ticks(map, obj, budget, |at| {
            let line = Bank::at(map, at, 2.);
            visit(
                &stem(
                    false,
                    line.override_with(custom).normal,
                    "slidertick",
                    line.index,
                ),
                false,
            );
        })?;
    }
    Some(())
}

pub(super) fn collect(
    maps: &[Map],
    assets: &mut Assets<'_>,
    out: &mut Output,
    cancelled: &dyn Fn() -> bool,
) -> Samples {
    let mut budget = 500_000_usize;
    let mut samples = Samples::new();
    let mut seen = BTreeMap::<String, bool>::new();
    const FINISH: &str = "CheckCommonFinish";
    out.ran(FINISH, None);
    if assets.samples.is_empty()
        && !maps.iter().any(|m| {
            m.objects.iter().any(|o| {
                o.raw
                    .rsplit_once(':')
                    .is_some_and(|(_, tail)| tail.contains('.'))
            })
        })
    {
        return samples;
    }
    for map in maps {
        let Some(first) = map.objects.first() else {
            continue;
        };
        let end = map.objects.iter().map(|o| o.end).fold(first.time, f64::max);
        let drain =
            (end - first.time - map.breaks.iter().map(|&(s, e)| e - s).sum::<f64>()).max(0.);
        let weight = if map.mode == 3 { 0.5 } else { 1. };
        for (i, obj) in map.objects.iter().enumerate() {
            if i % 128 == 0 && cancelled() {
                return samples;
            }
            seen.clear();
            let completed = references(obj, map, &mut budget, |requested, active| {
                let key = if assets.by_name.contains_key(requested) {
                    requested
                } else if let Some(chosen) = assets.samples.get(split_extension(requested).0) {
                    chosen
                } else {
                    return;
                };
                seen.entry(key.to_owned())
                    .and_modify(|s| *s |= active)
                    .or_insert(active);
            });
            if completed.is_none() {
                assets.complete = false;
                for id in super::audio::SAMPLE_RULES.into_iter().chain([FINISH]) {
                    out.skip(id, None, "The slider sample expansion limit was reached.");
                }
                return samples;
            }
            for (key, active) in &seen {
                if !assets.used.contains(key) {
                    assets.used.insert(key.clone());
                }
                let usage = samples.entry(key.clone()).or_default();
                if *active {
                    usage.active.get_or_insert(obj.time);
                }
                if map.mode == 1 && key.contains("-hitfinish") {
                    continue;
                }
                let previous = if usage.uses == 0. {
                    first.time
                } else {
                    usage.previous
                };
                usage.uses += weight;
                usage.score = (usage.score + weight) * 0.8_f64.powf((obj.time - previous) / 1000.);
                if usage.score > usage.maximum {
                    usage.maximum = usage.score;
                    usage.at = obj.time;
                }
                usage.previous = obj.time;
            }
        }
        for usage in samples.values_mut().filter(|s| s.uses > 0.) {
            let interval = drain / usage.uses;
            usage.average = Some(usage.average.map_or(interval, |avg| avg.min(interval)));
            usage.score = 0.;
            usage.uses = 0.;
        }
    }
    for (key, usage) in &samples {
        if (key.starts_with("soft-hitfinish") || key.starts_with("normal-hitfinish"))
            && usage.frequent(9., 3000.)
        {
            out.issue(
                FINISH,
                None,
                Level::Warning,
                usage.timestamp(9.),
                format!("{key} is frequently used. Check whether every finish needs the accent."),
            );
        }
    }
    samples
}
