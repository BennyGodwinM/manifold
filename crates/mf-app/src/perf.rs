//! Frame timing: the figures of the statistics overlay.

use std::time::Instant;

/// The unit of the frame timings.
const MS_PER_S: f64 = 1e3;

/// Times of the frame before the one being drawn, in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameTimes {
    /// Commands, egui layout and the viewport's render submission.
    pub ui_ms: f64,
    /// The whole frame as eframe measures it: the above plus tessellation and
    /// painting, without waiting for vertical sync. `None` without a window.
    pub full_ms: Option<f64>,
}

impl FrameTimes {
    /// Ends the measurement started at `start`.
    pub fn finish(&mut self, start: Instant) {
        self.ui_ms = start.elapsed().as_secs_f64() * MS_PER_S;
    }
}

/// Mean, 95th percentile and largest of the samples.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct Summary {
    pub mean: f64,
    pub p95: f64,
    pub max: f64,
}

impl Summary {
    pub fn of(samples: &[f64]) -> Self {
        let mut sorted = samples.to_vec();
        sorted.sort_by(f64::total_cmp);
        let Some(&max) = sorted.last() else {
            return Self::default();
        };
        let at = (sorted.len() * 95).div_ceil(100).saturating_sub(1);
        Self {
            mean: sorted.iter().sum::<f64>() / sorted.len() as f64,
            p95: sorted.get(at).copied().unwrap_or(max),
            max,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_of_samples() {
        let samples: Vec<f64> = (1..=100).rev().map(f64::from).collect();
        let s = Summary::of(&samples);
        assert_eq!((s.mean, s.p95, s.max), (50.5, 95.0, 100.0));
        assert_eq!(Summary::of(&[]), Summary::default());
    }
}
