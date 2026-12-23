//! The demonstration part of `--demo`: one of each primitive, in millimetres.

/// Block sides.
pub const BLOCK: [f64; 3] = [70.0, 50.0, 40.0];
/// Radius and height.
pub const CYLINDER: [f64; 2] = [28.0, 60.0];
/// Bottom radius, top radius, height.
pub const CONE: [f64; 3] = [34.0, 10.0, 60.0];
pub const SPHERE: f64 = 32.0;
/// Ring and tube radius.
pub const TORUS: [f64; 2] = [30.0, 11.0];
/// Outline of the L in the XY plane, and its height.
pub const PRISM: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [70.0, 0.0],
    [70.0, 22.0],
    [24.0, 22.0],
    [24.0, 60.0],
    [0.0, 60.0],
];
pub const PRISM_HEIGHT: f64 = 30.0;
/// Distance between neighbouring shapes.
pub const PITCH: f64 = 110.0;
/// Shapes per row.
pub const COLUMNS: usize = 3;
