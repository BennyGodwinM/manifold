//! Testing solids against the pointer: vertices win over edges, edges over
//! faces, and what is hidden behind a face does not count.

use std::sync::Arc;

use egui::{Pos2, Rect, Vec2};
use glam::{DMat4, DVec2, DVec3};
use mf_doc::NodeId;
use mf_render::{Camera, Ray};
use mf_topo::name::SubShapeName;

use super::{Filter, Pickable, Placed, SubElement};

/// A ray and a triangle whose determinant is this small are parallel: the
/// round-off of the products.
const PARALLEL_RAY: f64 = 1e-12;
/// Slack in barycentric coordinates so that a ray through a shared edge hits
/// one of the two triangles despite round-off.
const EDGE_SLACK: f64 = 1e-9;

/// How far behind a face, as a share of the viewing distance, a point on it
/// may seem to be before it counts as hidden.
const DEPTH_SLACK: f64 = 2e-3;

/// The camera over the viewport rectangle.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub camera: Camera,
    matrix: DMat4,
    pub rect: Rect,
}

impl View {
    pub fn new(camera: Camera, rect: Rect) -> Self {
        let aspect = f64::from(rect.width()) / f64::from(rect.height()).max(1.0);
        let matrix = camera.projection_matrix(aspect) * camera.view_matrix();
        Self {
            camera,
            matrix,
            rect,
        }
    }

    /// Where a world point is drawn; `None` behind the viewer.
    pub fn screen(&self, p: DVec3) -> Option<Pos2> {
        let clip = self.matrix * p.extend(1.0);
        (clip.w > 0.0).then(|| {
            let x = (clip.x / clip.w + 1.0) / 2.0;
            let y = (1.0 - clip.y / clip.w) / 2.0;
            self.rect.min
                + Vec2::new(
                    (x * f64::from(self.rect.width())) as f32,
                    (y * f64::from(self.rect.height())) as f32,
                )
        })
    }

    /// The point of the segment `a b` drawn a share `t` of the way along it on
    /// screen. In perspective that is not the same share of the way in space.
    fn along(&self, a: DVec3, b: DVec3, t: f64) -> DVec3 {
        let depth = |p: DVec3| (self.matrix * p.extend(1.0)).w;
        let (wa, wb) = (depth(a), depth(b));
        a.lerp(b, t * wa / ((1.0 - t) * wb + t * wa))
    }

    pub fn ray(&self, at: Pos2) -> Ray {
        let pixel = at - self.rect.min;
        self.camera.ray_through_pixel(
            DVec2::new(f64::from(pixel.x), f64::from(pixel.y)),
            DVec2::new(f64::from(self.rect.width()), f64::from(self.rect.height())),
        )
    }

    /// Whether the box of a solid, grown by `margin` points, holds `at`.
    pub fn covers(&self, placed: &Placed, at: Pos2, margin: f32) -> bool {
        let mut area = Rect::NOTHING;
        for corner in placed.corners {
            match self.screen(corner) {
                Some(p) => area.extend_with(p),
                // Partly behind the viewer: test it.
                None => return true,
            }
        }
        area.expand(margin).contains(at)
    }
}

/// Distance along the ray to a triangle.
fn hit(ray: &Ray, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = ray.direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < PARALLEL_RAY {
        return None;
    }
    let s = ray.origin - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = ray.direction.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= -EDGE_SLACK && v >= -EDGE_SLACK && u + v <= 1.0 + EDGE_SLACK).then_some(t)
}

fn point(p: [f32; 3], to: DMat4) -> DVec3 {
    to.transform_point3(DVec3::new(p[0].into(), p[1].into(), p[2].into()))
}

type Near<'a> = [(&'a Placed, Arc<Pickable>)];

/// The nearest face along a ray: distance, solid and place in its face list.
fn nearest_face(ray: &Ray, near: &Near) -> Option<(f64, usize, usize)> {
    let mut best: Option<(f64, usize, usize)> = None;
    for (n, (placed, solid)) in near.iter().enumerate() {
        let mesh = &solid.mesh;
        let at = |i: u32| {
            let p = mesh.positions.get(i as usize)?;
            Some(point(*p, placed.transform))
        };
        for (f, (_, range)) in mesh.face_ranges.iter().enumerate() {
            let indices = mesh
                .indices
                .get(range.start as usize..range.end as usize)
                .unwrap_or(&[]);
            for t in indices.as_chunks::<3>().0 {
                let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else {
                    continue;
                };
                if let Some(d) = hit(ray, [a, b, c])
                    && best.is_none_or(|(b, ..)| d < b)
                {
                    best = Some((d, n, f));
                }
            }
        }
    }
    best
}

fn visible(view: &View, near: &Near, p: DVec3, at: Pos2) -> bool {
    let ray = view.ray(at);
    let depth = (p - ray.origin).dot(ray.direction);
    nearest_face(&ray, near)
        .is_none_or(|(face, ..)| depth <= face + view.camera.distance * DEPTH_SLACK)
}

