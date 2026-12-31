//! Immutable taiko chart data shared by all skins and recordings. A seek
//! samples this index directly, without stepping through intermediate frames.
use super::Beatmap;

const BLOCK: usize = 32;

// Keep mathematically exact beat boundaries stable at fractional BPM.
// Snap only within the rounding error of division, never to a whole ms.
fn beat_index(elapsed: f64, step: f64) -> f64 {
    let n = elapsed / step;
    let nearest = n.round();
    if (n - nearest).abs() <= 4. * f64::EPSILON * n.abs() {
        nearest
    } else {
        n
    }
}

struct Head {
    rate: f64,
    timing: usize,
}

struct Block {
    end: f64,
    through: f64,
    slowest: f64,
    remaining: f64,
}

#[derive(Default)]
pub(in crate::modes) struct Timeline {
    heads: Vec<Head>,
    blocks: Vec<Block>,
    circles: Vec<usize>,
    measures: Vec<usize>,
}

impl Timeline {
    pub(in crate::modes) fn new(map: &Beatmap) -> Self {
        let mut data = Self {
            heads: Vec::with_capacity(map.objects.len()),
            blocks: Vec::with_capacity(map.objects.len().div_ceil(BLOCK)),
            // Drop intervals without a measure once. Large SV or sample
            // streams must not suppress the next visible bar.
            measures: (0..map.timing.len())
                .filter(|&i| section_bars(map, i, map.timing[i].time).next().is_some())
                .collect(),
            ..Self::default()
        };
        let mut timing = 0;
        let mut through = f64::NEG_INFINITY;
        // Objects and timing points are ordered. Resolve each head once, even
        // when multiple inherited changes share an uninherited tempo anchor.
        for chunk in map.objects.chunks(BLOCK) {
            let mut slowest = f64::INFINITY;
            let mut end = f64::NEG_INFINITY;
            for o in chunk {
                while map.timing.get(timing + 1).is_some_and(|p| p.time <= o.time) {
                    timing += 1;
                }
                let rate = map
                    .timing
                    .get(timing)
                    .filter(|p| p.beat_length > 0. && p.velocity > 0.)
                    .map_or(1., |p| 1000. * p.velocity / p.beat_length);
                if o.kind == "circle" {
                    data.circles.push(data.heads.len());
                }
                data.heads.push(Head { rate, timing });
                slowest = slowest.min(rate);
                end = end.max(o.end);
            }
            through = through.max(end);
            data.blocks.push(Block {
                end,
                through,
                slowest,
                remaining: slowest,
            });
        }
        let mut remaining = f64::INFINITY;
        for block in data.blocks.iter_mut().rev() {
            remaining = remaining.min(block.slowest);
            block.remaining = remaining;
        }
        data
    }

    pub(in crate::modes) fn rate(&self, index: usize) -> f64 {
        self.heads[index].rate
    }

    pub(super) fn pulse(&self, map: &Beatmap, index: usize, time: f64, combo: u32) -> bool {
        if combo < 50 {
            return false;
        }
        let (anchor, beat) = map
            .timing
            .get(self.heads[index].timing)
            .map_or((0., 1000.), |p| (p.tempo_start, p.beat_length));
        let step = if combo >= 150 { beat * 0.5 } else { beat };
        step > 0. && beat_index((time - anchor).abs(), step).floor() % 2. == 0.
    }

    // An early roll can overlap thousands of expired notes and an isolated
    // slow head can overtake faster sections. Skip whole blocks in both cases.
    pub(super) fn candidates<'a>(
        &'a self,
        map: &'a Beatmap,
        time: f64,
        range: f64,
    ) -> impl Iterator<Item = usize> + 'a {
        let start = self.blocks.partition_point(|b| b.through + 90. < time);
        self.blocks
            .iter()
            .enumerate()
            .skip(start)
            .take_while(move |(i, b)| map.objects[i * BLOCK].time <= time + range / b.remaining)
            .filter(move |(i, b)| {
                b.end + 90. >= time && map.objects[i * BLOCK].time <= time + range / b.slowest
            })
            .flat_map(move |(i, _)| i * BLOCK..((i + 1) * BLOCK).min(map.objects.len()))
            .filter(move |&i| {
                let o = &map.objects[i];
                o.end + 90. >= time && o.time <= time + range / self.heads[i].rate
            })
    }

    pub(super) fn auto_count(&self, map: &Beatmap, time: f64) -> usize {
        self.circles
            .partition_point(|&i| map.objects[i].time <= time)
    }

    // Auto adds one great per circle. Bonus ticks and swells never change
    // combo. Native recordings retain the original grade and strike time.
    pub(super) fn hits<'a>(
        &'a self,
        map: &'a Beatmap,
        grades: &'a [(f64, usize, u8)],
        time: f64,
        auto_count: Option<usize>,
    ) -> impl DoubleEndedIterator<Item = (f64, usize, u8)> + Clone + 'a {
        let end = auto_count.unwrap_or_else(|| grades.partition_point(|e| e.0 <= time));
        let event = move |n: usize| {
            if auto_count.is_some() {
                let index = self.circles[n];
                (map.objects[index].time, index, 3)
            } else {
                grades[n]
            }
        };
        let mut start = end;
        while start > end.saturating_sub(128) && event(start - 1).0 > time - 800. {
            start -= 1;
        }
        (start..end).map(event)
    }
}

impl Timeline {
    pub(super) fn bars<'a>(
        &'a self,
        map: &'a Beatmap,
        time: f64,
    ) -> impl Iterator<Item = (f64, f64)> + 'a {
        let start = self
            .measures
            .partition_point(|&i| map.timing[i].time <= time)
            .saturating_sub(1);
        self.measures[start..]
            .iter()
            .flat_map(move |&i| section_bars(map, i, time))
            .take(32)
    }
}

