//! Painting the sketch over the rendered picture: dimmed solids, grid, curves
//! by state, the tool preview and the snap glyph.

use egui::{Color32, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use mf_math::DVec2;
use mf_sketch::{EntityId, Sketch};

use super::annot;
use super::extra::Mode;
use super::model::{Curve, State, shapes};
use super::plane::Projector;
use super::planned::planned;
use super::snap::{At, Dir, Snap};
use super::{Sketcher, grid_step, options, tolerance};
use crate::layout::Ctx;
use crate::theme::Look;

pub(super) fn screen_line(projector: &Projector, line: &[DVec2]) -> Vec<Pos2> {
    line.iter().filter_map(|&p| projector.screen(p)).collect()
}

/// The part of the plane that the view shows.
fn visible(projector: &Projector) -> Option<(DVec2, DVec2)> {
    let r = projector.rect;
    [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ]
    .into_iter()
    .map(|p| projector.sketch(p))
    .try_fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| {
        let p = p?;
        Some((lo.min(p), hi.max(p)))
    })
}

fn grid(painter: &egui::Painter, cx: &Ctx, projector: &Projector, scale: f64) {
    let look = cx.look;
    let settings = &cx.state.config.settings;
    let Some((lo, hi)) = visible(projector) else {
        return;
    };
    let line = |a: DVec2, b: DVec2, stroke: Stroke| {
        if let (Some(a), Some(b)) = (projector.screen(a), projector.screen(b)) {
            painter.line_segment([a, b], stroke);
        }
    };
    let width = look.s.line.max(1.0);
    if settings.get_bool("sketch.grid.visible").unwrap_or(true) {
        let least = settings
            .get_float("sketch.grid.min_pixels")
            .unwrap_or_default()
            .max(2.0)
            * scale;
        let mut major = settings
            .get_float("sketch.grid.spacing")
            .unwrap_or_default();
        while major > 0.0 && major < least {
            major *= 10.0;
        }
        let minor = grid_step(cx.state);
        let step = if minor >= least { minor } else { major };
        // Never more lines than the screen can tell apart.
        let limit = 2000.0;
        for axis in 0..2usize {
            let (from, to) = ((lo[axis] / step).ceil(), (hi[axis] / step).floor());
            if !(step > 0.0 && to - from < limit) {
                continue;
            }
            let mut i = from;
            while i <= to {
                let at = i * step;
                let on_major = ((at / major) - (at / major).round()).abs() * major < step * 0.5;
                let color = if on_major {
                    look.c.sketch.grid_major
                } else {
                    look.c.sketch.grid
                };
                let (mut a, mut b) = (lo, hi);
                a[axis] = at;
                b[axis] = at;
                line(a, b, Stroke::new(width, color));
                i += 1.0;
            }
        }
    }
    // The sketch axes through the origin.
    let axis = Stroke::new(width * 1.5, look.c.sketch.axis);
    line(DVec2::new(lo.x, 0.0), DVec2::new(hi.x, 0.0), axis);
    line(DVec2::new(0.0, lo.y), DVec2::new(0.0, hi.y), axis);
}

/// The colour of an entity by what it is and how constrained it is.
fn color(look: &Look, k: &Sketcher, id: EntityId, construction: bool) -> Color32 {
    let c = &look.c.sketch;
    let picked = match &k.extra.mode {
        Some(Mode::Constrain(t)) => t.picks.contains(&id),
        Some(Mode::Operate(o)) => o.set.contains(&id) || o.picks.iter().any(|p| p.0 == id),
        None => false,
    };
    if k.selection.contains(&id) || picked || super::edit::tied(k).contains(&id) {
        return c.selected;
    }
    if k.hover == Some(id) {
        return c.hover;
    }
    match k.model.state(id) {
        State::Conflict => c.conflict,
        State::Over => c.over,
        State::Fixed => c.fixed,
        State::Under if construction => c.construction,
        State::Under => c.under,
    }
}

fn curves(
    painter: &egui::Painter,
    look: &Look,
    k: &Sketcher,
    projector: &Projector,
    all: &[Curve],
) {
    let s = look.s.sketch;
    for c in all {
        let line = screen_line(projector, &c.line);
        if line.len() < 2 {
            continue;
        }
        let emphasised = k.selection.contains(&c.id) || k.hover == Some(c.id);
        let width = if emphasised { s.line * 1.7 } else { s.line };
        let stroke = Stroke::new(width, color(look, k, c.id, c.construction));
        if c.construction {
            painter.extend(Shape::dashed_line(&line, stroke, s.dash, s.dash * 0.7));
        } else {
            painter.add(Shape::line(line, stroke));
        }
    }
}

