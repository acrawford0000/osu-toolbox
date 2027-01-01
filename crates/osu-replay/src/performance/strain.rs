use super::{DifficultySettings, Error, GameMode, prepare};
use rosu_pp::any::Strains;

const BINS: usize = 600;
const SIX_HOURS: f64 = 21_600_000.0;

// rosu-pp starts the section clock on the first difficulty object. Catch
// ignores bananas and tiny droplets but includes slider ticks, repeats and tails.
fn anchor(chart: &crate::Beatmap, mode: GameMode) -> Option<f64> {
    if mode != GameMode::Catch {
        return chart
            .objects
            .get(if mode == GameMode::Taiko { 2 } else { 1 })
            .map(|o| o.time);
    }
    let mut fruit = chart
        .objects
        .iter()
        .filter(|o| matches!(o.kind.as_str(), "circle" | "slider"));
    let first = fruit.next()?;
    let next = fruit.next().map(|o| o.time);
    if first.kind != "slider" {
        return next;
    }
    let span = (first.end - first.time) / f64::from(first.spans);
    let nested = first.time + span * first.ticks.first().copied().unwrap_or(1.0);
    Some(next.map_or(nested, |time| time.min(nested)))
}

/// Peak section strain over the viewer's chart-time seek range. The sums of
/// native skills are meaningful only relative to other sections of this map.
///
/// # Errors
/// Returns the map/limit errors of [super::live_performance], [Error::Invalid]
/// for an unavailable curve or [Error::Cancelled] for a superseded chart.
pub fn difficulty_timeline(
    bytes: &[u8],
    settings: &DifficultySettings,
    duration: f64,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<f64>, Error> {
    if !(1.0..=SIX_HOURS).contains(&duration) {
        return Err(Error::Limit);
    }
    let (map, difficulty, chart) = prepare(bytes, settings, &cancelled)?;
    let first = anchor(&chart, map.mode).ok_or(Error::Invalid)?;
    let end = chart.objects.iter().map(|o| o.end).fold(first, f64::max);
    // Bound section count even for extreme clock rates.
    if (end - first) / settings.rate > SIX_HOURS {
        return Err(Error::Limit);
    }
    drop(chart);
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let strains = difficulty.checked_strains(&map).map_err(|_| Error::Limit)?;
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let section = strains.section_len();
    let start = (first / settings.rate / section).ceil() - 1.0;
    let width = section * settings.rate;
    let mut bins = vec![0.0_f64; BINS];
    let mut merge = |skills: &[&[f64]]| {
        for i in 0..skills[0].len() {
            let peak: f64 = skills.iter().filter_map(|skill| skill.get(i)).sum();
            let index = start + i as f64;
            let bin = |t: f64| (t * width / duration * BINS as f64).clamp(0.0, BINS as f64);
            // Each section covers (start, end]. Preserve narrow spikes even
            // when a single display bin spans multiple skill sections.
            for n in &mut bins[bin(index).floor() as usize..bin(index + 1.0).ceil() as usize] {
                *n = n.max(peak);
            }
        }
    };
    match strains {
        Strains::Osu(s) if settings.mods & 1024 != 0 => merge(&[&s.aim, &s.speed, &s.flashlight]),
        Strains::Osu(s) => merge(&[&s.aim, &s.speed]),
        Strains::Taiko(s) => merge(&[&s.rhythm, &s.color, &s.stamina, &s.reading]),
        Strains::Catch(s) => merge(&[&s.movement]),
        Strains::Mania(s) => merge(&[&s.strains]),
    }
    let peak = bins.iter().copied().fold(0.0, f64::max);
    if peak <= 0.0 || !peak.is_finite() {
        return Err(Error::Invalid);
    }
    for value in &mut bins {
        *value /= peak;
    }
    Ok(bins)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::performance::tests::fixture;

    #[test]
    fn chart_clock_keeps_lead_in_and_trailing_silence() {
        for mode in 0..=3 {
            let (chart, input) = fixture(mode, false);
            let bins = difficulty_timeline(chart.as_bytes(), &input.settings, 6000., || false)
                .expect("four native notes");
            assert_eq!(bins.len(), 600);
            assert!(bins[..75].iter().all(|&x| x == 0.0));
            assert!(bins[75..225].contains(&1.0));
            assert!(bins[225..].iter().all(|&x| x == 0.0));
        }
    }

    #[test]
    fn section_boundaries_follow_the_recorded_rate() {
        let (chart, mut input) = fixture(3, true);
        // The second note is exactly at 1200ms. At DT it ends the
        // (600, 1200] section. At normal rate it ends (800, 1200].
        for (rate, start, end) in [(1.0, 80, 160), (1.5, 60, 180)] {
            input.settings.rate = rate;
            let bins = difficulty_timeline(chart.as_bytes(), &input.settings, 6000., || false)
                .expect("mania");
            assert_eq!(bins.iter().position(|&n| n > 0.), Some(start));
            assert_eq!(bins.iter().rposition(|&n| n > 0.), Some(end - 1));
        }
    }

    #[test]
    fn catch_ignores_showers_and_starts_with_the_second_fruit() {
        let (chart, _) = fixture(2, true);
        let chart = chart.replace("64,192,1000,1,0", "64,192,1000,128,0,1100:0:0:0:0:");
        let chart = crate::beatmap(chart.as_bytes()).expect("opening hold");
        assert_eq!(anchor(&chart, GameMode::Catch), Some(1400.));
    }

    #[test]
    fn invalid_or_cancelled_requests_do_not_produce_graphs() {
        let (chart, mut input) = fixture(1, false);
        let chart = chart.as_bytes();
        assert_eq!(
            difficulty_timeline(chart, &input.settings, 0., || false),
            Err(Error::Limit)
        );
        assert_eq!(
            difficulty_timeline(chart, &input.settings, 2000., || true),
            Err(Error::Cancelled)
        );
        input.settings.mode = 0;
        assert_eq!(
            difficulty_timeline(chart, &input.settings, 2000., || false),
            Err(Error::Invalid)
        );
    }
}
