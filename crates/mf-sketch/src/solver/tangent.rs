//! Finds where two tangent curves are already joined by shared or coincident
//! points. There the plain distance condition is degenerate, and the condition
//! is written at the joint instead.

use std::collections::{BTreeMap, BTreeSet};

use crate::constraint::ConstraintKind;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::Sketch;

pub(crate) struct Contacts {
    /// Representative of each point joined to others.
    parent: BTreeMap<EntityId, EntityId>,
    /// (point representative, curve) for point-on-curve constraints.
    on: BTreeSet<(EntityId, EntityId)>,
}

impl Contacts {
    pub fn new(s: &Sketch) -> Self {
        let mut c = Contacts {
            parent: BTreeMap::new(),
            on: BTreeSet::new(),
        };
        let is_point = |id| {
            s.entity(id)
                .is_ok_and(|e| matches!(e.geometry, Geometry::Point { .. }))
        };
        let pairs: Vec<(EntityId, EntityId)> = s
            .constraints()
            .filter_map(|(_, k)| match k.kind {
                ConstraintKind::Coincident { a, b } => Some((a, b)),
                _ => None,
            })
            .collect();
        for &(a, b) in &pairs {
            if is_point(a) && is_point(b) {
                let (ra, rb) = (c.root(a), c.root(b));
                if ra != rb {
                    c.parent.insert(ra.max(rb), ra.min(rb));
                }
            }
        }
        for &(a, b) in &pairs {
            if is_point(a) != is_point(b) {
                let (p, curve) = if is_point(a) { (a, b) } else { (b, a) };
                let root = c.root(p);
                c.on.insert((root, curve));
            }
        }
        c
    }

    fn root(&self, mut p: EntityId) -> EntityId {
        while let Some(&q) = self.parent.get(&p) {
            p = q;
        }
        p
    }

    fn ends(s: &Sketch, id: EntityId) -> Result<Vec<EntityId>, SketchError> {
        Ok(match s.entity(id)?.geometry {
            Geometry::Line { start, end } | Geometry::Arc { start, end, .. } => vec![start, end],
            _ => Vec::new(),
        })
    }

    /// Point at which a line and a circle or arc meet by construction.
    pub fn line_and_round(
        &self,
        s: &Sketch,
        line: EntityId,
        round: EntityId,
    ) -> Result<Option<EntityId>, SketchError> {
        let arc = Self::ends(s, round)?;
        for p in Self::ends(s, line)? {
            let r = self.root(p);
            if let Some(&q) = arc.iter().find(|&&q| self.root(q) == r) {
                return Ok(Some(q));
            }
            if self.on.contains(&(r, round)) {
                return Ok(Some(p));
            }
        }
        // A free point constrained onto both: the two crossings have merged
        // there, and only the condition at the joint is regular.
        for &(p, curve) in &self.on {
            if curve == line && self.on.contains(&(p, round)) {
                return Ok(Some(p));
            }
        }
        Ok(arc
            .into_iter()
            .find(|&q| self.on.contains(&(self.root(q), line))))
    }

    /// Point at which two circles or arcs meet by construction.
    pub fn rounds(
        &self,
        s: &Sketch,
        a: EntityId,
        b: EntityId,
    ) -> Result<Option<EntityId>, SketchError> {
        let (ea, eb) = (Self::ends(s, a)?, Self::ends(s, b)?);
        for &p in &ea {
            let r = self.root(p);
            if eb.iter().any(|&q| self.root(q) == r) || self.on.contains(&(r, b)) {
                return Ok(Some(p));
            }
        }
        if let Some(&q) = eb.iter().find(|&&q| self.on.contains(&(self.root(q), a))) {
            return Ok(Some(q));
        }
        // A free point constrained onto both curves.
        for &(p, curve) in &self.on {
            if curve == a && self.on.contains(&(p, b)) {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
}
