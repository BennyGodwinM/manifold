//! Why an operation refused. Every sentence of the crate is here; the program
//! words each code from its string table.

use std::fmt;

use mf_geom::reason::{Field, Mm, Rad, Value};
use mf_geom::{GeomError, reasons};
use mf_topo::{EdgeId, TopoError, VertexId};

use crate::error::OpsError;

/// The reason behind another: its code and values, and its English for logs.
#[derive(Debug, Clone, PartialEq)]
pub struct Cause {
    code: &'static str,
    args: Vec<(&'static str, Value)>,
    text: String,
}

impl Cause {
    /// The code of the innermost cause.
    pub fn code(&self) -> &'static str {
        root(self.code, &self.args)
    }

    fn new(code: &'static str, args: Vec<(&'static str, Value)>, text: &dyn fmt::Display) -> Self {
        Self {
            code,
            args,
            text: text.to_string(),
        }
    }

    /// From a geometry error.
    pub fn geom(e: &GeomError) -> Self {
        let (code, args) = match e {
            GeomError::InvalidDimension(r)
            | GeomError::InvalidVector(r)
            | GeomError::InvalidNurbs(r)
            | GeomError::Degenerate(r)
            | GeomError::NotRepresentable(r)
            | GeomError::Undecided(r) => (r.code(), r.args()),
            GeomError::EmptyRange => ("geom.empty_range", Vec::new()),
            GeomError::UnboundedRange => ("geom.unbounded_range", Vec::new()),
            GeomError::ParamOutOfRange(v) => (
                "geom.param_out_of_range",
                vec![("value", Value::Number(*v))],
            ),
            GeomError::LengthOutOfRange(v) => (
                "geom.length_out_of_range",
                vec![("length", Value::Length(*v))],
            ),
            GeomError::Frame(_) => ("geom.frame", Vec::new()),
            GeomError::Quad(_) | GeomError::Root(_) => ("geom.numeric", Vec::new()),
        };
        Self::new(code, args, e)
    }

    /// From a topology error.
    pub fn topo(e: &TopoError) -> Self {
        let (code, args) = match e {
            TopoError::Structure { reason, .. } => (reason.code(), reason.args()),
            TopoError::Invalid(defects) => match defects.first() {
                Some(d) => (d.reason.code(), d.reason.args()),
                None => ("topo.invalid", vec![("count", Value::Count(0))]),
            },
            TopoError::NotSimilarity => ("topo.not_similarity", Vec::new()),
            TopoError::NothingToMerge => ("topo.nothing_to_merge", Vec::new()),
            TopoError::MixedKinds => ("topo.mixed_kinds", Vec::new()),
            TopoError::Geometry { source, .. } => return Self::geom(source),
            TopoError::Integration(_) => ("topo.integration", Vec::new()),
        };
        Self::new(code, args, e)
    }

    /// From a broken rule of the validity check.
    pub fn defect(d: Option<&mf_topo::Defect>) -> Self {
        match d {
            Some(d) => Self::new(d.reason.code(), d.reason.args(), d),
            None => Self::new("topo.invalid", vec![("count", Value::Count(0))], &""),
        }
    }

    /// From the error of an operation used inside another.
    pub fn ops(e: &OpsError) -> Self {
        match e {
            OpsError::InvalidInput { reason, .. }
            | OpsError::Unsupported { reason, .. }
            | OpsError::EmptyResult { reason, .. } => Self::new(reason.code(), reason.args(), e),
            OpsError::Topology { source, .. } => Self::topo(source),
            OpsError::Geometry { source, .. } => Self::geom(source),
        }
    }
}

impl From<&Reason> for Cause {
    fn from(r: &Reason) -> Self {
        Self::new(r.code(), r.args(), r)
    }
}

