//! Optional evidence for a bounded opening excerpt of each verified soundtrack.
//! This pass never consumes check budgets or changes a finding.
use super::{Budget, Decode, Failure, decode};
use serde::Serialize;
use std::{f64::consts::TAU, sync::Arc};
use symphonia::core::dsp::{complex::Complex, fft::Fft};

const WINDOW: usize = 2048;
pub(super) const MAX_FRAMES: usize = WINDOW * 32;

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub(crate) enum Spectrum {
    Limited,
    Unavailable,
    TooShort,
    Measured {
        rate: u32,
        frames: usize,
        window: usize,
        peak: Option<f64>,
        // Lower and upper band edges in Hz, percentage of non-DC power.
        bands: Vec<[f64; 3]>,
    },
}

pub(super) struct Inspector<'a> {
    attempts: usize,
    budget: Budget<'a>,
}

impl<'a> Inspector<'a> {
    pub(super) fn new(cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            attempts: 8,
            budget: Budget {
                remaining: 2_097_152,
                packets: 1024,
                cancelled,
            },
        }
    }

    // The normal track check already verified the input length and 16 MiB ceiling.
    pub(super) fn analyze(&mut self, bytes: &Arc<[u8]>) -> Spectrum {
        if self.attempts == 0
            || self.budget.packets == 0
            || self.budget.remaining == 0
            || (self.budget.cancelled)()
        {
            return Spectrum::Limited;
        }
        self.attempts -= 1;
        let mut samples = Vec::new();
        match decode(
            Arc::clone(bytes),
            Decode::Spectrum(&mut samples),
            &mut self.budget,
        ) {
            Ok(track) => measure(
                &samples,
                track.channels,
                track.sample_rate,
                self.budget.cancelled,
            ),
            Err(Failure::Limit) => Spectrum::Limited,
            Err(_) => Spectrum::Unavailable,
        }
    }
}

fn measure(samples: &[f32], channels: usize, rate: u32, cancelled: &dyn Fn() -> bool) -> Spectrum {
    let windows = samples.chunks_exact(WINDOW * channels);
    let frames = windows.len() * WINDOW;
    if frames == 0 {
        return Spectrum::TooShort;
    }
    let taper: Vec<_> = (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / WINDOW as f64).cos())
        .collect();
    let mut fft = Fft::new(WINDOW);
    let mut input = vec![Complex::default(); WINDOW];
    let mut power = vec![0_f64; WINDOW / 2 + 1];
    for window in windows {
        if cancelled() {
            return Spectrum::Limited;
        }
        // Sum channel power after transforming each one. Opposite phases must not cancel.
        for channel in 0..channels {
            let values = window[channel..]
                .iter()
                .step_by(channels)
                .map(|&v| f64::from(v));
            let mean = values.clone().sum::<f64>() / WINDOW as f64;
            for ((bin, weight), value) in input.iter_mut().zip(&taper).zip(values) {
                *bin = Complex::new(((value - mean) * weight) as f32, 0.);
            }
            fft.fft_inplace(&mut input);
            for (i, (sum, bin)) in power.iter_mut().zip(&input).enumerate().skip(1) {
                // Fold the negative frequencies onto the positive ones, except Nyquist.
                let factor = if i == WINDOW / 2 { 1. } else { 2. };
                *sum += factor * (f64::from(bin.re).powi(2) + f64::from(bin.im).powi(2));
            }
        }
    }
    let total = power.iter().sum::<f64>();
    if !total.is_finite() {
        return Spectrum::Unavailable;
    }
    let step = f64::from(rate) / WINDOW as f64;
    let peak = power
        .iter()
        .enumerate()
        .filter(|(_, value)| **value > 0.)
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(i, _)| i as f64 * step);
    let nyquist = f64::from(rate) / 2.;
    let mut bands = Vec::with_capacity(6);
    let mut low = 0.;
    let mut bins = power.iter().enumerate().skip(1).peekable();
    for edge in [120_f64, 500., 2000., 8000., 16000., nyquist] {
        let high = edge.min(nyquist);
        let mut sum = 0.;
        while let Some((_, value)) =
            bins.next_if(|(i, _)| *i as f64 * step < high || high >= nyquist)
        {
            sum += *value;
        }
        let share = if total > 0. { 100. * sum / total } else { 0. };
        bands.push([low, high, share]);
        if high >= nyquist {
            break;
        }
        low = high;
    }
    Spectrum::Measured {
        rate,
        frames,
        window: WINDOW,
        peak,
        bands,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_charges_invalid_inputs_and_honors_cancellation() {
        let data: Arc<[u8]> = Arc::from(&b"bad"[..]);
        let mut inspector = Inspector::new(&|| false);
        for _ in 0..8 {
            assert!(matches!(inspector.analyze(&data), Spectrum::Unavailable));
        }
        assert!(matches!(inspector.analyze(&data), Spectrum::Limited));
        assert!(matches!(
            measure(&[0.; WINDOW], 1, 8000, &|| true),
            Spectrum::Limited
        ));
    }
}
