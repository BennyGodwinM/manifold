//! Offset of a chain or closed loop of lines and arcs.

use std::collections::BTreeMap;

use mf_math::{DVec2, Tol};

use super::offset_chain::{chain, offset_closed, offset_open};
use super::offset_elem::{Elem, signed_area};
use super::{CornerJoin, EditOptions, EditReport, Side};
use crate::constraint::ConstraintKind as K;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, positive};

impl Sketch {
    /// Adds the offset of a connected chain (or closed loop) of lines and
    /// arcs, or of one circle, `distance` to one side. Corners are extended or
    /// trimmed to meet; `join` chooses the outside ones. Parts of a closed
    /// result nearer than `distance` to the original are cut away. Lines stay
    /// parallel to their originals and arcs share their centres.
    #[allow(clippy::too_many_arguments)]
    pub fn offset(
        &mut self,
        entities: &[EntityId],
        distance: f64,
        side: Side,
        join: CornerJoin,
        tol: &Tol,
        o: &EditOptions,
    ) -> Result<EditReport, SketchError> {
        positive(distance)?;
        if distance <= tol.linear {
            return Err(SketchError::Operation("the offset distance is too small"));
        }
        self.transact(tol, o, |s, _| {
            if let [only] = *entities
                && let Geometry::Circle { center, radius } = s.entity(only)?.geometry
            {
                let r = match side {
                    Side::Inward => radius - distance,
                    Side::Outward => radius + distance,
                    // A circle runs counter-clockwise: left is inside.
                    Side::Left => radius - distance,
                    Side::Right => radius + distance,
                };
                if r <= tol.linear {
                    return Err(SketchError::Operation("the offset collapses"));
                }
                s.add_like(Geometry::Circle { center, radius: r }, only)?;
                return Ok(());
            }
            let (elems, closed) = chain(s, entities, tol)?;
            let left = match side {
                Side::Left => 1.0,
                Side::Right => -1.0,
                Side::Inward | Side::Outward if !closed => {
                    return Err(SketchError::Operation("the chain is not closed"));
                }
                Side::Inward => signed_area(&elems).signum(),
                Side::Outward => -signed_area(&elems).signum(),
            };
            let loops = if closed {
                offset_closed(&elems, left * distance, join, tol, o)?
            } else {
                vec![offset_open(&elems, left * distance, join, tol, o)?]
            };
            s.emit(&loops, closed, tol)
        })
    }

    /// Adds the entities of the offset result.
    fn emit(&mut self, loops: &[Vec<Elem>], closed: bool, tol: &Tol) -> Result<(), SketchError> {
        // Points made or reused, by position.
        let mut made: Vec<(DVec2, EntityId)> = Vec::new();
        let mut centres: BTreeMap<usize, EntityId> = BTreeMap::new();
        for list in loops {
            let first = made.len();
            for (i, e) in list.iter().enumerate() {
                let [from, to] = e.ends();
                let mut point = |s: &mut Sketch, p: DVec2| -> Result<EntityId, SketchError> {
                    let near = |q: &(DVec2, EntityId)| q.0.distance(p) <= 4.0 * tol.linear;
                    // Only the neighbours share points, so touching loops and
                    // the two ends of an open chain stay apart.
                    let last = made.len().saturating_sub(2).max(first);
                    let found = made[last..]
                        .iter()
                        .find(|q| near(q))
                        .or_else(|| {
                            (closed && i + 1 == list.len())
                                .then(|| made[first..].first().filter(|q| near(q)))
                                .flatten()
                        })
                        .map(|q| q.1);
                    match found {
                        Some(id) => Ok(id),
                        None => {
                            let id = s.new_point(p)?;
                            made.push((p, id));
                            Ok(id)
                        }
                    }
                };
                let (start, end) = (point(self, from)?, point(self, to)?);
                if start == end {
                    return Err(SketchError::Operation("the offset collapses"));
                }
                match e.arc_data() {
                    None => match e.source {
                        Some(src) => {
                            let new = self.add_like(Geometry::Line { start, end }, src)?;
                            self.add_constraint(K::Parallel { a: src, b: new })?;
                        }
                        None => {
                            self.add_line(start, end)?;
                        }
                    },
                    Some((c, ccw)) => {
                        let center = match (e.center_point, centres.get(&e.key)) {
                            (Some(p), _) => p,
                            (None, Some(&p)) => p,
                            (None, None) => {
                                let p = self.new_point(c)?;
                                centres.insert(e.key, p);
                                p
                            }
                        };
                        let g = Geometry::Arc {
                            center,
                            start,
                            end,
                            ccw,
                        };
                        match e.source {
                            Some(src) => self.add_like(g, src)?,
                            None => self.add_geometry(g)?,
                        };
                    }
                }
            }
        }
        Ok(())
    }
}
