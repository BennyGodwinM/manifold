//! Every reason this crate gives for refusing something.

use crate::reasons;

reasons! {
    /// Why geometry could not be built, converted or intersected.
    pub enum Reason {
        DirectionNotUnit = "geom.direction_not_unit",
            "the x direction of a circle or ellipse, or the direction of a line, is not unit";
        DirectionZero = "geom.direction_zero", "a direction is zero";
        FrameNotOrthonormal = "geom.frame_not_orthonormal", "frame is not orthonormal";
        PointNotFinite = "geom.point_not_finite", "a centre, origin or point is not finite";
        RadiusNotPositive = "geom.radius_not_positive", "radius must be positive";
        MinorAboveMajor = "geom.ellipse.minor_above_major",
            "minor radius exceeds the major radius";
        ControlPointNotFinite = "geom.nurbs.control_point_not_finite",
            "control point is not finite";
        WeightCount = "geom.nurbs.weight_count",
            "weight count differs from control point count";
        WeightNotPositive = "geom.nurbs.weight_not_positive", "weights must be positive";
        DegreeAboveMaximum { maximum: usize } = "geom.nurbs.degree_above_maximum",
            "degree would exceed the maximum of {maximum}";
        DegreeOutOfRange { maximum: usize } = "geom.nurbs.degree_out_of_range",
            "degree must be between 1 and {maximum}";
        TooFewControlPoints = "geom.nurbs.too_few_control_points",
            "need at least degree + 1 control points";
        KnotCount = "geom.nurbs.knot_count",
            "knot count must be control point count + degree + 1";
        KnotOrder = "geom.nurbs.knot_order", "knots must be finite and non-decreasing";
        KnotDomainEmpty = "geom.nurbs.knot_domain_empty", "knot domain is empty";
        KnotsNotClamped = "geom.nurbs.not_clamped",
            "knot vector must be clamped with end multiplicity degree + 1";
        KnotMultiplicity = "geom.nurbs.knot_multiplicity",
            "interior knot multiplicity exceeds the degree";
        ControlNetSize = "geom.nurbs.control_net_size", "control net size mismatch";
        InterpolationDegree = "geom.interpolation.degree",
            "interpolation needs 1 <= degree < number of points";
        InterpolationCoincident = "geom.interpolation.coincident",
            "consecutive points coincide";
        InterpolationSingular = "geom.interpolation.singular",
            "interpolation system is singular";
        ArcTooLong = "geom.arc_too_long", "arcs longer than two turns are not converted";
        ConeRadiusNegative = "geom.cone.radius_negative", "cone radius must be >= 0";
        ConeHalfAngle = "geom.cone.half_angle",
            "cone half angle must be non-zero and below a right angle";
        IsoAtApex = "geom.cone.iso_at_apex", "iso curve collapses to the apex";
        IsoAtPole = "geom.sphere.iso_at_pole", "iso curve collapses to a pole";
        IsoAtAxis = "geom.revolved.iso_at_axis", "iso curve collapses to a point";
        NonUniformTransform = "geom.non_uniform_transform",
            "convert a cylinder or cone to NURBS over a range before a non-uniform transform";
        TorusRadii = "geom.torus.radii", "torus minor radius must be below the major radius";
        IterationLimit { limit: usize } = "geom.search.iteration_limit",
            "intersection iteration limit of {limit} reached";
        CellLimit { limit: usize } = "geom.search.cell_limit",
            "intersection cell limit of {limit} reached";
        DepthLimit { limit: usize } = "geom.search.depth_limit",
            "intersection depth limit of {limit} reached";
        PartialCoincidence = "geom.ssi.partial_coincidence",
            "surfaces coincide over part of a patch";
        EdgeNotLocated = "geom.ssi.edge_not_located", "rectangle edge not located";
        FitNotConverged = "geom.ssi.fit_not_converged", "curve fitting did not converge";
        FitLost = "geom.ssi.fit_lost", "curve fitting lost the intersection";
        PieceLeftPatch = "geom.ssi.piece_left_patch",
            "intersection piece left its rectangle";
        TouchTooFlat = "geom.ssi.touch_too_flat", "surfaces touch too flatly to resolve";
        MarchStalled = "geom.ssi.march_stalled", "marching step collapsed";
        MarchNodeLimit { limit: usize } = "geom.ssi.march_node_limit",
            "marching node limit of {limit} reached";
        BranchPointStuck = "geom.ssi.branch_point_stuck", "cannot leave a branch point";
    }
}