impl From<Reason> for Cause {
    fn from(r: Reason) -> Self {
        Self::from(&r)
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Field for Cause {
    fn value(&self) -> Value {
        Value::Reason(self.code, self.args.clone())
    }
    fn sample() -> Self {
        Self::from(Reason::NoCornerSphere)
    }
}

/// Several faces, written with commas between them.
#[derive(Debug, Clone, PartialEq)]
pub struct Faces(pub Vec<Face>);

impl fmt::Display for Faces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, face) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            fmt::Display::fmt(face, f)?;
        }
        Ok(())
    }
}

impl Field for Faces {
    fn value(&self) -> Value {
        Value::List(self.0.iter().map(Field::value).collect())
    }
    fn sample() -> Self {
        Self(vec![Face::sample()])
    }
}

reasons! {
    /// A face, as a message names it.
    pub enum Face {
        Plane { id: u32 } = "ops.face.plane", "plane face {id}";
        Cylinder { id: u32 } = "ops.face.cylinder", "cylinder face {id}";
        Cone { id: u32 } = "ops.face.cone", "cone face {id}";
        Sphere { id: u32 } = "ops.face.sphere", "sphere face {id}";
        Torus { id: u32 } = "ops.face.torus", "torus face {id}";
        Freeform { id: u32 } = "ops.face.freeform", "freeform face {id}";
        Other { id: u32 } = "ops.face.other", "face {id}";
        OfFirst { id: u32 } = "ops.face.first_body", "face {id} of the first body";
        OfSecond { id: u32 } = "ops.face.second_body", "face {id} of the second body";
    }
}

reasons! {
    /// A size an operation asks for.
    pub enum Quantity {
        Radius = "ops.quantity.radius", "the radius";
        Distance = "ops.quantity.distance", "the distance";
        FirstDistance = "ops.quantity.first_distance", "the first distance";
        SecondDistance = "ops.quantity.second_distance", "the second distance";
        Height = "ops.quantity.height", "height";
        Width = "ops.quantity.width", "dx";
        Depth = "ops.quantity.depth", "dy";
        Tall = "ops.quantity.tall", "dz";
        BottomRadius = "ops.quantity.bottom_radius", "bottom radius";
        TopRadius = "ops.quantity.top_radius", "top radius";
        MinorRadius = "ops.quantity.minor_radius", "minor radius";
        MajorRadius = "ops.quantity.major_radius", "major radius";
        RingOpening = "ops.quantity.ring_opening", "major minus minor radius";
        SphereRadius = "ops.quantity.sphere_radius", "radius";
    }
}

reasons! {
    /// Which blend.
    pub enum Blends {
        Fillets = "ops.blends.fillets", "fillets";
        Chamfers = "ops.blends.chamfers", "chamfers";
    }
}

