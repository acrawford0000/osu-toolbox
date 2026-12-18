use super::{Beatmap, CurveBuffers, Pos, beat, slider};

pub(super) fn stats(out: &mut Vec<f32>, samples: &mut [f32]) {
    if samples.is_empty() {
        out.extend([0.; 7]);
        return;
    }
    samples.sort_unstable_by(f32::total_cmp);
    let n = samples.len();
    let avg = samples.iter().sum::<f32>() / n as f32;
    let sd = (samples.iter().map(|v| (v - avg).powi(2)).sum::<f32>() / n as f32).sqrt();
    out.extend([avg, sd]);
    out.extend([5, 25, 50, 90, 99].map(|q| samples[(n - 1) * q / 100]));
}

pub(super) fn runs(out: &mut Vec<f32>, events: &[bool]) {
    let mut stats = [0_usize; 8];
    let mut len = 0;
    for &yes in events.iter().chain([false].iter()) {
        if yes {
            len += 1;
            continue;
        }
        if len == 0 {
            continue;
        }
        stats[0] = stats[0].max(len);
        stats[1] += 1;
        stats[2] += len;
        for (v, n) in stats[3..].iter_mut().zip([2, 4, 8, 15, 31]) {
            if len >= n {
                *v += len;
            }
        }
        len = 0;
    }
    out.push(stats[0] as f32);
    out.extend(
        stats[1..]
            .iter()
            .map(|&v| v as f32 / events.len().max(1) as f32),
    );
}

// Timing subdivisions are local to each red line. Absolute speed is measured
// independently so double-time notation and slow streams remain distinguishable.
pub(super) fn features(map: &Beatmap) -> Option<Vec<f32>> {
    let objects = &map.hit_objects;
    let n = objects.len() as f32;
    let mut out = Vec::with_capacity(195);
    let duration = (objects.last()?.start_time - objects.first()?.start_time) as f32 / 1000.;
    let diameter = (108.8 - 8.96 * map.cs).clamp(16., 128.);
    out.extend([
        n,
        duration,
        n / duration.max(1.),
        map.cs,
        map.ar,
        map.od,
        map.hp,
        map.slider_multiplier as f32,
        map.timing_points.len() as f32,
        map.difficulty_points.len() as f32 / n,
    ]);
    let mut series: [Vec<f32>; 12] = std::array::from_fn(|_| Vec::new());
    let mut flags: [Vec<bool>; 10] = std::array::from_fn(|_| Vec::new());
    let mut frequency = [0_f32; 10];
    let mut bufs = CurveBuffers::default();
    let mut direction = Pos::default();
    let mut previous_dt = 0.;
    let mut valid_directions = 0.;
    for (i, o) in objects.iter().enumerate() {
        let movement = slider(map, i, &mut bufs)?;
        if o.is_slider() {
            frequency[0] += 1.;
            series[7].push(movement.travel / diameter);
            series[8].push(movement.travel / (movement.duration as f32).max(1.));
        }
        let Some(next) = objects.get(i + 1) else {
            break;
        };
        let delta = (next.start_time - o.start_time) as f32;
        if delta < 12. || delta > 1200. || o.is_spinner() || next.is_spinner() {
            for f in &mut flags {
                f.push(false)
            }
            previous_dt = 0.;
            direction = Pos::default();
            continue;
        }
        let timing = beat(map, o.start_time) as f32;
        let snap = delta / timing;
        let distance = next.pos - movement.end;
        let spacing = distance.length() / diameter;
        let velocity = distance.length() / (delta - movement.duration as f32).max(25.);
        let raw = next.pos.distance(o.pos) / diameter;
        let rate = 1000. / delta;
        let quarter = (snap - 0.25).abs() < 0.026;
        let half = (snap - 0.5).abs() < 0.045;
        let fast = delta <= 113.;
        let jump = spacing >= 2.0 && velocity >= 0.70;
        let circles = o.is_circle() && next.is_circle();
        let mut turn = 0.;
        if direction.length() > 0.3 * diameter && distance.length() > 0.3 * diameter {
            turn = direction.dot(distance) / (direction.length() * distance.length());
            series[5].push(turn);
            valid_directions += 1.;
        }
        direction = distance;
        let rhythm_change = if previous_dt > 0. {
            let ratio = delta.min(previous_dt) / delta.max(previous_dt);
            series[6].push(ratio);
            ratio < 0.8
        } else {
            false
        };
        previous_dt = delta;
        for (v, val) in series.iter_mut().zip([rate, spacing, velocity, raw, snap]) {
            v.push(val)
        }
        series[9].push(60000. / timing);
        if quarter {
            series[10].push(spacing);
        }
        if half {
            series[11].push(spacing);
        }
        for (k, b) in [
            quarter,
            half,
            fast,
            circles && quarter,
            fast && spacing > 1.,
            jump,
            delta < 160. && delta > 97. && circles,
            spacing >= 3.,
            velocity > 1.1 && turn < -0.4,
            half && jump,
        ]
        .into_iter()
        .enumerate()
        {
            flags[k].push(b)
        }
        for (k, b) in [
            snap < 0.215,
            (snap - 1. / 3.).abs() < 0.027,
            delta < 89.,
            spacing < 0.4,
            spacing > 4.,
            turn < -0.7,
            turn > 0.7,
            rhythm_change,
            delta > 230.,
        ]
        .into_iter()
        .enumerate()
        {
            frequency[k + 1] += f32::from(b);
        }
    }
    out.push(valid_directions / n);
    out.extend(frequency.map(|v| v / n));
    for s in &mut series {
        stats(&mut out, s)
    }
    for f in &flags {
        runs(&mut out, f)
    }
    // Peak local rate over multiple windows distinguishes isolated bursts from sustained streams.
    for len in [4, 8, 16, 32, 64] {
        let mut peak = 0_f32;
        let mut strong = 0;
        for w in objects.windows(len + 1) {
            let span = w[len].start_time - w[0].start_time;
            if span > 0. {
                let rate = 1000. * len as f32 / span as f32;
                peak = peak.max(rate);
                strong += usize::from(rate > 8.8);
            }
        }
        out.extend([peak, strong as f32 / n]);
    }
    out.iter().all(|v| v.is_finite()).then_some(out)
}
