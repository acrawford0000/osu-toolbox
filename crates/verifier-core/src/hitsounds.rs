//! Playfield feedback checks. Reference behavior: Mapset Verifier v2.2.0,
//! Naxess and contributors (GPL-3.0, see docs/mapset-verifier.md).
use crate::{Asset, Level, Map, Object, Output};

const MUTED: &str = "CheckMuted";
const FEEDBACK: &str = "CheckHitSounds";
const CONSISTENCY: &str = "CheckHitSoundConsistency";

pub(crate) fn run(maps: &[Map], _files: &[Asset], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    let mut remaining = 500_000usize;
    let mut comparisons = Vec::new();
    let mut complete = true;
    for map in maps {
        if cancelled() || out.truncated {
            return;
        }
        let id = Some(map.index);
        let compare = matches!(map.mode, 0 | 2);
        let has_timing = !map.timing.is_empty();
        if has_timing {
            out.ran(MUTED, id);
        } else {
            out.skip(MUTED, id, "No timing points for inherited sample volume.");
        }
        if compare {
            out.ran(FEEDBACK, id);
            out.ran(CONSISTENCY, id);
        }
        let mut feedback = Feedback::new(map);
        let mut events = Vec::new();
        let mut bounded = false;
        for (i, obj) in map.objects.iter().enumerate() {
            if i % 128 == 0 && (cancelled() || out.truncated) {
                return;
            }
            let slider = obj.kind & 2 != 0;
            let spinner = obj.kind & 8 != 0;
            let spans = if slider { obj.repeats.max(1) } else { 0 };
            let Some(rest) = remaining.checked_sub(spans as usize + 1) else {
                bounded = true;
                break;
            };
            remaining = rest;
            if compare {
                feedback.exclude(map, obj.time);
            }
            if spinner {
                if compare {
                    push(&mut events, obj.end, obj.sound);
                }
                continue;
            }
            let mut fields = obj.raw.split(',').skip(5);
            let (edge_sounds, edge_sets) = if slider {
                (fields.nth(3), fields.next().unwrap_or_default())
            } else {
                (None, "")
            };
            let extra = fields.next().unwrap_or_default();
            let mut extra = extra.split(':').skip(usize::from(obj.kind & 128 != 0));
            let override_set = extra
                .next()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or_default();
            let override_volume = extra
                .nth(2)
                .and_then(|s| s.parse::<i32>().ok())
                .filter(|&v| v > 0);
            let mut masks = edge_sounds.unwrap_or_default().split('|');
            let mut sets = edge_sets.split('|');
            let duration = obj.span;
            for edge in 0..=spans {
                let time = if edge == 0 {
                    obj.time
                } else if edge == spans {
                    // Hitsound tails use the playback endpoint, whereas snap
                    // checks above the sample layer need the exact curve edge.
                    obj.end
                        + map
                            .red_at(obj.end)
                            .map_or(0., |line| crate::timing::practical_unsnap(line, obj.end))
                } else {
                    (obj.time + f64::from(edge) * duration).trunc()
                };
                if has_timing {
                    let part = if edge == 0 {
                        if slider {
                            Part::SliderHead
                        } else if obj.kind & 128 != 0 {
                            Part::Hold
                        } else {
                            Part::Circle
                        }
                    } else if edge == spans {
                        Part::Tail
                    } else {
                        Part::Reverse
                    };
                    let volume = if slider { None } else { override_volume };
                    muted(map, time, part, volume, out);
                }
                if compare {
                    let sound = masks
                        .next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(if edge_sounds.is_none() { obj.sound } else { 0 });
                    let explicit = if slider {
                        sets.next()
                            .and_then(|s| s.split(':').next()?.parse::<i32>().ok())
                            .unwrap_or_default()
                    } else {
                        override_set
                    };
                    let bank = if explicit != 0 {
                        explicit
                    } else {
                        let pos = map.timing.partition_point(|p| p.time <= time + 5.);
                        map.timing
                            .get(pos.saturating_sub(1))
                            .map_or(0, |p| p.sample)
                    };
                    if obj.kind & 3 != 0 {
                        feedback.edge(time, sound, bank);
                    }
                    if edge == 0 || edge == spans {
                        push(&mut events, time, sound);
                    }
                }
            }
            if has_timing
                && slider
                && ticks(map, obj, &mut remaining, |time| {
                    muted(map, time, Part::Tick, None, out)
                })
                .is_none()
            {
                bounded = true;
                break;
            }
        }
        if bounded {
            out.skip(MUTED, id, "Partial · reached the slider event limit.");
            if compare {
                out.skip(FEEDBACK, id, "Partial · reached the slider event limit.");
                complete = false;
            }
        } else if compare {
            feedback.finish(map, out);
            events.sort_unstable_by(|a, b| a.time.total_cmp(&b.time).then(a.order.cmp(&b.order)));
            comparisons.push(Track { map, events });
        }
    }
    if !complete || !consistency(&comparisons, out, cancelled) {
        for map in maps.iter().filter(|m| matches!(m.mode, 0 | 2)) {
            out.skip(
                CONSISTENCY,
                Some(map.index),
                "Partial · too many sample events to compare reliably.",
            );
        }
    }
}

