//! Optional test controller. Only accepts bounded clock updates, never paths or frames.
use std::io::{self, BufRead, Read};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

#[derive(Clone, Copy)]
struct Sample {
    seq: u64,
    time: f64,
    rate: f64,
    end: f64,
    at: Instant,
}
impl Sample {
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split_ascii_whitespace();
        let seq = fields.next()?.parse().ok()?;
        let time: f64 = fields.next()?.parse().ok()?;
        let rate: f64 = fields.next()?.parse().ok()?;
        let end: f64 = fields.next()?.parse().ok()?;
        if !(0.0..=86_400_000.0).contains(&end)
            || fields.next().is_some()
            || !(-60000.0..=86_400_000.0).contains(&time)
            || !(0.0..=4.0).contains(&rate)
        {
            return None;
        }
        Some(Self {
            seq,
            time,
            rate,
            end,
            at: Instant::now(),
        })
    }
}
#[derive(Default)]
pub struct Clock(Option<Arc<Mutex<Option<Sample>>>>);
impl Clock {
    pub fn attach(&mut self, stop: Arc<AtomicBool>) {
        let latest = Arc::new(Mutex::new(None::<Sample>));
        self.0 = Some(latest.clone());
        std::thread::spawn(move || {
            let mut input = io::stdin().lock();
            let mut line = String::new();
            while !stop.load(Ordering::Acquire) {
                line.clear();
                if !matches!(input.by_ref().take(128).read_line(&mut line), Ok(1..=127))
                    || !line.ends_with('\n')
                {
                    break;
                }
                let Some(sample) = Sample::parse(&line) else {
                    break;
                };
                let Ok(mut slot) = latest.lock() else { break };
                if slot.is_none_or(|prior| sample.seq > prior.seq) {
                    *slot = Some(sample);
                }
            }
            stop.store(true, Ordering::Release);
        });
    }
    pub fn controlled(&self) -> bool {
        self.0.is_some()
    }
    pub fn time(&self, start: Instant, begin: f64) -> f64 {
        if let Some(slot) = &self.0 {
            return slot.lock().ok().and_then(|v| *v).map_or(begin, |s| {
                (s.time + s.at.elapsed().as_secs_f64().min(0.5) * 1000. * s.rate).min(s.end)
            });
        }
        begin + start.elapsed().as_secs_f64() * 1000.
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls() {
        assert!(Sample::parse("1 226959 0 241000").is_some());
        assert!(Sample::parse("2 230662 1.5 241000").is_some());
        for bad in [
            "1 NaN 0 20",
            "1 0 inf 100",
            "1 0 5 20",
            "0 1 -1 30",
            "4 5 0 unexpected",
            "",
        ] {
            assert!(Sample::parse(bad).is_none());
        }
    }
}