fn element(placed: &Placed, name: SubShapeName, planar: bool) -> SubElement {
    let feature = match &name {
        SubShapeName::Face(f) => f.origin.feature,
        SubShapeName::Edge(e) => e.faces[0].origin.feature.max(e.faces[1].origin.feature),
        SubShapeName::Vertex(v) => v.faces.iter().map(|f| f.origin.feature).max().unwrap_or(0),
    };
    SubElement {
        owner: placed.owner,
        solid: placed.solid,
        feature: NodeId(feature),
        name,
        planar,
    }
}

/// The nearest point of a segment on screen: its distance from `at` and how
/// far along the segment it is.
fn closest(at: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 {
        ((at - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((a + ab * t).distance(at), t)
}

pub fn pick(view: &View, at: Pos2, radius: f32, filter: Filter, near: &Near) -> Option<SubElement> {
    if filter.vertices
        && let Some(found) = vertex(view, at, radius, near)
    {
        return Some(found);
    }
    if filter.edges
        && let Some(found) = edge(view, at, radius, near)
    {
        return Some(found);
    }
    if !filter.faces {
        return None;
    }
    let (_, n, f) = nearest_face(&view.ray(at), near)?;
    let (placed, solid) = near.get(n)?;
    let face = solid.mesh.face_ranges.get(f)?.0;
    let name = SubShapeName::Face(*solid.names.name_of_face(face)?);
    Some(element(placed, name, solid.planar(face)))
}

fn vertex(view: &View, at: Pos2, radius: f32, near: &Near) -> Option<SubElement> {
    let mut found: Vec<(f32, DVec3, Pos2, SubElement)> = Vec::new();
    for (placed, solid) in near {
        for id in solid.body.vertex_ids() {
            let Some(v) = solid.body.vertex(id) else {
                continue;
            };
            let p = placed.transform.transform_point3(v.point);
            let Some(screen) = view.screen(p) else {
                continue;
            };
            let d = screen.distance(at);
            if d <= radius
                && let Some(name) = solid.names.name_of_vertex(id)
            {
                let name = SubShapeName::Vertex(name.clone());
                found.push((d, p, screen, element(placed, name, false)));
            }
        }
    }
    best_visible(view, near, found)
}

fn edge(view: &View, at: Pos2, radius: f32, near: &Near) -> Option<SubElement> {
    let mut found: Vec<(f32, DVec3, Pos2, SubElement)> = Vec::new();
    for (placed, solid) in near {
        let mesh = &solid.mesh;
        for (id, range) in &mesh.edge_ranges {
            let lines = mesh
                .edge_lines
                .get(range.start as usize..range.end as usize)
                .unwrap_or(&[]);
            let mut best: Option<(f32, DVec3, Pos2)> = None;
            for [a, b] in lines.as_chunks::<2>().0 {
                let (a, b) = (point(*a, placed.transform), point(*b, placed.transform));
                let (Some(sa), Some(sb)) = (view.screen(a), view.screen(b)) else {
                    continue;
                };
                let (d, t) = closest(at, sa, sb);
                if d <= radius && best.is_none_or(|(b, ..)| d < b) {
                    best = Some((d, view.along(a, b, t.into()), sa + (sb - sa) * t));
                }
            }
            if let Some((d, p, screen)) = best
                && let Some(name) = solid.names.name_of_edge(*id)
            {
                let name = SubShapeName::Edge(name.clone());
                found.push((d, p, screen, element(placed, name, false)));
            }
        }
    }
    best_visible(view, near, found)
}

/// The closest on screen that no face hides; of equals, the nearest.
fn best_visible(
    view: &View,
    near: &Near,
    mut found: Vec<(f32, DVec3, Pos2, SubElement)>,
) -> Option<SubElement> {
    let forward = view.camera.forward();
    found.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.dot(forward).total_cmp(&b.1.dot(forward)))
    });
    found
        .into_iter()
        .find(|(_, p, screen, _)| visible(view, near, *p, *screen))
        .map(|f| f.3)
}

pub fn all(filter: Filter, near: &Near) -> Vec<SubElement> {
    let mut out = Vec::new();
    for (placed, solid) in near {
        if filter.faces {
            for (face, _) in &solid.mesh.face_ranges {
                if let Some(name) = solid.names.name_of_face(*face) {
                    let name = SubShapeName::Face(*name);
                    out.push(element(placed, name, solid.planar(*face)));
                }
            }
        }
        if filter.edges {
            for (edge, _) in &solid.mesh.edge_ranges {
                if let Some(name) = solid.names.name_of_edge(*edge) {
                    out.push(element(placed, SubShapeName::Edge(name.clone()), false));
                }
            }
        }
        if filter.vertices {
            for id in solid.body.vertex_ids() {
                if let Some(name) = solid.names.name_of_vertex(id) {
                    out.push(element(placed, SubShapeName::Vertex(name.clone()), false));
                }
            }
        }
    }
    out
}