/// Slider ticks are spaced in beat time. Repeat spans reverse the tick layout.
/// Stable suppresses ticks within 10 ms of the end of a span.
pub(super) fn ticks(
    map: &Map,
    obj: &Object,
    budget: &mut usize,
    mut visit: impl FnMut(f64),
) -> Option<()> {
    let interval = map.beat_at(obj.time) / map.tick_rate;
    if !(interval.is_finite() && interval > 0.) {
        return Some(());
    }
    let spans = obj.repeats.max(1);
    let duration = (obj.end - obj.time) / f64::from(spans);
    if interval >= duration - 10. {
        return Some(());
    }
    for span in 0..spans {
        let mut offset = interval;
        while offset < duration - 10. {
            *budget = budget.checked_sub(1)?;
            visit(
                obj.time
                    + f64::from(span) * duration
                    + if span % 2 == 0 {
                        offset
                    } else {
                        duration - offset
                    },
            );
            offset += interval;
        }
    }
    Some(())
}

#[derive(Clone, Copy)]
enum Part {
    Circle,
    Hold,
    SliderHead,
    Reverse,
    Tick,
    Tail,
}

fn muted(map: &Map, time: f64, part: Part, volume: Option<i32>, out: &mut Output) {
    if out.truncated {
        return;
    }
    let volume = volume
        .unwrap_or_else(|| {
            let pos = map.timing.partition_point(|p| p.time < time + 5.);
            map.timing
                .get(pos.saturating_sub(1))
                .map_or(100, |p| p.volume)
        })
        .max(5);
    let level = match (part, volume) {
        (Part::Tail | Part::Tick, ..=10) => Level::Minor,
        (_, ..=10) => Level::Warning,
        (Part::Circle | Part::Hold | Part::SliderHead, ..=20) => Level::Minor,
        _ => return,
    };
    let part = match part {
        Part::Circle => "circle",
        Part::Hold => "hold head",
        Part::SliderHead => "slider head",
        Part::Tail => "slider tail",
        Part::Reverse => "slider reverse",
        Part::Tick => "slider tick",
    };
    out.issue(
        MUTED,
        Some(map.index),
        level,
        Some(time),
        format!("This {part} plays at {volume}% volume. Check that it can be heard over the song."),
    );
}

struct Feedback {
    last: f64,
    bank: Option<i32>,
    any: bool,
    plain: usize,
    exclusions: Vec<(f64, f64)>,
    gaps: Vec<(f64, f64, usize, Level)>,
}

