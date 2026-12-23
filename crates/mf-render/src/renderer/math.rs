//! Depth ranges, instance data and colour conversion.

use super::*;

pub(super) fn depth_range(bounds: Bounds, eye: DVec3, forward: DVec3) -> (f64, f64) {
    let center = (bounds.center() - eye).dot(forward);
    let radius = bounds.half_extent().dot(forward.abs());
    (center - radius, center + radius)
}

pub(super) fn merge_range(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        (a, b) => a.or(b),
    }
}

pub(super) fn gpu_instance(instance: &Instance, eye: DVec3) -> GpuInstance {
    let m = instance.transform;
    let t = m.w_axis.truncate() - eye;
    let style = instance.style;
    GpuInstance {
        rows: std::array::from_fn(|i| {
            [
                m.x_axis[i] as f32,
                m.y_axis[i] as f32,
                m.z_axis[i] as f32,
                t[i] as f32,
            ]
        }),
        color: style.color,
        ids: [
            style.pick_id,
            u32::from(style.selected) | (u32::from(style.highlighted) << 1),
        ],
    }
}

/// sRGB to linear, as an opaque RGBA value.
pub(super) fn linear(c: [f32; 3]) -> [f32; 4] {
    let [r, g, b] = c.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, 1.0]
}
