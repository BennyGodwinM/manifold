use glam::{DMat4, DVec3};

/// Display mesh of one level of detail of a shape.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshData {
    /// Vertex positions in shape-local coordinates.
    pub positions: Vec<[f32; 3]>,
    /// One normal per position.
    pub normals: Vec<[f32; 3]>,
    /// Triangle list.
    pub indices: Vec<u32>,
    /// Line list, two points per segment.
    pub edge_lines: Vec<[f32; 3]>,
}

impl MeshData {
    /// Repairs inconsistent data so it is always safe to upload: pads or cuts
    /// normals to the number of positions, drops triangles that index past the
    /// end and drops a dangling edge point. Returns `true` if anything changed.
    pub(crate) fn sanitize(&mut self) -> bool {
        let vertices = self.positions.len();
        let mut changed =
            self.normals.len() != vertices || !self.edge_lines.len().is_multiple_of(2);
        self.normals.resize(vertices, [0.0, 0.0, 1.0]);
        self.edge_lines.truncate(self.edge_lines.len() / 2 * 2);

        let in_range = |t: &[u32]| t.iter().all(|&i| (i as usize) < vertices);
        if !self.indices.len().is_multiple_of(3) || !in_range(&self.indices) {
            changed = true;
            self.indices = self
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|t| in_range(*t))
                .flatten()
                .copied()
                .collect();
        }
        changed
    }
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    /// Smallest corner.
    pub min: DVec3,
    /// Largest corner.
    pub max: DVec3,
}

impl Bounds {
    /// Box spanned by two opposite corners, in any order.
    pub fn new(a: DVec3, b: DVec3) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Smallest box holding all points, or `None` if there are none.
    pub fn from_points(points: impl IntoIterator<Item = DVec3>) -> Option<Self> {
        points
            .into_iter()
            .map(|p| Self { min: p, max: p })
            .reduce(Self::union)
    }

    /// Middle of the box.
    pub fn center(self) -> DVec3 {
        (self.min + self.max) * 0.5
    }

    /// Half of the size along each axis.
    pub fn half_extent(self) -> DVec3 {
        (self.max - self.min) * 0.5
    }

    /// Smallest box holding both.
    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The eight corners.
    pub fn corners(self) -> [DVec3; 8] {
        std::array::from_fn(|i| {
            DVec3::new(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            )
        })
    }

    /// Box around this box after an affine transform.
    pub fn transformed(self, m: &DMat4) -> Self {
        let center = m.transform_point3(self.center());
        let h = self.half_extent();
        let half = m.x_axis.truncate().abs() * h.x
            + m.y_axis.truncate().abs() * h.y
            + m.z_axis.truncate().abs() * h.z;
        Self {
            min: center - half,
            max: center + half,
        }
    }
}
