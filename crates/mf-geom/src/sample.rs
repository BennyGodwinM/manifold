//! Best-first adaptive subdivision for display polylines.

use std::collections::BinaryHeap;

use mf_math::Interval;

use crate::limits::MAX_GRID;

struct Item {
    excess: f64,
    index: usize,
}

impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == std::cmp::Ordering::Equal
    }
}
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        // Worst first; ties go to the earliest created segment.
        self.excess
            .total_cmp(&o.excess)
            .then_with(|| o.index.cmp(&self.index))
    }
}

/// Splits segments, worst first, until each meets the limits or `max_points`
/// is reached. `measure` returns `(chord deviation, turning angle, chord
/// length)`; turning above a right angle is ignored once a segment is within the
/// chord limit in size (so cusps terminate). Returns the sorted parameters.
pub(crate) fn refine<S>(
    initial: Vec<S>,
    range: Interval,
    (chord, angle, max_points): (f64, f64, usize),
    ends: impl Fn(&S) -> (f64, f64),
    measure: impl Fn(&S) -> (f64, f64, f64),
    split: impl Fn(S) -> (S, S),
) -> Vec<f64> {
    if !(chord > 0.0 && angle > 0.0 && max_points >= 2) || range.lo >= range.hi {
        return vec![range.lo, range.hi];
    }
    let mut params: Vec<f64> = initial.iter().map(|s| ends(s).0).collect();
    params.push(range.hi);
    if params.len() > max_points {
        let n = params.len() - 1;
        return (0..max_points)
            .map(|i| params[i * n / (max_points - 1)])
            .collect();
    }
    let max_points = max_points.min(MAX_GRID * MAX_GRID);
    let excess = |s: &S| {
        let (deviation, turn, length) = measure(s);
        let cusp = turn > std::f64::consts::FRAC_PI_2;
        let turn = if cusp && length <= chord && deviation <= chord {
            0.0
        } else {
            turn / angle
        };
        (deviation / chord).max(turn)
    };
    let mut segments: Vec<Option<S>> = Vec::new();
    let mut heap = BinaryHeap::new();
    for s in initial {
        let e = excess(&s);
        if e > 1.0 {
            heap.push(Item {
                excess: e,
                index: segments.len(),
            });
        }
        segments.push(Some(s));
    }
    while params.len() < max_points {
        let Some(item) = heap.pop() else { break };
        let Some(s) = segments[item.index].take() else {
            continue;
        };
        let (a, b) = ends(&s);
        let mid = 0.5 * a + 0.5 * b;
        if !(mid > a && mid < b) {
            continue;
        }
        let (l, r) = split(s);
        params.push(mid);
        for part in [l, r] {
            let e = excess(&part);
            if e > 1.0 {
                heap.push(Item {
                    excess: e,
                    index: segments.len(),
                });
            }
            segments.push(Some(part));
        }
    }
    params.sort_by(f64::total_cmp);
    params.dedup();
    params
}