fn points(
    painter: &egui::Painter,
    look: &Look,
    k: &Sketcher,
    projector: &Projector,
    sketch: &Sketch,
    all: &[(EntityId, DVec2)],
) {
    let size = look.s.sketch.point;
    for &(id, p) in all {
        let Some(at) = projector.screen(p) else {
            continue;
        };
        let construction = sketch.entity(id).is_ok_and(|e| e.construction);
        let ink = color(look, k, id, construction);
        let emphasised = k.selection.contains(&id) || k.hover == Some(id);
        let radius = if emphasised { size * 1.6 } else { size };
        painter.circle(
            at,
            radius,
            look.c.viewport_background,
            Stroke::new(look.s.sketch.line, ink),
        );
    }
}

/// The glyph of a snap, drawn beside the pointer's point.
fn snap_glyph(painter: &egui::Painter, look: &Look, at: Pos2, snap: &Snap) {
    let s = look.s.sketch;
    let c = look.c.sketch;
    let half = s.glyph / 2.0;
    let stroke = Stroke::new(s.line, c.snap);
    // A marker on the point itself.
    match snap.at {
        Some(At::Point(_) | At::Centre(_) | At::Origin) => {
            painter.circle_stroke(at, half * 0.9, stroke);
        }
        Some(At::Midpoint(_)) => {
            let p = |x: f32, y: f32| at + Vec2::new(x, y) * half;
            painter.add(Shape::closed_line(
                vec![p(0.0, -1.0), p(0.9, 0.7), p(-0.9, 0.7)],
                stroke,
            ));
        }
        Some(At::Curve(_) | At::Intersection(..) | At::AxisH | At::AxisV) => {
            painter.line_segment([at - Vec2::splat(half), at + Vec2::splat(half)], stroke);
            painter.line_segment(
                [at + Vec2::new(-half, half), at + Vec2::new(half, -half)],
                stroke,
            );
        }
        Some(At::Grid) => {
            painter.rect_stroke(
                Rect::from_center_size(at, Vec2::splat(half)),
                0.0,
                stroke,
                StrokeKind::Middle,
            );
        }
        None => {}
    }
    let word = match (snap.at, snap.dir) {
        (_, Some(Dir::Horizontal)) => "H",
        (_, Some(Dir::Vertical)) => "V",
        (_, Some(Dir::Parallel(_))) => "//",
        (_, Some(Dir::Perpendicular(_))) => "\u{22a5}",
        (_, Some(Dir::Tangent(_))) => "T",
        (Some(At::Centre(_)), _) => "\u{2299}",
        (Some(At::Midpoint(_)), _) => "M",
        _ => return,
    };
    let galley = painter.layout_no_wrap(word.to_owned(), look.font(s.glyph), c.snap);
    let corner = at + Vec2::new(half + 6.0, -half - galley.size().y);
    let back = Rect::from_min_size(corner, galley.size()).expand(3.0);
    painter.rect(
        back,
        3.0,
        look.c.panel,
        Stroke::new(look.s.line, c.snap),
        StrokeKind::Outside,
    );
    painter.galley(corner, galley, c.snap);
}

/// Dotted lines showing what the snap lined up with.
fn guides(painter: &egui::Painter, look: &Look, k: &Sketcher, projector: &Projector, snap: &Snap) {
    let stroke = Stroke::new(look.s.sketch.line, look.c.sketch.guide);
    let dotted = |a: DVec2, b: DVec2| {
        if let (Some(a), Some(b)) = (projector.screen(a), projector.screen(b)) {
            painter.extend(Shape::dotted_line(
                &[a, b],
                look.c.sketch.guide,
                look.s.sketch.dash,
                look.s.sketch.line * 0.8,
            ));
        }
    };
    for &p in &snap.aligned {
        dotted(p, snap.pos);
    }
    let from = k.tool.as_ref().and_then(super::tools::Active::from);
    if let (Some(from), Some(Dir::Horizontal | Dir::Vertical)) = (from, snap.dir) {
        // Beyond the ends, so that the guide shows beside the rubber band.
        let past = (snap.pos - from) * 0.25;
        dotted(from - past, snap.pos + past);
    }
    let reference = match snap.dir {
        Some(Dir::Parallel(id) | Dir::Perpendicular(id) | Dir::Tangent(id)) => Some(id),
        _ => None,
    };
    if let Some(curve) = reference.and_then(|id| k.model.curve(id)) {
        let line = screen_line(projector, &curve.line);
        painter.add(Shape::line(line, stroke));
    }
}