impl Feedback {
    fn new(map: &Map) -> Self {
        let mut exclusions = map.breaks.clone();
        exclusions.extend(
            map.objects
                .iter()
                .filter(|o| o.kind & 8 != 0)
                .map(|o| (o.time, o.end)),
        );
        exclusions.sort_by(|a, b| b.1.total_cmp(&a.1));
        Self {
            last: map.objects.first().map_or(0., |o| o.time),
            bank: None,
            any: false,
            plain: 0,
            exclusions,
            gaps: Vec::new(),
        }
    }
    fn exclude(&mut self, map: &Map, time: f64) {
        while let Some(&(start, end)) = self.exclusions.last() {
            if end >= time {
                break;
            }
            self.exclusions.pop();
            if end <= self.last {
                continue;
            }
            let pos = map.objects.partition_point(|o| o.time <= start - 1.);
            if let Some(before) = map.objects.get(pos.saturating_sub(1)) {
                self.reset(before.end);
            }
            self.last = time;
        }
    }
    fn edge(&mut self, time: f64, sound: u32, bank: i32) {
        if sound > 0 || self.bank.is_some_and(|prev| prev != bank) {
            self.any = true;
            self.reset(time);
        } else {
            self.plain += 1;
        }
        self.bank = Some(bank);
    }
    fn reset(&mut self, time: f64) {
        let elapsed = time - self.last;
        if elapsed > 12_000. && self.plain > 2 && self.gaps.len() <= 8_000 {
            let level = if elapsed > 36_000. && self.plain > 8 {
                Level::Problem
            } else {
                Level::Warning
            };
            self.gaps.push((self.last, elapsed, self.plain, level));
        }
        self.plain = 0;
        self.last = time;
    }
    fn finish(self, map: &Map, out: &mut Output) {
        if !self.any {
            out.issue(
                FEEDBACK,
                Some(map.index),
                Level::Problem,
                None,
                "This difficulty has no hitsound additions or sample bank changes.",
            );
            return;
        }
        for (start, elapsed, count, level) in self.gaps {
            out.issue(
                FEEDBACK,
                Some(map.index),
                level,
                Some(start),
                format!(
                    "{count} notes or slider edges over {:.2} seconds have no hitsound variation.",
                    elapsed / 1000.
                ),
            );
        }
    }
}

struct Event {
    time: f64,
    mask: u32,
    order: usize,
}

fn push(events: &mut Vec<Event>, time: f64, mask: u32) {
    events.push(Event {
        time,
        mask,
        order: events.len(),
    });
}

struct Track<'a> {
    map: &'a Map,
    events: Vec<Event>,
}

impl Track<'_> {
    // Preserve the first source event in the open ±2 ms window, even if an
    // overlapping slider tail sorts after another object's head.
    fn nearest(&self, time: f64, budget: &mut usize) -> Result<Option<u32>, ()> {
        let start = self.events.partition_point(|e| e.time <= time - 2.);
        let mut best: Option<&Event> = None;
        for other in &self.events[start..] {
            *budget = budget.checked_sub(1).ok_or(())?;
            if other.time >= time + 2. {
                break;
            }
            if best.is_none_or(|before| before.order > other.order) {
                best = Some(other);
            }
        }
        Ok(best.map(|e| e.mask))
    }
}

