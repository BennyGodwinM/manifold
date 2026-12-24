//! Documented iteration and size limits.
//!
//! These bound work and memory; they are not geometric tolerances.

/// Highest accepted NURBS degree.
pub const MAX_DEGREE: usize = 25;
/// Most panels split by one adaptive quadrature of arc length.
pub const MAX_PANELS: usize = 4096;
/// Deepest quadtree subdivision used for surface areas.
pub const MAX_AREA_DEPTH: usize = 12;
/// Most cells subdivided while integrating one surface area.
pub const MAX_AREA_CELLS: usize = 20_000;
/// Most points or grid divisions produced by display estimates.
pub const MAX_GRID: usize = 4096;
/// Factor applied to `f64::EPSILON` to bound rounding noise when deciding
/// whether a solved parameter is on a domain edge or
/// a computed derivative is zero.
pub const ROUNDING_ULPS: f64 = 1024.0;

/// Effort spent by the iterative searches: closest points on NURBS geometry and
/// intersections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SolveOptions {
    /// Newton / bisection steps per starting point.
    pub max_iterations: usize,
    /// Minimum samples per knot span of a curve (at least twice the order is used).
    pub curve_samples: usize,
    /// Samples per knot span and direction of a surface (at least the order is used).
    pub surface_samples: usize,
    /// Most starting points refined, best first.
    pub max_candidates: usize,
    /// Deepest subdivision of an intersection search.
    pub max_depth: usize,
    /// Most cells one intersection search may visit.
    pub max_cells: usize,
    /// Most nodes one marched surface intersection piece may have (also
    /// bounded by `max_cells`).
    pub max_march_nodes: usize,
}

impl Default for SolveOptions {
    /// 100 iterations, 16 curve samples, 8 surface samples, 24 candidates,
    /// subdivision depth 80, 400 000 cells and 100 000 march nodes.
    fn default() -> Self {
        Self {
            max_iterations: 100,
            curve_samples: 16,
            surface_samples: 8,
            max_candidates: 24,
            max_depth: 80,
            max_cells: 400_000,
            max_march_nodes: 100_000,
        }
    }
}