reasons! {
    /// Why an operation refused.
    pub enum Reason {
        // Any operation.
        BadTolerance = "ops.tolerance", "tolerances must be positive";
        NotSolid = "ops.not_solid", "the body must be a solid";
        TooManyFaces { limit: usize } = "ops.too_many_faces", "more than {limit} faces (the face limit)";
        MissingFace = "ops.body.missing_face", "the body refers to a missing face";
        MissingCoedge = "ops.body.missing_coedge", "the body refers to a missing coedge";
        MissingEdge = "ops.body.missing_edge", "the body refers to a missing edge";
        Inconsistent = "ops.body.inconsistent", "an input body is inconsistent";
        PeriodShift = "ops.pcurve_period", "cannot move a pcurve by a period";
        MustExceedTolerance { name: Quantity, value: Mm } = "ops.must_exceed_tolerance", "{name} must exceed the tolerance, got {value}";
        Geometry { cause: Cause } = "ops.geometry", "{cause}";

        // Primitives and profiles.
        BadFrame = "ops.primitive.frame", "frame is not a finite right-handed orthonormal frame";
        PolygonCount { limit: usize } = "ops.polygon.vertex_count", "polygon needs 3 to {limit} vertices";
        PolygonNotFinite = "ops.polygon.not_finite", "polygon vertex is not finite";
        PolygonShortEdge { edge: usize } = "ops.polygon.short_edge", "polygon edge {edge} is shorter than the tolerance";
        PolygonVertexTouches { vertex: usize, edge: usize } = "ops.polygon.vertex_touches", "polygon vertex {vertex} touches edge {edge}";
        PolygonCross { first: usize, second: usize } = "ops.polygon.edges_cross", "polygon edges {first} and {second} cross";
        BothRadiiZero = "ops.cone.both_radii_zero", "both radii are zero";
        EmptyLoop = "ops.profile.empty_loop", "profile has an empty loop";
        TooManyCurves { limit: usize } = "ops.profile.too_many_curves", "profile has over {limit} curves";
        LoopOpen { first: u64, second: u64, gap: Mm } = "ops.profile.open", "loop is not closed: curve {first} ends {gap:e} from curve {second}";
        ProfileNoArea = "ops.profile.no_area", "a profile loop encloses no area";
        HoleOutside { hole: usize } = "ops.profile.hole_outside", "hole {hole} is not inside the outer loop";
        HoleInHole { hole: usize, other: usize } = "ops.profile.hole_in_hole", "hole {hole} lies inside hole {other}";
        CurvesCross { first: u64, second: u64 } = "ops.profile.curves_cross", "profile curves {first} and {second} cross, touch or overlap";
        CurveEmptyRange { curve: u64 } = "ops.profile.curve_empty", "curve {curve} has an empty range";
        CurveOverOneTurn { curve: u64 } = "ops.profile.curve_over_one_turn", "curve {curve} is longer than one turn";
        CurveLeavesDomain { curve: u64 } = "ops.profile.curve_outside_domain", "curve {curve} range leaves its domain";
        CurveNoLength { curve: u64 } = "ops.profile.curve_no_length", "curve {curve} has no length";
        CurveNotFinite { curve: u64 } = "ops.profile.curve_not_finite", "curve {curve} is not finite";

        // Extrude, draft of a sweep, revolve.
        NoDepth { start: Mm, end: Mm } = "ops.extrude.no_depth", "end ({end}) must exceed start ({start}) by the tolerance";
        DraftNotBelowRight { angle: Rad } = "ops.extrude.draft_angle", "draft angle must be below a right angle";
        BadDirection = "ops.extrude.direction", "direction is zero or not finite";
        DirectionInPlane = "ops.extrude.direction_in_plane", "direction is parallel to the sketch plane";
        DraftOblique = "ops.extrude.draft_oblique", "draft with an oblique direction";
        DraftCollapsesProfile { cause: Cause } = "ops.extrude.draft_collapses", "draft collapses the profile: {cause}";
        DraftNeedsLinesArcs = "ops.draft.curve_kind", "draft needs a profile of lines and circular arcs";
        DraftSharpArcCorner { first: u64, second: u64 } = "ops.draft.sharp_arc_corner", "draft of a sharp corner on an arc (curves {first} and {second})";
        DraftCusp = "ops.draft.cusp", "draft of a profile with a cusp";
        DraftCollapsesCurve { curve: u64 } = "ops.draft.collapses_curve", "draft collapses the profile at curve {curve}";
        InternalProfileCurve = "ops.internal.profile_curve", "internal: unexpected profile curve";
        InternalNoVertex = "ops.internal.no_vertex", "internal: no vertex";
        InternalNoMeridian = "ops.internal.no_meridian", "internal: no meridian";
        InternalEllipseEdge = "ops.internal.ellipse_edge", "internal: ellipse edges are not built";
        BadAxis = "ops.revolve.axis", "axis is zero or not finite";
        BadTurnAngles { start: Rad, end: Rad } = "ops.revolve.angles", "angles must satisfy start < end <= start + one turn";
        CrossesAxis { curve: u64 } = "ops.revolve.crosses_axis", "profile curve {curve} crosses the axis";
        TouchesAxisAtPoint = "ops.revolve.touches_axis", "profile touches the axis at a single point (between curves)";

        // Mass properties.
        BadAccuracy { accuracy: f64 } = "ops.mass.accuracy", "accuracy must lie in (0, 1), got {accuracy}";
        NoSuchEdge { edge: EdgeId } = "ops.mass.no_edge", "no edge {edge}";
        SheetNoVolume = "ops.mass.sheet", "a sheet body encloses no volume";

        // Fillet and chamfer.
        VertexInTheWay { vertex: VertexId } = "ops.blend.vertex_in_the_way", "vertex {vertex} is used by something the blend removes";
        TooLarge { cause: Cause } = "ops.blend.too_large", "the radius or setback is too large for the adjacent faces: {cause}";
        EdgeUsedUp { edge: EdgeId } = "ops.blend.edge_used_up", "edge {edge} is used up";
        TrimLineGone { edge: EdgeId } = "ops.blend.trim_line_gone", "a trim line of edge {edge} has no length left";
        TrimCurveNotFollowed = "ops.blend.trim_curve", "a trim curve cannot be followed in a face's parameter space to the tolerance";
        EndNotResolved { edge: EdgeId } = "ops.blend.end_not_resolved", "edge {edge}: an end was not resolved";
        BlendInvalidResult { cause: Cause } = "ops.blend.result_invalid", "the radius or setback is too large for the adjacent faces, or a trim line runs into another feature: the result would be invalid ({cause})";
        NoCornerSphere = "ops.blend.no_corner_sphere", "the three fillets do not share a corner sphere";
        EdgeNotInBody { edge: EdgeId } = "ops.blend.no_edge", "edge {edge} is not an edge of the body";
        SingularEnd { edge: EdgeId } = "ops.blend.singular_end", "edge {edge} ends at a singular point of a face";
        VertexValence { count: usize, vertex: VertexId, expected: usize } = "ops.blend.vertex_valence", "{count} edges meet at vertex {vertex}; only {expected} can be handled there";
        OnEdge { edge: EdgeId, first: Face, second: Face, cause: Cause } = "ops.blend.on_edge", "edge {edge} between {first} and {second}: {cause}";
        MixedConvexity { vertex: VertexId } = "ops.blend.mixed_convexity", "mixed convexity at vertex {vertex}: convex and concave edges meet there";
        ClosedEdgeSharesVertex { edge: EdgeId, beside: EdgeId } = "ops.blend.closed_edge_shares_vertex", "closed edge {edge} shares its vertex with edge {beside}";
        SeamNotSquare { face: Face, edge: EdgeId } = "ops.blend.seam_not_square", "the seam of {face} does not cross the trim line of edge {edge} squarely, or the radius is too large for the face";
        SharpCross { vertex: VertexId } = "ops.blend.sharp_cross", "two edges cross sharply at vertex {vertex}";
        ChainNotSelected { edge: EdgeId, next: EdgeId } = "ops.blend.chain_not_selected", "edge {edge} continues tangentially into edge {next}: select the whole chain or turn tangency propagation on";
        EdgeSplit { vertex: VertexId } = "ops.blend.edge_split", "the edge is split at vertex {vertex} between the same two faces";
        SeveralFacesClose { edge: EdgeId, vertex: VertexId } = "ops.blend.several_faces_close", "several faces close edge {edge} at vertex {vertex}";
        VertexFacesUnexpected { vertex: VertexId } = "ops.blend.vertex_faces", "the faces round vertex {vertex} do not close up as expected";
        FaceAtVertexOpen { vertex: VertexId } = "ops.blend.face_open", "the face at vertex {vertex} does not close up";
        UnusedCornerCurve = "ops.blend.unused_corner_curve", "an unused corner curve";
        CornerPatchOpen = "ops.blend.corner_patch_open", "a corner patch does not close";
        CutsThrough { edge: EdgeId, other: EdgeId } = "ops.blend.cuts_through", "the radius or setback is too large: the blend of edge {edge} would cut through edge {other}";
        BlendsOverlap { blends: Blends, first: EdgeId, second: EdgeId, face: Face, over: Mm } = "ops.blend.overlap", "the {blends} of edges {first} and {second} on {face} overlap by {over}: the radius or setback is too large";
        FaceUsedUp { blends: Blends, first: EdgeId, second: EdgeId, face: Face } = "ops.blend.face_used_up", "the {blends} of edges {first} and {second} on {face} use up the whole face: a full-round fillet is not supported";
        BlendsNotSmooth { first: EdgeId, second: EdgeId, vertex: VertexId } = "ops.blend.not_smooth", "the blends of edges {first} and {second} do not meet smoothly at vertex {vertex}";
        NoSharedFace = "ops.blend.no_shared_face", "edges do not share a face";
        UnequalMitre { first: EdgeId, second: EdgeId, vertex: VertexId } = "ops.blend.unequal_mitre", "the blends of edges {first} and {second} reach the sharp edge at vertex {vertex} at different points; only equal setbacks can be mitred";
        NotThreeFaces { vertex: VertexId } = "ops.blend.not_three_faces", "vertex {vertex} is not a corner of three faces";
        UnequalCorner { vertex: VertexId } = "ops.blend.unequal_corner", "the three blends at vertex {vertex} do not close with one section each (unequal setbacks or an oblique corner)";
        TrimNeverReaches = "ops.blend.trim_never_reaches", "a trim line never reaches the neighbouring face";
        TrimsDoNotMeet = "ops.blend.trims_do_not_meet", "two trim lines do not meet";
        NotOneArc = "ops.blend.not_one_arc", "the blend surface does not cross the neighbouring face in one arc";
        MustBePositive { name: Quantity, value: Mm } = "ops.blend.not_positive", "{name} must be positive, got {value}";
        BadChamferAngle { angle: Rad } = "ops.blend.chamfer_angle", "the angle must lie between 0 and a half turn, got {angle}";
        NoEdges = "ops.blend.no_edges", "no edge was given";
        TooManyEdges { limit: usize } = "ops.blend.too_many_edges", "more than {limit} edges";
        ClosedEdgeAtCorner { edge: EdgeId } = "ops.blend.closed_edge_at_corner", "closed edge {edge} ends at a blended corner";
        TrimMisses { edge: EdgeId, vertex: VertexId } = "ops.blend.trim_misses", "a trim line misses edge {edge} next to vertex {vertex}: the radius is too large or the faces there cannot be blended";
        UnequalShortening { edge: EdgeId } = "ops.blend.unequal_shortening", "two blends shorten edge {edge} to different points (unequal setbacks)";
        EndCurveNotSplit = "ops.blend.end_curve_split", "the end curve cannot be split";
        CurvatureTooSmall { radius: Mm, curvature: Mm } = "ops.blend.curvature", "radius {radius} is too large for the curvature radius {curvature} of an adjacent face";
        NoRollingBall { radius: Mm } = "ops.blend.no_rolling_ball", "radius {radius} is too large: no rolling ball touches both faces";
        BallOffFaces { radius: Mm } = "ops.blend.ball_off_faces", "radius {radius} is too large: the rolling ball does not touch both faces beside the edge";
        ChamferNeverMeets = "ops.blend.chamfer_never_meets", "the chamfer at this angle never meets the second face";
        SeamEdge { edge: EdgeId } = "ops.blend.seam_edge", "edge {edge} is a seam of one face, not a corner";
        NotLineOrCircle { edge: EdgeId, first: Face, second: Face } = "ops.blend.edge_shape", "edge {edge} between {first} and {second} is neither a straight line nor a circle";
        SurfacePair { edge: EdgeId, first: Face, second: Face } = "ops.blend.surface_pair", "the pair of surfaces at edge {edge}: {first} and {second}";
        TangentFacesNoCorner { edge: EdgeId } = "ops.blend.tangent_faces", "the faces of edge {edge} are tangent there, so there is no corner to blend";
        SurfaceRefused { edge: EdgeId, cause: Cause } = "ops.blend.surface_refused", "edge {edge}: {cause}";
        ShrinksToAxis = "ops.blend.shrinks_to_axis", "radius is too large: a trim line shrinks to the axis";
        TooCloseToAxis { radius: Mm, distance: Mm } = "ops.blend.close_to_axis", "a radius of {radius} this close to the axis (ball centre {distance} from it) needs a self-intersecting torus";
        ChamferReachesAxis = "ops.blend.chamfer_reaches_axis", "the chamfer reaches the axis";
        FlatRing = "ops.blend.flat_ring", "a flat ring chamfer face";

        // Boolean operations.
        NotBothSolids = "ops.boolean.not_solids", "both bodies must be solids";
        NoPcurve { face: Face } = "ops.boolean.no_pcurve", "no parameter-space curve for an edge of {face}";
        DegenerateSide = "ops.boolean.degenerate_side", "a degenerate side cannot be split";
        NonManifoldEdge { uses: usize, faces: Faces } = "ops.boolean.non_manifold_edge", "the result would not be manifold: an edge has {uses} uses, on {faces}";
        BooleanInvalidResult { cause: Cause, faces: Faces } = "ops.boolean.result_invalid", "the result would be invalid ({cause}), at {faces}";
        CavityTouches { face: Face } = "ops.boolean.cavity_touches", "the result would not be manifold: a cavity would touch the wall round it at a point, on {face}";
        VolumeOutside { volume: f64, low: f64, high: f64 } = "ops.boolean.volume", "the result has volume {volume}, outside [{low}, {high}] set by the operands";
        TouchesNotCoincide { face: Face } = "ops.boolean.touches_not_coincide", "a face piece touches {face} where they do not coincide";
        FaceUndecidable { face: Face } = "ops.boolean.face_undecidable", "{face}: inside or outside cannot be decided";
        PieceTooThin { face: Face } = "ops.boolean.piece_too_thin", "{face}: a piece is too thin";
        Undecidable = "ops.boolean.undecidable", "inside or outside cannot be decided";
        ClassifyDiffers { first: Face, second: Face } = "ops.boolean.classify_differs", "{first} and {second} are connected but classify differently";
        CarriedNotOutside = "ops.boolean.carried_not_outside", "a face beside a carried one is not outside";
        TouchingOutside = "ops.boolean.touching_outside", "the bodies touch from outside: their union would not be manifold (BooleanOptions::allow_touching_lumps keeps them as separate lumps)";
        LumpsInvalid { cause: Cause } = "ops.boolean.lumps_invalid", "the two lumps do not make a valid body ({cause})";
        ZeroWall { first: Face, second: Face } = "ops.boolean.zero_wall", "the result would not be manifold: a wall would have zero thickness where {first} and {second} touch";
        TooManyFacePairs { limit: usize } = "ops.boolean.too_many_face_pairs", "more than {limit} face pairs (the pair limit)";
        FacePairFailed { first: Face, second: Face, cause: Cause } = "ops.boolean.face_pair", "{first} and {second}: {cause}";
        NothingBounds = "ops.boolean.nothing_left", "no face of either body bounds the result";
        CurveLeavesFace { face: Face } = "ops.boolean.curve_leaves_face", "an intersection curve leaves {face} between two vertices";
        TangentAlongCurve { first: Face, second: Face } = "ops.boolean.tangent_along_curve", "{first} and {second} are tangent along a curve";
        NoIntersectionPcurve { face: Face } = "ops.boolean.no_intersection_pcurve", "no parameter-space curve on {face} for an intersection edge";
        LoopsTangential { face: Face } = "ops.boolean.loops_tangential", "{face}: its loops cannot be traced (tangential edges)";
        LoopsUntraceable { face: Face } = "ops.boolean.loops_untraceable", "{face}: its loops cannot be traced";
        LoopNoArea { face: Face } = "ops.boolean.loop_no_area", "{face}: a loop encloses no area";
        HoleWithoutOuter { face: Face } = "ops.boolean.hole_without_outer", "{face}: a hole lies in no outer loop";

        // Thickness, shell and draft.
        EdgeVanishes = "ops.offset.edge_vanishes", "the offset or angle is too large: an edge would vanish or turn over (the wall is thicker than the part allows, or a face would disappear)";
        FacesNoLongerMeet = "ops.offset.faces_part", "two neighbouring faces no longer meet along an edge: the change is too large, or faces joined tangentially are not moved together";
        SelfIntersects { first: u32, second: u32 } = "ops.offset.self_intersects", "the result would intersect itself (faces {first} and {second}): the change is larger than the part allows";
        FaceNotInBody { face: u32 } = "ops.offset.no_face_in_body", "face {face} is not a face of the body";
        ZeroThickness { thickness: Mm } = "ops.offset.zero_thickness", "the thickness must not be zero, got {thickness}";
        NoFaces = "ops.offset.no_faces", "no face was given";
        FaceListedTwice { face: u32 } = "ops.offset.face_twice", "face {face} is listed twice";
        DraftTooSteep { angle: Rad } = "ops.offset.draft_angle", "the draft angle must be below a right angle, got {angle} rad";
        BadPull = "ops.offset.pull", "the pulling direction is zero or not finite";
        VertexPartsCompany { vertex: usize } = "ops.offset.vertex_parts", "the faces at vertex {vertex} no longer meet in one point: the change is too large, or a face would need new neighbours";
        EdgeNotFollowed = "ops.offset.edge_not_followed", "an edge cannot be followed in a face's parameter space";
        OffsetInvalidResult { cause: Cause } = "ops.offset.result_invalid", "the change is too large for the part: the result would be invalid ({cause})";
        ThicknessNotPositive { thickness: Mm } = "ops.shell.thickness", "the thickness must be positive, got {thickness}";
        AllFacesOpen = "ops.shell.all_open", "every face is open: there would be no wall";
        OpenFaceThickness { face: u32 } = "ops.shell.open_face", "face {face} is open and cannot have a thickness";
        WallNotCut { cause: Cause } = "ops.shell.wall_not_cut", "the wall could not be cut (the thickness may be too large for the part): {cause}";
        ShellInvalidResult { cause: Cause } = "ops.shell.result_invalid", "the result would be invalid ({cause})";
        OffsetBeyondRadius { face: u32, radius: Mm } = "ops.offset.beyond_radius", "the offset is larger than the radius of face {face}: the radius would be {radius}";
        TorusCrossesAxis { face: u32 } = "ops.offset.torus_crosses_axis", "face {face}: the offset torus would cross its own axis";
        FreeformFace { face: u32 } = "ops.offset.freeform", "face {face} is a freeform surface";
        ParallelToNeutral { face: u32 } = "ops.draft.parallel_to_neutral", "face {face} is parallel to the neutral plane, so it has no neutral line";
        AngleImpossible { face: u32 } = "ops.draft.angle_impossible", "face {face} cannot make that angle with the pulling direction about its neutral line";
        NeutralFrame = "ops.draft.neutral_frame", "no frame can be set on the neutral line";
        CylinderNotAlongPull { face: u32 } = "ops.draft.cylinder_axis", "face {face}: only cylinders along the pulling direction can be drafted";
        CylinderNeutralTilted { face: u32 } = "ops.draft.cylinder_neutral", "face {face}: drafting a cylinder needs a neutral plane square to the pulling direction";
        TangentNotDrafted { face: u32, neighbour: u32 } = "ops.draft.tangent_neighbour", "face {face} is tangent to face {neighbour}, which is not drafted";
        TangentNotUpright { first: u32, second: u32 } = "ops.draft.tangent_not_upright", "tangent faces {first} and {second} can only be drafted if they stand along the pulling direction";
        NotPlanarOrCylinder { face: u32, near: String } = "ops.draft.face_kind", "face {face} (near {near}) is neither planar nor cylindrical";
    }
}

impl Reason {
    /// The code of the innermost cause: what a user's script sees.
    pub fn root_code(&self) -> &'static str {
        root(self.code(), &self.args())
    }
}

/// The code of the reason behind the reason behind `code`, to the end.
fn root(code: &'static str, args: &[(&'static str, Value)]) -> &'static str {
    args.iter()
        .find_map(|(name, value)| match value {
            Value::Reason(code, args) if *name == "cause" => Some(root(code, args)),
            _ => None,
        })
        .unwrap_or(code)
}