fn preview(painter: &egui::Painter, cx: &Ctx, k: &Sketcher, projector: &Projector) {
    let look = cx.look;
    let (Some(active), Some(snap)) = (&k.tool, &k.snap) else {
        return;
    };
    let o = options(cx.state, k);
    let sketch = active.preview(&k.model, snap, &o);
    let (all, _) = shapes(&sketch, &tolerance(cx.state));
    let stroke = Stroke::new(look.s.sketch.line, look.c.sketch.preview);
    guides(painter, look, k, projector, snap);
    for c in &all {
        let line = screen_line(projector, &c.line);
        if c.construction {
            let dash = look.s.sketch.dash;
            painter.extend(Shape::dashed_line(&line, stroke, dash, dash * 0.7));
        } else {
            painter.add(Shape::line(line, stroke));
        }
    }
    for placed in active.anchors.iter().map(|a| a.pos).chain([snap.pos]) {
        if let Some(at) = projector.screen(placed) {
            painter.circle_filled(at, look.s.sketch.point, look.c.sketch.preview);
        }
    }
    if let Some(at) = projector.screen(snap.pos) {
        snap_glyph(painter, look, at, snap);
    }
}

/// The origin, when it is picked and no point stands there yet.
fn origin(painter: &egui::Painter, look: &Look, k: &Sketcher, projector: &Projector) {
    if k.model.origin.is_some() {
        return;
    }
    let id = super::model::ORIGIN;
    let picked = k.selection.contains(&id)
        || matches!(&k.extra.mode, Some(Mode::Constrain(t)) if t.picks.contains(&id));
    let ink = if picked {
        look.c.sketch.selected
    } else if k.hover == Some(id) {
        look.c.sketch.hover
    } else {
        look.c.sketch.axis
    };
    if let Some(at) = projector.screen(DVec2::ZERO) {
        let radius = look.s.sketch.point * if picked { 1.6 } else { 1.0 };
        painter.circle(
            at,
            radius,
            look.c.viewport_background,
            Stroke::new(look.s.sketch.line, ink),
        );
    }
}

/// Everything of the sketch, over the picture of the model.
pub fn paint(painter: &egui::Painter, cx: &mut Ctx, projector: &Projector) {
    let Some(k) = cx.state.sketch.as_deref() else {
        return;
    };
    let look = *cx.look;
    if cx.state.flag("sketch.dim_solids") {
        let amount = cx
            .state
            .config
            .settings
            .get_float("sketch.dim_amount")
            .unwrap_or_default();
        let [r, g, b, _] = look.c.viewport_background.to_array();
        let veil = Color32::from_rgba_unmultiplied(r, g, b, (amount * 255.0) as u8);
        painter.rect_filled(projector.rect, 0.0, veil);
    }
    grid(painter, cx, projector, k.scale);
    let dragged = k.drag.as_ref().map(|d| {
        let (all, at) = shapes(&d.preview, &tolerance(cx.state));
        (&d.preview, all, at)
    });
    let (sketch, all, at) = match &dragged {
        Some((sketch, all, at)) => (*sketch, all.as_slice(), at.as_slice()),
        None => (
            &k.model.sketch,
            k.model.curves.as_slice(),
            k.model.points.as_slice(),
        ),
    };
    curves(painter, &look, k, projector, all);
    points(painter, &look, k, projector, sketch, at);
    origin(painter, &look, k, projector);
    let mut hits = Vec::new();
    if cx.state.flag("sketch.show_constraints") {
        let units = cx.state.units();
        hits = annot::paint(painter, &look, units, k, projector, sketch, all, None);
    }
    preview(painter, cx, k, projector);
    planned(painter, cx, k, projector);
    if let Some((from, to)) = k.marquee {
        let rect = Rect::from_two_pos(from, to);
        let crossing = to.x < from.x;
        let ink = if crossing {
            look.c.sketch.snap
        } else {
            look.c.sketch.preview
        };
        painter.rect_filled(rect, 0.0, ink.gamma_multiply(0.12));
        let outline = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ];
        let stroke = Stroke::new(look.s.line, ink);
        if crossing {
            painter.extend(Shape::dashed_line(&outline, stroke, 5.0, 4.0));
        } else {
            painter.add(Shape::line(outline.to_vec(), stroke));
        }
    }
    if let Some(k) = cx.state.sketch.as_deref_mut() {
        k.extra.hits = hits;
    }
}
