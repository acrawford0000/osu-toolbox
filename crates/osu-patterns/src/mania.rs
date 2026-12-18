//! Collapse simultaneous presses into key masks before measuring chord and
//! jack patterns. A release affects occupancy but is never another press.
use super::{Beatmap, HitObjectKind, beat};

#[derive(Default)]
struct Row {
    time: f64,
    mask: u32,
    holds: u32,
    held: u32,
}

pub(super) fn features(map: &Beatmap) -> Option<Vec<f32>> {
    let keys = map.cs.round() as usize;
    if !(1..=18).contains(&keys) {
        return None;
    }
    let mut ends = [f64::NEG_INFINITY; 18];
    let mut rows: Vec<Row> = Vec::with_capacity(map.hit_objects.len());
    let mut durations = Vec::new();
    for o in &map.hit_objects {
        if !(o.is_circle() || o.is_hold_note()) {
            continue;
        }
        if rows.last().is_none_or(|r| o.start_time - r.time > 2.) {
            rows.push(Row {
                time: o.start_time,
                held: ends[..keys]
                    .iter()
                    .filter(|&&end| end > o.start_time + 2.)
                    .count() as u32,
                ..Row::default()
            });
        }
        let col = ((o.pos.x * keys as f32 / 512.) as usize).min(keys - 1);
        let row = rows.last_mut()?;
        row.mask |= 1 << col;
        if let HitObjectKind::Hold(h) = &o.kind {
            ends[col] = o.start_time + h.duration;
            durations.push(h.duration as f32);
            row.holds |= 1 << col;
        }
    }
    let n = map.hit_objects.len() as f32;
    let len = rows.len() as f32;
    let duration = ((rows.last()?.time - rows.first()?.time) / 1000.).max(1.) as f32;
    let mut x = vec![
        keys as f32,
        n,
        len,
        n / len,
        n / duration,
        len / duration,
        duration,
        durations.len() as f32 / n,
        map.od,
        map.hp,
        map.difficulty_points.len() as f32 / n,
    ];
    let mut buckets = [0_f32; 9];
    let mut series: [Vec<f32>; 6] = std::array::from_fn(|_| Vec::new());
    let mut flags: [Vec<bool>; 9] = std::array::from_fn(|_| Vec::new());
    for (i, r) in rows.iter().enumerate() {
        let count = r.mask.count_ones();
        buckets[count.min(5) as usize - 1] += 1.;
        if r.held > 0 {
            buckets[5] += 1.;
        }
        if r.held >= 2 {
            buckets[6] += 1.;
        }
        if r.holds != 0 && r.holds != r.mask {
            buckets[7] += 1.;
        }
        if r.holds.count_ones() > 1 {
            buckets[8] += 1.;
        }
        series[0].push(count as f32);
        series[1].push(r.held as f32);
        let Some(next) = rows.get(i + 1) else {
            continue;
        };
        let dt = next.time - r.time;
        let next_count = next.mask.count_ones();
        let shared = (r.mask & next.mask).count_ones();
        let rate = (1000. / dt.max(12.)) as f32;
        series[2].push(rate);
        series[3].push(rate * count as f32);
        series[4].push((dt / beat(map, r.time)) as f32);
        if shared > 0 {
            series[5].push(rate);
        }
        let quick = dt <= 135.;
        let repeated = shared > 0 && dt <= 210.;
        for (f, v) in flags.iter_mut().zip([
            quick,
            repeated,
            quick && repeated,
            repeated && count >= 2 && next_count >= 2,
            quick && count == 1 && next_count == 1,
            quick && shared == 0,
            quick && count >= 2,
            shared >= 2 && dt <= 230.,
            r.held > 0,
        ]) {
            f.push(v);
        }
    }
    x.extend(buckets.map(|v| v / len));
    super::standard::stats(&mut x, &mut durations);
    for s in &mut series {
        super::standard::stats(&mut x, s)
    }
    for f in &flags {
        super::standard::runs(&mut x, f)
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}