// Inherited points split scroll velocity but retain the red-line phase.
// The half-open interval assigns a boundary to the new section exactly once.
fn section_bars(map: &Beatmap, i: usize, time: f64) -> impl Iterator<Item = (f64, f64)> {
    let point = map.timing[i];
    let period = point.beat_length * f64::from(point.meter);
    let first = beat_index(time.max(point.time) - point.tempo_start, period)
        .ceil()
        .max(if point.omit_first_bar_line { 1. } else { 0. });
    let stop = map.timing.get(i + 1).map_or(f64::INFINITY, |p| p.time);
    let last = beat_index(stop - point.tempo_start, period);
    let rate = 1000. * point.velocity / point.beat_length;
    (0..32)
        .map(move |n| first + f64::from(n))
        .take_while(move |&n| period > 0. && n < last)
        .map(move |n| (point.tempo_start + n * period, rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::tests::chart;

    #[test]
    fn note_faces_sample_the_head_tempo_even_before_a_change_and_after_a_seek() {
        let mut map = chart(1, "256,192,1300,1,0\n256,192,1400,1,4");
        let last = map.timing.last_mut().expect("second tempo");
        last.time = 1350.;
        last.tempo_start = 1350.;
        last.beat_length = 200.;
        let mut inherited = map.timing[0];
        inherited.time = 1200.;
        inherited.velocity = 0.5;
        map.timing.insert(1, inherited);
        let data = Timeline::new(&map);
        let faces = |time, combo| [0, 1].map(|i| data.pulse(&map, i, time, combo));
        assert_eq!(faces(1000., 49), [false, false]);
        assert_eq!(faces(1000., 50), [true, false]);
        assert_eq!(faces(1250., 149), [true, true]);
        assert_eq!(faces(1250., 150), [false, false]);
        assert_eq!(faces(1251., 150), [false, true]);
        assert_eq!(faces(1251., 0), [false, false]);
        assert_eq!(faces(1000., 50), [true, false]);
    }

    #[test]
    fn bars_restart_at_new_meter_and_do_not_repeat_on_inherited_boundaries() {
        let mut map = chart(1, "256,192,3500,1,0");
        let point = map.timing.last_mut().expect("second tempo");
        point.time = 1350.;
        point.tempo_start = 1350.;
        point.beat_length = 200.;
        point.meter = 3;
        point.omit_first_bar_line = true;
        let mut inherited = *point;
        inherited.time = 1950.;
        inherited.velocity = 2.;
        map.timing.push(inherited);
        let data = Timeline::new(&map);
        let times = |time| data.bars(&map, time).map(|(t, _)| t);
        assert_eq!(
            times(1000.).take(3).collect::<Vec<_>>(),
            [1950., 2550., 3150.]
        );
        assert_eq!(times(1950.).next(), Some(1950.));
        assert_eq!(times(1951.).next(), Some(2550.));
        assert_eq!(times(0.).take(2).collect::<Vec<_>>(), [0., 1950.]);
    }

    #[test]
    fn fractional_tempos_switch_on_the_exact_beat() {
        let mut map = chart(1, "256,192,5000,1,0");
        map.timing.truncate(1);
        map.timing[0].beat_length = 60000. / 105.;
        let data = Timeline::new(&map);
        for (t, expected) in [(3999.999, true), (4000., false), (4000.001, false)] {
            assert_eq!(data.pulse(&map, 0, t, 50), expected);
        }
        map.timing[0].beat_length = 60000. / 175.;
        let data = Timeline::new(&map);
        let bar = |time| data.bars(&map, time).next().expect("measure").0;
        assert!((bar(9600.) - 9600.).abs() < 1e-8);
        assert!(bar(9600.001) > 10000.);
        assert!((bar(9599.999) - 9600.).abs() < 1e-8);
    }

    #[test]
    fn dense_inherited_changes_do_not_hide_the_next_measure() {
        let mut map = chart(1, "256,192,3500,1,0");
        let point = map.timing[0];
        map.timing.truncate(1);
        for n in 1..=150 {
            let mut p = point;
            p.time = f64::from(n * 10);
            p.velocity = 3.;
            map.timing.push(p);
        }
        let data = Timeline::new(&map);
        assert_eq!(data.measures.len(), 2);
        assert_eq!(data.bars(&map, 100.).next(), Some((2000., 6.)));
    }

    #[test]
    fn indexed_visibility_matches_full_scan_with_an_old_roll_and_overtaking_notes() {
        let mut map = chart(1, "256,192,1000,1,0");
        map.objects.resize(4096, map.objects[0].clone());
        for (i, o) in map.objects.iter_mut().enumerate() {
            o.time = (i * 10) as f64;
            o.end = o.time;
        }
        map.objects[0].end = 40000.;
        map.objects[0].kind = "slider".to_owned();
        let mut slow = *map.timing.last().expect("tempo");
        slow.time = 37880.;
        slow.velocity = 0.01;
        map.timing.push(slow);
        let data = Timeline::new(&map);
        for time in [0., 19550., 39900., 19550., 43000.] {
            let got: Vec<_> = data.candidates(&map, time, 1200.).collect();
            let expected: Vec<_> = map
                .objects
                .iter()
                .enumerate()
                .filter_map(|(i, o)| {
                    let p = &map.timing[map.timing.partition_point(|p| p.time <= o.time) - 1];
                    let rate = 1000. * p.velocity / p.beat_length;
                    (o.end + 90. >= time && o.time <= time + 1200. / rate).then_some(i)
                })
                .collect();
            assert_eq!(got, expected);
        }
        assert_eq!(data.auto_count(&map, 490.), 49);
    }
}