fn consistency(tracks: &[Track<'_>], out: &mut Output, cancelled: &dyn Fn() -> bool) -> bool {
    if tracks.len() < 2 {
        return true;
    }
    let total: usize = tracks.iter().map(|t| t.events.len()).sum();
    if total.saturating_mul(tracks.len() - 1) > 4_000_000 {
        return false;
    }
    let mut budget = 20_000_000usize;
    let mut counts = Vec::with_capacity(tracks.len());
    for track in tracks {
        let mut difference = 0usize;
        for (i, event) in track.events.iter().enumerate() {
            if i % 256 == 0 && cancelled() {
                return false;
            }
            for peer in tracks.iter().filter(|t| t.map.index != track.map.index) {
                let Ok(other) = peer.nearest(event.time, &mut budget) else {
                    return false;
                };
                if other.is_some_and(|sound| sound != event.mask) {
                    difference += 1;
                }
            }
        }
        counts.push(difference / (tracks.len() - 1));
    }
    let minimum = counts.iter().copied().min().unwrap_or_default();
    let mean = counts.iter().sum::<usize>() as f64 / tracks.len() as f64;
    let mut comparable = Vec::with_capacity(tracks.len());
    for (track, count) in tracks.iter().zip(counts) {
        let id = Some(track.map.index);
        let difference = count - minimum;
        if track.events.len() >= 8
            && difference as f64 > mean
            && difference * 4 > track.events.len()
        {
            out.issue(CONSISTENCY,id,Level::Warning,None,"This difficulty uses a distinct hitsound pattern. It was excluded from comparisons.");
        } else {
            comparable.push(track);
        }
        for obj in track
            .map
            .objects
            .iter()
            .filter(|o| o.kind & 2 != 0 && o.sound > 1)
        {
            out.issue(
                CONSISTENCY,
                id,
                Level::Minor,
                Some(obj.time),
                "Check whether the addition on this slider body is intentional.",
            );
        }
    }
    for track in &comparable {
        let mut names = Vec::new();
        for (i, event) in track.events.iter().enumerate() {
            if i % 256 == 0 && (cancelled() || out.truncated) {
                return false;
            }
            let mut mask = 0u32;
            names.clear();
            for other in comparable.iter().filter(|t| t.map.index != track.map.index) {
                let Ok(peer) = other.nearest(event.time, &mut budget) else {
                    return false;
                };
                let missing = peer.unwrap_or_default() & !event.mask & 14;
                if missing != 0 {
                    mask |= missing;
                    names.push(other.map.get("Version"));
                }
            }
            if mask == 0 {
                continue;
            }
            let level = if names.len() * 2 > comparable.len() - 1 {
                Level::Warning
            } else {
                Level::Minor
            };
            let sounds = [(2, "Whistle"), (4, "Finish"), (8, "Clap")]
                .into_iter()
                .filter_map(|(bit, name)| (mask & bit != 0).then_some(name))
                .collect::<Vec<_>>()
                .join(", ");
            out.issue(
                CONSISTENCY,
                Some(track.map.index),
                level,
                Some(event.time),
                format!("Missing ({sounds}), which exists in {}.", names.join(", ")),
            );
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(index: usize, mode: u8, objects: &str) -> Map {
        crate::parse(
            index,
            "Fixture.osu",
            &format!(
                "osu file format v14\n[General]\nMode:{mode}\n[Difficulty]\nSliderMultiplier:1.0\nSliderTickRate:1\n[Metadata]\nVersion:Guest {index}\n[TimingPoints]\n0,500,4,1,1,100,1,0\n[HitObjects]\n{objects}"
            ),
        )
    }

    fn findings(maps: &[Map], id: &str) -> Vec<crate::Issue> {
        let mut out = Output::default();
        run(maps, &[], &mut out, &|| false);
        out.issues.into_iter().filter(|i| i.check == id).collect()
    }

    #[test]
    fn volume_override_active_thresholds_apply_to_holds_and_circles() {
        let mut chart = map(
            0,
            3,
            "32,32,0,128,0,400:0:0:0:0:\n32,32,500,1,0,0:0:0:20:\n32,32,1000,1,0,0:0:0:21:",
        );
        chart.timing[0].volume = 0;
        let muted = findings(&[chart], MUTED);
        assert_eq!(muted.len(), 2);
        assert_eq!(muted[0].time, Some(0.));
        assert_eq!(muted[0].level, Level::Warning);
        assert!(muted[0].message.contains("5%"));
        assert_eq!(muted[1].time, Some(500.));
        assert_eq!(muted[1].level, Level::Minor);
    }

    #[test]
    fn slider_ignores_volume_override_and_resolves_both_spans() {
        let mut chart = map(
            0,
            0,
            "32,32,1000,2,0,L|232:32,2,200,0|0|0,0:0|0:0|0:0,0:0:0:100:",
        );
        chart.timing[0].volume = 10;
        let issues = findings(&[chart], MUTED);
        let mut points = issues
            .iter()
            .map(|i| (i.time.unwrap() as i32, i.level))
            .collect::<Vec<_>>();
        points.sort();
        assert_eq!(
            points,
            vec![
                (1000, Level::Warning),
                (1500, Level::Minor),
                (2000, Level::Warning),
                (2500, Level::Minor),
                (3000, Level::Minor)
            ]
        );
    }

    #[test]
    fn volume_change_exactly_five_ms_after_note_is_excluded() {
        let mut chart = map(0, 0, "32,32,1000,1,0\n32,32,1001,1,0");
        chart.timing.push(crate::Point {
            time: 1005.,
            volume: 8,
            ..crate::Point::default()
        });
        let muted = findings(&[chart], MUTED);
        assert_eq!(muted.len(), 1);
        assert_eq!(muted[0].time, Some(1001.));
    }

    #[test]
    fn sample_bank_change_and_break_reset_feedback_gaps() {
        let mut chart = map(
            0,
            0,
            "32,32,0,1,0\n32,32,500,1,0\n32,32,1000,1,0\n32,32,15000,1,0,2:0:0:0:",
        );
        let gaps = findings(std::slice::from_ref(&chart), FEEDBACK);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].level, Level::Warning);
        assert_eq!(gaps[0].time, Some(0.));
        chart.breaks.push((2000., 14000.));
        assert!(findings(&[chart], FEEDBACK).is_empty());
    }

    #[test]
    fn no_variation_is_one_map_problem_and_only_for_standard_and_catch() {
        for mode in 0..4 {
            let chart = map(0, mode, "32,32,1000,1,0\n32,32,18000,1,0");
            let list = findings(&[chart], FEEDBACK);
            if mode == 0 || mode == 2 {
                assert_eq!(list.len(), 1);
                assert_eq!(list[0].level, Level::Problem);
                assert_eq!(list[0].time, None);
            } else {
                assert!(list.is_empty());
            }
        }
    }

    #[test]
    fn consistency_groups_additions_by_majority_and_excludes_two_ms_boundary() {
        let maps = [
            map(0, 0, "32,32,1000,1,0"),
            map(1, 2, "32,32,1001,1,10"),
            map(2, 0, "32,32,1002,1,10"),
            map(3, 3, "32,32,1000,1,10"),
        ];
        let out = findings(&maps, CONSISTENCY);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].map, Some(0));
        assert_eq!(out[0].level, Level::Minor);
        assert!(out[0].message.contains("Whistle, Clap"));
        assert_eq!(findings(&maps[..2], CONSISTENCY)[0].level, Level::Warning);
    }

    #[test]
    fn divergent_guest_is_excluded_before_missing_additions_are_reported() {
        let charts: Vec<_> = (0..5)
            .map(|i| {
                let mask = if i == 4 { 0 } else { 8 };
                let notes = (1..=8)
                    .map(|n| format!("32,32,{},1,{mask}", 500 * n))
                    .collect::<Vec<_>>()
                    .join("\n");
                map(i, 0, &notes)
            })
            .collect();
        let out = findings(&charts, CONSISTENCY);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].map, Some(4));
        assert_eq!(out[0].time, None);
    }

    #[test]
    fn tail_addition_and_slider_body_are_reported_separately() {
        let charts = [
            map(0, 0, "32,32,500,2,2,L|232:32,1,200,0|8,0:0|0:0,0:0:0:0:"),
            map(1, 0, "32,32,1500,1,0"),
        ];
        let out = findings(&charts, CONSISTENCY);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].time, Some(500.));
        assert_eq!(out[0].level, Level::Minor);
        assert_eq!(out[1].time, Some(1500.));
        assert_eq!(out[1].level, Level::Warning);
    }
}
