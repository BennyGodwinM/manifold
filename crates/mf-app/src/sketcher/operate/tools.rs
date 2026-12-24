//! Corner, chamfer, mirror and transform.

use super::*;

/// Keeps the division finite as the pointer reaches the far end.
const SMALLEST_SHARE: f64 = 1e-3;

impl Operation {
    pub(super) fn corner(
        &self,
        model: &Model,
        at: DVec2,
        reach: f64,
        locks: &Locks,
        c: &Choices,
    ) -> Outcome {
        if self.picks.len() < 2 {
            let point = element(model, at, reach).filter(|&id| model.sketch.point(id).is_ok());
            if let Some(picks) = point.and_then(|p| corner_at(model, p)) {
                return self.taking(|n| n.picks = picks.to_vec());
            }
            return match curve(model, at, reach).filter(|&id| leg(model, id)) {
                Some(id) if self.picks.iter().all(|p| p.0 != id) => {
                    self.taking(|n| n.picks.push((id, at)))
                }
                _ => Outcome::Nothing,
            };
        }
        let [(a, _), (b, _)] = [self.picks[0], self.picks[1]];
        let found = vertex(model, &self.picks);
        let away = found.map_or(0.0, |(v, _)| v.distance(at));
        if self.op == Op::Corner {
            let cursor = found.map_or(0.0, |(_, angle)| {
                // The radius whose arc passes under the pointer.
                let half = (angle / 2.0).sin();
                away * half / (1.0 - half).max(SMALLEST_SHARE)
            });
            let radius = locks.get(Field::Radius).unwrap_or(cursor);
            let trim = match c.corner_trim.as_str() {
                "first" => "first",
                "none" => "neither",
                _ => "all",
            };
            return Outcome::Run(vec![
                json!({"op": "fillet", "a": a, "b": b, "radius": radius, "trim": trim}),
            ]);
        }
        let d1 = locks.get(Field::Length).unwrap_or(away);
        let d2 = if c.two_lengths {
            locks.get(Field::Second).unwrap_or(d1)
        } else {
            let alpha = locks
                .get(Field::Angle)
                .unwrap_or_else(|| c.chamfer_angle.to_radians());
            let theta = found.map_or(std::f64::consts::FRAC_PI_2, |f| f.1);
            d1 * alpha.sin() / (theta + alpha).sin()
        };
        Outcome::Run(vec![
            json!({"op": "chamfer", "a": a, "b": b, "d1": d1, "d2": d2}),
        ])
    }

    pub(super) fn mirror(&self, model: &Model, at: DVec2, reach: f64, c: &Choices) -> Outcome {
        if self.set.is_empty() {
            return match element(model, at, reach) {
                Some(id) => self.taking(|n| n.set = vec![id]),
                None => Outcome::Nothing,
            };
        }
        let axis = curve(model, at, reach)
            .filter(|&id| matches!(geometry(model, id), Some(Geometry::Line { .. })));
        let Some(axis) = axis else {
            return Outcome::Nothing;
        };
        let set: Vec<EntityId> = self.set.iter().copied().filter(|&e| e != axis).collect();
        if set.is_empty() {
            return Outcome::Nothing;
        }
        Outcome::Run(vec![if self.op == Op::Mirror {
            json!({"op": "mirror", "entities": set, "axis": axis,
                   "keep_symmetry": c.mirror_symmetry})
        } else {
            json!({"op": "mirror_move", "entities": set, "axis": axis})
        }])
    }

    pub(super) fn transform(
        &self,
        model: &Model,
        at: DVec2,
        reach: f64,
        locks: &Locks,
        c: &Choices,
    ) -> Outcome {
        if self.set.is_empty() {
            return match element(model, at, reach) {
                Some(id) => self.taking(|n| n.set = vec![id]),
                None => Outcome::Nothing,
            };
        }
        // A picked point is used exactly.
        let exact = element(model, at, reach)
            .and_then(|id| model.point(id))
            .unwrap_or(at);
        let Some(&base) = self.anchors.first() else {
            return self.taking(|n| n.anchors.push(exact));
        };
        let set = &self.set;
        let copies = locks
            .get(Field::Copies)
            .map_or(1, |n| n.round().clamp(1.0, 500.0) as u32);
        match self.op {
            Op::Translate => {
                let cursor = exact - base;
                let length = locks.get(Field::Length).unwrap_or_else(|| cursor.length());
                let angle = locks.get(Field::Angle).unwrap_or_else(|| cursor.to_angle());
                let by = DVec2::from_angle(angle) * length;
                Outcome::Run(if c.duplicate {
                    (1..=copies)
                        .map(|i| {
                            json!({"op": "translate_copy", "entities": set, "by": by * f64::from(i)})
                        })
                        .collect()
                } else {
                    vec![json!({"op": "translate", "entities": set, "by": by})]
                })
            }
            Op::Rotate => {
                let typed = locks.get(Field::Angle);
                let angle = match (typed, self.anchors.get(1)) {
                    (Some(angle), _) => angle,
                    (None, Some(&from)) => (from - base).angle_to(exact - base),
                    (None, None) => return self.taking(|n| n.anchors.push(exact)),
                };
                Outcome::Run(vec![if c.duplicate {
                    json!({"op": "rotate_copy", "entities": set, "center": base,
                           "count": copies, "angle": angle})
                } else {
                    json!({"op": "rotate", "entities": set, "center": base, "angle": angle})
                }])
            }
            _ => {
                let factor = match (locks.get(Field::Factor), self.anchors.get(1)) {
                    (Some(factor), _) => factor,
                    (None, Some(&from)) => exact.distance(base) / from.distance(base),
                    (None, None) => return self.taking(|n| n.anchors.push(exact)),
                };
                Outcome::Run(if c.duplicate {
                    (1..=copies)
                        .map(|i| {
                            json!({"op": "scale_copy", "entities": set, "center": base,
                                   "factor": factor.powi(i as i32)})
                        })
                        .collect()
                } else {
                    vec![json!({"op": "scale", "entities": set, "center": base, "factor": factor})]
                })
            }
        }
    }
}
