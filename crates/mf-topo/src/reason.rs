//! Why a body is refused or a rule is broken. Every sentence of the crate is
//! here; the program words each code from its string table.

use mf_geom::reason::{Field, Mm, Value};

use crate::ids::{CoedgeId, EdgeId, LoopId, VertexId};

macro_rules! id_field {
    ($($t:ident),*) => {$(
        impl Field for $t {
            fn value(&self) -> Value {
                Value::Text(self.to_string())
            }
            fn sample() -> Self {
                $t(2)
            }
        }
    )*};
}
id_field!(VertexId, EdgeId, CoedgeId, LoopId);

mf_geom::reasons! {
    /// A reason from the B-rep: a broken index ([`TopoError::Structure`]), a
    /// broken rule ([`Defect`](crate::Defect)) or a damaged stored name.
    ///
    /// [`TopoError::Structure`]: crate::TopoError::Structure
    pub enum Reason {
        TooManyEntities = "topo.structure.too_many_entities", "too many entities";
        PointNotFinite = "topo.structure.point_not_finite", "point is not finite";
        VertexIdOutOfRange = "topo.structure.vertex_missing", "vertex id out of range";
        ParamRange = "topo.structure.edge_range", "bad parameter range";
        EdgeIdOutOfRange = "topo.structure.edge_missing", "edge id out of range";
        EdgeOrVertex = "topo.structure.edge_or_vertex", "needs exactly one of an edge and a vertex";
        LoopIdOutOfRange = "topo.structure.outline_missing", "loop id out of range";
        CoedgeIdOutOfRange = "topo.structure.outline_piece_missing", "coedge id out of range";
        MateIdOutOfRange = "topo.structure.partner_missing", "mate id out of range";
        PcurveRange = "topo.structure.outline_range", "bad pcurve parameter range";
        NextPrevNotInverse = "topo.structure.outline_order", "next/prev are not inverse";
        NextInOtherLoop = "topo.structure.outline_crosses", "next is in another loop";
        FaceIdOutOfRange = "topo.structure.face_missing", "face id out of range";
        FirstCoedgeElsewhere = "topo.structure.outline_start", "first coedge belongs to another loop";
        CoedgesOutsideLoop = "topo.structure.outline_stray", "coedges outside their loop";
        ShellIdOutOfRange = "topo.structure.shell_missing", "shell id out of range";
        FaceWithoutLoop = "topo.structure.face_no_outline", "face has no loop";
        LoopOtherFace = "topo.structure.outline_other_face", "loop belongs to another face";
        LoopListedTwice = "topo.structure.outline_twice", "loop listed twice";
        OrphanLoop = "topo.structure.outline_orphan", "orphan loop";
        ShellWithoutFace = "topo.structure.shell_empty", "shell has no face";
        FaceOtherShell = "topo.structure.face_other_shell", "face belongs to another shell";
        FaceListedTwice = "topo.structure.face_twice", "face listed twice";
        OrphanFace = "topo.structure.face_orphan", "orphan face";
        UnknownFaceOrEmptyLoop = "topo.structure.outline_empty", "unknown face or empty loop";
        NoSuchLoop = "topo.structure.outline_not_found", "no such loop";
        EdgeNotTaken = "topo.structure.edge_not_kept", "edge not taken before its face";
        VertexOffCurve { gap: Mm, edge: EdgeId } = "topo.defect.vertex_off_edge", "{gap} from the end of edge {edge}";
        EdgeNoLength = "topo.defect.edge_no_length", "edge has no length";
        VertexUnused = "topo.defect.vertex_unused", "vertex is not used";
        EdgeUseCount { uses: usize } = "topo.defect.edge_use_count", "edge is used {uses} times";
        DegenerateMate = "topo.defect.pole_partner", "degenerate coedge has a mate";
        UsesRunSameWay = "topo.defect.same_way", "both uses of the edge run the same way";
        MateMissing = "topo.defect.partner_missing", "mate is missing";
        MateWrong { mate: CoedgeId, edge: EdgeId } = "topo.defect.partner_wrong", "mate {mate} is not the other use of edge {edge}";
        MatesRunSameWay = "topo.defect.partners_same_way", "mates run the same way along the edge";
        PcurveBounds = "topo.defect.outline_bounds", "pcurve bounds cannot be found";
        PcurvePeriods = "topo.defect.outline_winds_far", "pcurves span too many periods";
        LoopMeetsItself { u: f64, v: f64 } = "topo.defect.outline_self_crossing", "loop meets itself at ({u}, {v})";
        LoopMeetsLoop { other: LoopId, u: f64, v: f64 } = "topo.defect.outlines_crossing", "loop meets loop {other} at ({u}, {v})";
        InnerOutside = "topo.defect.hole_outside", "inner loop is not inside the outer loop";
        NameTaken { name: String } = "topo.defect.name_taken", "name {name} is taken";
        SplitVertex { fans: usize } = "topo.defect.corner_pinched", "faces form {fans} separate fans round the vertex";
        LoopWinds = "topo.defect.outline_no_seam", "loop winds round a periodic direction without a seam";
        LoopEndVertex { end: VertexId, start: VertexId } = "topo.defect.outline_gap_corner", "ends at vertex {end}, next starts at vertex {start}";
        PcurveGap { gap: Mm } = "topo.defect.outline_gap", "pcurve end is {gap} from the next pcurve";
        OuterTurnsWrong { area: f64 } = "topo.defect.outer_direction", "outer loop has signed area {area} about the face normal";
        InnerTurnsWrong { area: f64 } = "topo.defect.hole_direction", "inner loop has signed area {area} about the face normal";
        SurfaceMismatch { gap: Mm } = "topo.defect.off_surface", "surface point is {gap} from the edge or vertex";
        OutsideDomain { excess: Mm } = "topo.defect.past_surface_end", "pcurve is {excess} outside the surface domain";
        ShellNotConnected = "topo.defect.faces_apart", "faces are not edge-connected";
        EulerPoincare { count: f64 } = "topo.defect.outline_count", "V - E + 2F - L = {count} is not 2 - 2 * genus";
        VolumeFailed { cause: String } = "topo.defect.volume_failed", "{cause}";
        VoidTurnedOut { volume: f64 } = "topo.defect.void_direction", "signed volume {volume} contradicts void = true";
        ShellTurnedIn { volume: f64 } = "topo.defect.solid_direction", "signed volume {volume} contradicts void = false";
        VoidNotEnclosed = "topo.defect.cavity_outside", "void is not inside an outer shell";
        NoFaces = "topo.defect.no_faces", "body has no faces";
        NoOuterShell = "topo.defect.no_outside", "solid has no outer shell (inside out)";
        FaceNameShape = "topo.name.face_shape", "[feature, role, element] with an optional instance";
        PieceNameShape = "topo.name.piece_shape", "[feature, role, element, piece] with an optional instance";
        FaceNameShort = "topo.name.face_short", "a face name is too short";
        FaceNameLong = "topo.name.face_long", "a face name is too long";
        UnknownNameRole = "topo.name.unknown_role", "unknown name role";
        EdgeNameUnsorted = "topo.name.edge_order", "edge name faces are not sorted";
        VertexNameUnsorted = "topo.name.corner_order", "vertex name faces must be a sorted, distinct, non-empty list";
    }
}
