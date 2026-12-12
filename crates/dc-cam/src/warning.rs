// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Non-fatal findings of toolpath generation (`docs/specs/phase-1/design.md`,
//! "dc-cam"). A warning still yields a safe toolpath; anything that would
//! make motion wrong is a [`crate::CamError`] instead.

use std::fmt;

use dc_geometry::EPS_MM;
use dc_project::{
    CornerKind, CornerRelief, InstanceId, OperationId, StartFootprint, TabId, ToolId,
};

use crate::entry::{EntryKind, FallbackReason};
use crate::error::ShapeRef;
use crate::stock::StockEdge;

/// What a [`Warning`] is about: one code per [`Warning`] variant, whose
/// fields name the things involved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WarningCode {
    /// A target shape is an open path, which a Pocket and an Inside or
    /// Outside Profile cannot cut, or an open path with no length on an On
    /// line Profile; it was skipped.
    OpenPathSkipped,
    /// A target shape is a closed outline, which a Left or Right Profile
    /// does not cut: those are sides of an open path. It was
    /// skipped.
    SideNeedsOpenPath,
    /// The tool does not fit: the tool-centre offset of a shape vanished,
    /// so that shape was not cut.
    ToolTooLarge,
    /// A target shape duplicates an earlier one and was dropped so it is
    /// not cut twice.
    DuplicateShapeDropped,
    /// Two or more tab spans on one tool-centre contour overlap, so they
    /// were merged into one raised span.
    TabsOverlap,
    /// The tab top lies outside the range the cut passes through: no pass
    /// goes below it (the tabs change nothing), or it is above the stock
    /// top (the tabs still apply).
    TabsOutsideCutRange,
    /// The tab spans on one tool-centre contour would cover more than half
    /// of its length, so the part or hole would not cut free. The contour
    /// gets the most tabs that cover at most half, down to none;
    /// placed tabs are cut as placed.
    TabsCoverMostOfContour,
    /// A placed tab is on an outline this Profile cuts as a hole, so it
    /// holds the hole's slug, which is usually waste. It is cut.
    TabOnHole,
    /// No enabled Profile crosses a placed tab: none cuts its outline, or
    /// every path that does runs too far from it, so it holds nothing.
    TabNotCrossed,
    /// A placed tab's point is farther from its outline than its width
    /// plus the widest bit that cuts round it, so it is cut at the
    /// outline's nearest point, which may not be where the user meant.
    TabOffOutline,
    /// A tab of a request with `avoid_corners` lies on a corner, where
    /// the bit's path turns 30° or more within one bit diameter, and has
    /// nowhere off it within half the gap to its neighbours that is not
    /// on another tab, so it is cut where it is.
    TabOnCorner,
    /// The tool path of one shape cuts into material another shape in the
    /// same operation keeps. The shapes are cut as drawn.
    ToolpathsOverlap,
    /// The tool is wider than a pocket region somewhere it must pass: the
    /// tool-centre region of that shape is empty, so the shape is not cut.
    PocketNoRoom,
    /// Two of a pocket's boundaries, an island and the wall or two
    /// islands, are closer than the tool needs to pass between them (its
    /// diameter plus twice the stock to leave), so the material between them
    /// stays.
    PocketIslandTooClose,
    /// The entry asked for did not fit a shape, so its passes start with
    /// the next one in the chain helix → ramp → plunge
    /// (`docs/specs/phase-2/design.md`, "Algorithms → Entry"): the shape
    /// leaves no room for it, or at this angle and depth it would need more
    /// than the descent move limit.
    EntryFallback,
    /// A helix entry fits a shape only smaller than asked, so it is cut at
    /// the largest diameter that fits.
    HelixDiameterReduced,
    /// A lead-in or lead-out arc fits a shape only smaller than asked, so
    /// it is cut at the largest radius and widest sweep that fit
    /// (`docs/specs/phase-2/design.md`, "Algorithms → Lead-in and
    /// lead-out").
    LeadShrunk,
    /// A lead asked for is not cut ([`LeadDroppedReason`]).
    LeadDropped,
    /// The operation's corner relief was not cut at all
    /// (`docs/specs/phase-2/design.md`, "Algorithms → Corner relief";
    /// [`ReliefSkippedReason`]).
    ReliefSkipped,
    /// A corner of the cleared area is not relieved because the notch
    /// does not fit it ([`ReliefCornerReason`]).
    ReliefCornerTooTight,
    /// A corner of the cleared area is not relieved because the main
    /// passes did not cut to full depth where the notch would start (a
    /// tab over it, or no wall pass), so the notch would plunge into
    /// uncut material.
    ReliefCornerNotCut,
    /// A Profile has a last pass, but its cut is one pass deep, so that
    /// pass is the last and no pass leaves stock.
    LastPassUnused,
    /// A Profile's last pass turns on an inside arc tighter than its
    /// stock to leave, where its feed is lowered only to the least the safety
    /// pass accepts, so its cutting edge moves faster than the feed.
    LastPassEdgeFaster,
    /// A Profile's last pass runs round an inside bend of a curve drawn
    /// as straight segments, which it does not slow down for, so tightly
    /// that its cutting edge there moves faster than the feed by more than
    /// a set factor.
    LastPassFlattenedCurve,
    /// An Engrave target path has fewer than two distinct points, so there
    /// is nothing to trace; it was skipped.
    EngravePathDegenerate,
    /// An Engrave enters or leaves a path a distance from one of its ends
    /// that is longer than the path, so it enters or leaves at the far
    /// end instead.
    EngravePointPastEnd,
    /// A closed target of this operation lies inside an outline an earlier
    /// operation cuts free of the stock, so the cut would run in a loose
    /// part (`docs/specs/phase-2/design.md`, "Operation-order warnings";
    /// research O8).
    CutInsideFreedPart,
    /// A target of this operation lies inside an outline an earlier
    /// Profile cuts through the stock round with tabs, so the cut would
    /// run in a part held only by those tabs, which can flex, chatter or
    /// break one (`docs/specs/phase-2/design.md`, "Operation-order
    /// warnings").
    CutInsideTabHeldPart,
    /// A tool is used by operations that do not run one after another, so
    /// it is fitted more than once. Operations are never reordered (D7);
    /// this is a hint.
    ToolChangeAvoidable,
    /// A Drill target is not a circle (or is an open path), so it was
    /// skipped.
    DrillTargetNotCircle,
    /// A Drill hole is narrower than the tool, so it was skipped: a Drill
    /// never moves sideways, so it would come out the tool's size.
    DrillHoleTooSmall,
    /// The drilling tool is wider than the hole it drills, and the
    /// operation's `allow_tool_wider_than_hole` is set, so the hole was
    /// drilled anyway and comes out the tool's size.
    DrillToolWiderThanHole,
    /// The peck depth is at least the depth of the operation's holes, so
    /// each is drilled in one plunge. Reported once per operation: every
    /// hole has the same depth.
    DrillPeckDeeperThanHole,
    /// The retract height is below the stock top, so it was raised to the
    /// top: the tool must never rapid into material.
    DrillRetractBelowStockTop,
    /// Every target of a Drill was skipped (not a circle, or narrower than
    /// the tool), so it drills nothing.
    DrillNoHoles,
    /// A countersink's target circle is at least as wide as the mouth
    /// (format 21; capability 44), so there is no seat to cut: the cone's
    /// rim would sit inside the hole. That hole is skipped.
    CountersinkMouthNotWiderThanHole,
    /// A Bore target is not a circle (or is an open path), so it was
    /// skipped (format 18).
    BoreTargetNotCircle,
    /// A Bore hole leaves the helix less than
    /// [`crate::BORE_MIN_HELIX_RADIUS_MM`] of radius: the tool, with
    /// the stock to leave, does not fit it or fits it too closely to spiral, so
    /// it was skipped.
    BoreNoRoom,
    /// A Bore hole is wider than twice the tool plus twice the stock to leave:
    /// the helix would leave a core standing in the middle, loose in a
    /// through hole, so it was skipped.
    BoreLeavesCore,
    /// Every target of a Bore was skipped, so it cuts nothing.
    BoreNoHoles,
    /// A rest Pocket's tool reaches nothing the Pocket it rests on left
    /// (`docs/specs/phase-2/design.md`, "Algorithms → Pocket", step 3), so
    /// it emits no toolpath.
    RestOfClearsNothing,
    /// A V-Carve target is an open path, which has no area to carve; it
    /// was skipped and the closed targets carved (format 20).
    VCarveTargetOpen,
    /// A V-Carve region is so thin that no medial axis survives two
    /// refinements of its sampling step, so nothing of it was carved
    /// (upstream `vcarveNoMedialAxis`).
    VCarveNoMedialAxis,
    /// A V-Carve region is so long for its width that the sample budget,
    /// not its shape, set its medial step (upstream
    /// `vcarveSamplingBudget`). Reported once per operation.
    VCarveSamplingBudget,
    /// An enabled earlier Pocket contains the targets of an operation cut
    /// from a start plane (a V-Carve), but its depth is not the start
    /// depth, so the start plane is not its floor
    /// (`docs/specs/phase-3/design.md`, "Start depth,
    /// `start_depth_mismatch` and `start_depth_uncleared`"; capability 41).
    StartDepthMismatch,
    /// A carve's clearing pass reaches none of the floor the passes before
    /// it left (format 20, capability 40): its end mill is too wide for
    /// the floor, or no narrower than one before it, so it has no run.
    ClearingNoRoom,
    /// A carve's clearing pass cuts with a wider end mill than the pass
    /// before it (format 20, capability 40); validation reports it too. It
    /// still runs on what it can reach.
    ClearingNotDescending,
    /// A male Inlay's design is mirrored, X about its targets' joint
    /// bounding box centre line, so the plug seats face down in the
    /// female (format 22, capability 45). A note, given once per male.
    InlayMaleMirrored,
    /// A male Inlay leaves less than [`dc_project::INLAY_MIN_PLUG_BASE_MM`]
    /// of board under its surround's floor (format 22); validation reports
    /// it too. The program is still cut.
    InlayPlugBaseThin,
    /// A male Inlay has clearing passes, but none fits the band's flat
    /// floor ring (or the V-bit's flank would reach past the band's edge
    /// at the stock top), so the band's outer edge is a V wall, cut by the
    /// V-bit, not the end mill's upright one.
    InlayBandEdgeVWall,
    /// A male Inlay's band runs past the board's edge and is clipped to
    /// it: with an open edge the board's edge is the plug's rim
    /// there, and a cut-out stops at it.
    InlayBandClipped,
    /// Two parts of an Inlay's design come closer than the merge distance
    /// ([`dc_project::INLAY_MERGE_MM`]), so both sides cut them as one
    /// shape, with no wall between them.
    InlayPartsMerged,
    /// A hole of an Inlay's design is narrower than the merge distance
    /// everywhere, so both sides cut it as part of the shape round it, with
    /// no wall there.
    InlayHoleFilled,
    /// An Inlay's male board has no thickness set, so its male is not cut
    /// and only its female's programs are written. Located at the
    /// male board's thickness, the value to measure ([`Warning::field`]).
    InlayMaleBoardUnset,
    /// A male Inlay with a drawn boundary has `margin_mm` or
    /// `outline_rounding_mm` set (format 26): the boundary replaces
    /// both. Validation reports it too.
    InlayMarginIgnored,
    /// An Inlay's boundary instance holds no part of its design (format
    /// 26); it still widens the band. Validation reports it too.
    InlayBoundaryEmpty,
    /// An Inlay's boundary shape has a hole (format 26), which the
    /// band ignores. Validation reports it too.
    InlayBoundaryHoleIgnored,
    /// A Photo V-Carve's `line_spacing_fraction` is below 1 (format 27),
    /// so its full-depth grooves overlap and leave no ridge between them.
    /// Validation reports it too.
    PhotoLinesOverlap,
    /// A V-Carve cut with a tapered ball nose has convex corners sharper
    /// than the bit's ball can follow below the surface
    /// (functional 49j): their walls meet in a round valley.
    TaperedCornersSoftened,
    /// An Inlay cut with a tapered ball nose rounds its design for the bit
    /// on both boards: its points by `R_min`, its notches
    /// by `w_t`. Once for points and once for notches.
    InlayRoundedForBit,
    /// An Inlay cut with a tapered ball nose has a glue gap below the
    /// bit's tangent height: the plug rides on the pocket's fillet.
    /// Validation reports it too.
    InlayGlueGapBelowBall,
    /// An Inlay cut with a tapered ball nose has a plug depth below the
    /// bit's tangent height: the plug's wall near the surface is
    /// the ball's. Validation reports it too.
    InlayPlugDepthBelowBall,
    /// A model's mesh has holes in its skin: at some level its section
    /// has no closed outline, only open pieces, so the model's whole
    /// outline was kept out of at that level (phase 7 functional spec,
    /// capability 148).
    SurfaceOpenMesh,
    /// The model was sampled more coarsely than the tool asks, to stay
    /// within the limit on a surface's size (capability 149).
    SurfaceSamplingReduced,
    /// The operation's floor is at or above the top of its models, so
    /// there is nothing between them to cut (capability 148).
    SurfaceNoDepth,
    /// A flat of the model had a level of its own, and the tool does
    /// not fit anywhere at it, so the flat keeps what the level above
    /// left (capability 148).
    SurfaceFloorCollapsed,
    /// A model reaches below the stock bottom, and is cut only as far
    /// as the stock goes (capability 148, S23).
    SurfaceBelowStock,
    /// Part of the model is deeper below the stock top than the flutes
    /// of the tool are long, for a tool that records a flute length
    /// (capability 148).
    SurfaceBeyondFlute,
    /// A Surface Finish's scallop height does not set the spacing of
    /// its passes, which are spaced by the stepover: its tool leaves no
    /// ridge a scallop height describes, or the ridge would be higher
    /// than a tapered ball nose's ball (capability 144).
    SurfaceScallopNotUsed,
    /// None of the surface a Surface Finish may cut is as steep as its
    /// slope range asks, so it cuts nothing (capabilities 144 and 148).
    SurfaceSlopeEmpty,
    /// A Waterline's added rings were spaced wider than asked, to keep
    /// the operation within the work one may take (capability 148).
    SurfaceRefinementCoarsened,
    /// A Waterline stopped adding rings between its levels at the most
    /// one operation may add (capability 148).
    SurfaceRefinementTruncated,
    /// A Surface Rough's tool fits at none of its levels: nothing above
    /// its models is wide enough for it, so it cuts nothing (capability
    /// 148). An error until 2026-12-06; a warning since, as
    /// [`WarningCode::PocketNoRoom`] is: an operation with nothing to
    /// cut is no reason to stop the others' export.
    SurfaceNoRoom,
    /// A rest rough cuts an inlet narrower than 1.1 times its tool as a
    /// full-width slot, with its tool's own feed and step-down
    /// (rest-rough spec, capability 227): a hint.
    RestRoughSlots,
    /// A surface operation cuts round a model down to the stock's
    /// bottom all the way round its outline, so the model comes free
    /// with nothing holding it (capability 148; the maintainer's
    /// decision of 2026-12-06).
    SurfaceFreesModel,
    /// A model that both sides of a two-sided project cut round is held
    /// to the stock in one short place once every operation is cut, so
    /// it can swing on it (two-sided functional spec, capability 164).
    PartOnOneTab,
    /// The bottom side's Surface Rough of a model is listed before the
    /// top side's Surface Finish of it: the list shows an order that is
    /// not the one cut, since the top side is always cut first
    /// (two-sided functional spec, capability 165).
    SideOrder,
    /// The carved surface under a carve on the model's surface is
    /// steeper than 45° (carved-inlay addendum, capability 206), within
    /// what its bit can follow: the glue gap across it is under 0.71 of
    /// its height.
    InlaySurfaceSteep,
    /// An end mill clears a carve's curved floor (capability 207,
    /// F4-4) and leaves steps over half the glue gap high.
    InlayFloorStepped,
}

impl WarningCode {
    /// The stable `snake_case` name of the code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OpenPathSkipped => "open_path_skipped",
            Self::SideNeedsOpenPath => "side_needs_open_path",
            Self::ToolTooLarge => "tool_too_large",
            Self::DuplicateShapeDropped => "duplicate_shape_dropped",
            Self::TabsOverlap => "tabs_overlap",
            Self::TabsOutsideCutRange => "tabs_outside_cut_range",
            Self::TabsCoverMostOfContour => "tabs_cover_most_of_contour",
            Self::TabOnHole => "tab_on_hole",
            Self::TabNotCrossed => "tab_not_crossed",
            Self::TabOffOutline => "tab_off_outline",
            Self::TabOnCorner => "tab_on_corner",
            Self::ToolpathsOverlap => "toolpaths_overlap",
            Self::PocketNoRoom => "pocket_no_room",
            Self::PocketIslandTooClose => "pocket_island_too_close",
            Self::EntryFallback => "entry_fallback",
            Self::HelixDiameterReduced => "helix_diameter_reduced",
            Self::LeadShrunk => "lead_shrunk",
            Self::LeadDropped => "lead_dropped",
            Self::ReliefSkipped => "relief_skipped",
            Self::ReliefCornerTooTight => "relief_corner_too_tight",
            Self::ReliefCornerNotCut => "relief_corner_not_cut",
            Self::LastPassUnused => "last_pass_unused",
            Self::LastPassEdgeFaster => "last_pass_edge_faster",
            Self::LastPassFlattenedCurve => "last_pass_flattened_curve",
            Self::EngravePathDegenerate => "engrave_path_degenerate",
            Self::EngravePointPastEnd => "engrave_point_past_end",
            Self::CutInsideFreedPart => "cut_inside_freed_part",
            Self::CutInsideTabHeldPart => "cut_inside_tab_held_part",
            Self::ToolChangeAvoidable => "tool_change_avoidable",
            Self::DrillTargetNotCircle => "drill_target_not_circle",
            Self::DrillHoleTooSmall => "drill_hole_too_small",
            Self::DrillToolWiderThanHole => "drill_tool_wider_than_hole",
            Self::DrillPeckDeeperThanHole => "drill_peck_deeper_than_hole",
            Self::DrillRetractBelowStockTop => "drill_retract_below_stock_top",
            Self::DrillNoHoles => "drill_no_holes",
            Self::CountersinkMouthNotWiderThanHole => "countersink_mouth_not_wider_than_hole",
            Self::BoreTargetNotCircle => "bore_target_not_circle",
            Self::BoreNoRoom => "bore_no_room",
            Self::BoreLeavesCore => "bore_leaves_core",
            Self::BoreNoHoles => "bore_no_holes",
            Self::RestOfClearsNothing => "rest_of_clears_nothing",
            Self::VCarveTargetOpen => "vcarve_target_open",
            Self::VCarveNoMedialAxis => "vcarve_no_medial_axis",
            Self::VCarveSamplingBudget => "vcarve_sampling_budget",
            Self::StartDepthMismatch => "start_depth_mismatch",
            Self::ClearingNoRoom => "clearing_no_room",
            Self::ClearingNotDescending => "clearing_not_descending",
            Self::InlayMaleMirrored => "inlay_male_mirrored",
            Self::InlayPlugBaseThin => "inlay_plug_base_thin",
            Self::InlayBandEdgeVWall => "inlay_band_edge_v_wall",
            Self::InlayBandClipped => "inlay_band_clipped",
            Self::InlayPartsMerged => "inlay_parts_merged",
            Self::InlayHoleFilled => "inlay_hole_filled",
            Self::InlayMaleBoardUnset => "inlay_male_board_unset",
            Self::InlayMarginIgnored => "inlay_margin_ignored",
            Self::InlayBoundaryEmpty => "inlay_boundary_empty",
            Self::InlayBoundaryHoleIgnored => "inlay_boundary_hole_ignored",
            Self::PhotoLinesOverlap => "photo_lines_overlap",
            Self::TaperedCornersSoftened => "tapered_corners_softened",
            Self::InlayRoundedForBit => "inlay_rounded_for_bit",
            Self::InlayGlueGapBelowBall => "inlay_glue_gap_below_ball",
            Self::InlayPlugDepthBelowBall => "inlay_plug_depth_below_ball",
            Self::SurfaceOpenMesh => "surface_open_mesh",
            Self::SurfaceSamplingReduced => "surface_sampling_reduced",
            Self::SurfaceNoDepth => "surface_no_depth",
            Self::SurfaceFloorCollapsed => "surface_floor_collapsed",
            Self::SurfaceBelowStock => "surface_below_stock",
            Self::SurfaceBeyondFlute => "surface_beyond_flute",
            Self::SurfaceScallopNotUsed => "surface_scallop_not_used",
            Self::SurfaceSlopeEmpty => "surface_slope_empty",
            Self::SurfaceRefinementCoarsened => "surface_refinement_coarsened",
            Self::SurfaceRefinementTruncated => "surface_refinement_truncated",
            Self::SurfaceNoRoom => "surface_no_room",
            Self::RestRoughSlots => "rest_rough_slots",
            Self::SurfaceFreesModel => "surface_frees_model",
            Self::PartOnOneTab => "part_on_one_tab",
            Self::SideOrder => "side_order",
            Self::InlaySurfaceSteep => "inlay_surface_steep",
            Self::InlayFloorStepped => "inlay_floor_stepped",
        }
    }
}

impl fmt::Display for WarningCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What kind of cut left the floor that holds an operation's footprint
/// at another depth than its start plane ([`Warning::StartDepthMismatch`],
/// [`dc_project::cleared_start_plane`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloorKind {
    /// A Pocket's floor, its depth.
    Pocket,
    /// A V-Carve's flat floor, its start depth plus its flat depth.
    VCarve,
}

/// Why an open path was skipped ([`Warning::OpenPathSkipped`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPathReason {
    /// A Pocket or an Inside or Outside Profile cannot cut an open path:
    /// it has no inside or outside.
    NoSide,
    /// An On line Profile's open path has no length.
    NoLength,
}

/// Why a tab stays on a corner ([`Warning::TabOnCorner`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabOnCornerReason {
    /// The bit's path is a corner wherever the tab could go: it turns 30°
    /// or more within one bit diameter all along it, as round a circle
    /// smaller than about two bit diameters.
    Everywhere,
    /// The places off the corner are more than half way to a neighbouring
    /// tab, on another tab, or past an open path's end.
    NoRoom,
}

/// Where the tab top lies outside the cut ([`Warning::TabsOutsideCutRange`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsRangeReason {
    /// No pass goes below the tab top, so the tabs change nothing.
    CutStopsAboveTab,
    /// The tab top is above the stock top; the tabs still apply.
    AboveStockTop,
}

/// What an island is too close to ([`Warning::PocketIslandTooClose`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandNeighbour {
    /// The pocket's wall.
    Wall,
    /// Another island, by its profile index.
    Island(usize),
}

/// Why a lead was not cut ([`Warning::LeadDropped`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeadDroppedReason {
    /// No lead-in fits the shape even at a quarter of the radius, so its
    /// passes start on the outline (below the tab top only, when only the
    /// tabs are in the way).
    NoRoom,
    /// No lead-out fits where the cut ends, so it stops on the outline.
    Exit,
    /// An On line Profile has no waste side for a lead, so the operation
    /// cuts without one.
    OnLine,
    /// A Left or Right Profile cuts open paths, which VCarve gives no lead
    /// either, so the operation cuts without one.
    OpenPath,
}

/// Why an operation's corner relief was not cut at all
/// ([`Warning::ReliefSkipped`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReliefSkippedReason {
    /// The tool has no step-down, which the relief pass steps down at.
    NoStepDown,
    /// An On line Profile has no waste side to put a notch in.
    OnLine,
    /// A Left or Right Profile cuts open paths, whose corners have no
    /// inside or outside to relieve.
    OpenPath,
}

/// Why a corner's notch does not fit it ([`Warning::ReliefCornerTooTight`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReliefCornerReason {
    /// An edge beside the corner is shorter than the tool is wide.
    ShortEdge,
    /// The tool-centre path does not turn the corner within reach.
    NoWallPath,
    /// The notch would bring the cutter nearer another wall than its
    /// radius, cutting into the material past that wall too: past a part
    /// thinner there than the notch is deep, or into an island.
    NearOtherWall,
}

/// Something the user should know about that still yields a safe toolpath:
/// one variant per [`WarningCode`], with the things involved. Its
/// [`Display`](fmt::Display) is a plain sentence, values rounded for
/// display; the operation is not named, the caller says which operation
/// the warning came from.
#[derive(Debug, Clone, PartialEq)]
pub enum Warning {
    /// [`WarningCode::OpenPathSkipped`].
    OpenPathSkipped {
        /// The open path.
        shape: ShapeRef,
        /// Why it cannot be cut.
        reason: OpenPathReason,
    },
    /// [`WarningCode::SideNeedsOpenPath`].
    SideNeedsOpenPath {
        /// The closed outline.
        shape: ShapeRef,
    },
    /// [`WarningCode::ToolTooLarge`].
    ToolTooLarge {
        /// The shape not cut.
        shape: ShapeRef,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The tool's diameter.
        diameter_mm: f64,
    },
    /// [`WarningCode::DuplicateShapeDropped`].
    DuplicateShapeDropped {
        /// The shape dropped.
        shape: ShapeRef,
        /// The earlier shape it duplicates, which is cut.
        duplicate_of: ShapeRef,
    },
    /// [`WarningCode::TabsOverlap`].
    TabsOverlap {
        /// The operation.
        op: OperationId,
        /// The tool-centre contour, 0-based in cut order.
        contour: usize,
        /// The shape the contour is cut for, when it is known.
        shape: Option<ShapeRef>,
        /// The contour's length.
        path_length_mm: f64,
    },
    /// [`WarningCode::TabsOutsideCutRange`].
    TabsOutsideCutRange {
        /// The operation.
        op: OperationId,
        /// Which side of the cut the tab top lies on.
        reason: TabsRangeReason,
        /// The tab top, above the stock bottom.
        tab_top_mm: f64,
        /// The deepest pass, above the stock bottom.
        deepest_pass_z_mm: f64,
        /// The stock top, above the stock bottom.
        stock_top_mm: f64,
    },
    /// [`WarningCode::TabsCoverMostOfContour`].
    TabsCoverMostOfContour {
        /// The operation.
        op: OperationId,
        /// The tool-centre contour, 0-based in cut order.
        contour: usize,
        /// The shape the contour is cut for, when it is known.
        shape: Option<ShapeRef>,
        /// The contour's length.
        path_length_mm: f64,
        /// How many tabs the placement asked for on it.
        tab_count: usize,
        /// The tab width as set.
        tab_width_mm: f64,
        /// The tool diameter.
        diameter_mm: f64,
        /// One tab's length of path: width plus tool diameter.
        tab_span_mm: f64,
        /// `tab_count` times `tab_span_mm`.
        tab_total_mm: f64,
        /// How many tabs are cut on it: the most that cover at most half,
        /// fewer than `tab_count`, possibly none.
        cut_count: usize,
        /// The widest tab at `tab_count` that covers at most half; `None`
        /// when none fits.
        max_width_mm: Option<f64>,
        /// The tabs are placed tabs, all cut as placed, rather than
        /// a tab request cut down.
        placed: bool,
    },
    /// [`WarningCode::TabOnHole`].
    TabOnHole {
        /// The operation.
        op: OperationId,
        /// The tab.
        tab: TabId,
        /// The hole it is on.
        shape: ShapeRef,
    },
    /// [`WarningCode::TabNotCrossed`].
    TabNotCrossed {
        /// The tab.
        tab: TabId,
        /// The outline it is placed on.
        shape: ShapeRef,
    },
    /// [`WarningCode::TabOffOutline`].
    TabOffOutline {
        /// The tab.
        tab: TabId,
        /// The outline it is placed on.
        shape: ShapeRef,
        /// How far the tab's point is from the outline, mm in project
        /// space.
        off_mm: f64,
        /// The distance past which it warns, mm: the tab's width plus the
        /// widest bit of the Profiles that cross it.
        limit_mm: f64,
    },
    /// [`WarningCode::TabOnCorner`].
    TabOnCorner {
        /// The operation.
        op: OperationId,
        /// The outline the tab is on.
        shape: ShapeRef,
        /// Where the tab is centred, mm along the bit's path from its
        /// start (from its first vertex as drawn on an open path).
        distance_mm: f64,
        /// Why it could not move off.
        reason: TabOnCornerReason,
    },
    /// [`WarningCode::ToolpathsOverlap`].
    ToolpathsOverlap {
        /// The shape cut first.
        shape: ShapeRef,
        /// The shape whose material it cuts into.
        other: ShapeRef,
        /// The smallest distance between the two shapes' lines.
        gap_mm: f64,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The tool's diameter.
        diameter_mm: f64,
        /// The gap this side needs: the diameter for Outside, the radius
        /// for On line.
        needed_mm: f64,
    },
    /// [`WarningCode::PocketNoRoom`].
    PocketNoRoom {
        /// The operation.
        op: OperationId,
        /// The shape not cut.
        shape: ShapeRef,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The tool's diameter.
        diameter_mm: f64,
    },
    /// [`WarningCode::PocketIslandTooClose`].
    PocketIslandTooClose {
        /// The operation.
        op: OperationId,
        /// The pocket's outline.
        shape: ShapeRef,
        /// The island's profile index.
        island: usize,
        /// What the island is too close to.
        other: IslandNeighbour,
        /// The distance between them.
        gap_mm: f64,
        /// The distance the tool needs: `diameter_mm + 2 × stock_to_leave_mm`.
        needed_mm: f64,
        /// The operation's stock to leave.
        stock_to_leave_mm: f64,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The tool's diameter.
        diameter_mm: f64,
    },
    /// [`WarningCode::EntryFallback`].
    EntryFallback {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The entry asked for: a ramp or a helix.
        requested: EntryKind,
        /// The entry used: a ramp or a plunge.
        used: EntryKind,
        /// Why the one asked for was not used.
        reason: FallbackReason,
    },
    /// [`WarningCode::HelixDiameterReduced`].
    HelixDiameterReduced {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The helix diameter asked for.
        requested_mm: f64,
        /// The smallest helix diameter cut in the shape.
        used_mm: f64,
    },
    /// [`WarningCode::LeadShrunk`].
    LeadShrunk {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The lead radius asked for.
        requested_mm: f64,
        /// The smallest radius cut on the shape.
        used_mm: f64,
        /// The sweep asked for.
        requested_sweep_deg: f64,
        /// The smallest sweep cut.
        used_sweep_deg: f64,
    },
    /// [`WarningCode::LeadDropped`].
    LeadDropped {
        /// The operation.
        op: OperationId,
        /// The shape, for [`LeadDroppedReason::NoRoom`] and
        /// [`LeadDroppedReason::Exit`].
        shape: Option<ShapeRef>,
        /// Why the lead is not cut.
        reason: LeadDroppedReason,
    },
    /// [`WarningCode::ReliefSkipped`].
    ReliefSkipped {
        /// The operation.
        op: OperationId,
        /// The relief asked for.
        requested: CornerRelief,
        /// Why none was cut.
        reason: ReliefSkippedReason,
    },
    /// [`WarningCode::ReliefCornerTooTight`].
    ReliefCornerTooTight {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The corner's X.
        x_mm: f64,
        /// The corner's Y.
        y_mm: f64,
        /// Why the notch does not fit.
        reason: ReliefCornerReason,
    },
    /// [`WarningCode::ReliefCornerNotCut`].
    ReliefCornerNotCut {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The corner's X.
        x_mm: f64,
        /// The corner's Y.
        y_mm: f64,
    },
    /// [`WarningCode::LastPassUnused`].
    LastPassUnused {
        /// The operation.
        op: OperationId,
    },
    /// [`WarningCode::LastPassEdgeFaster`].
    LastPassEdgeFaster {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The tightest such arc's radius, the tool centre's, mm.
        radius_mm: f64,
        /// The stock to leave, mm.
        stock_to_leave_mm: f64,
        /// The feed the arc runs at, mm/min.
        feed_mm_min: f64,
        /// How many times the feed the cutting edge moves at there.
        edge_ratio: f64,
    },
    /// [`WarningCode::LastPassFlattenedCurve`].
    LastPassFlattenedCurve {
        /// The operation.
        op: OperationId,
        /// The shape.
        shape: ShapeRef,
        /// The tightest bend's estimated radius, the tool centre's, mm.
        radius_mm: f64,
        /// Where on the tool path that bend is, X, mm.
        x_mm: f64,
        /// Where on the tool path that bend is, Y, mm.
        y_mm: f64,
        /// About how many times the feed the cutting edge moves at there.
        edge_ratio: f64,
    },
    /// [`WarningCode::EngravePathDegenerate`].
    EngravePathDegenerate {
        /// The operation.
        op: OperationId,
        /// The path skipped.
        shape: ShapeRef,
    },
    /// [`WarningCode::EngravePointPastEnd`].
    EngravePointPastEnd {
        /// The operation.
        op: OperationId,
        /// The path.
        shape: ShapeRef,
        /// The distance's field in the operation
        /// (`enter.from_start.distance_mm`).
        field: &'static str,
        /// The distance asked for, mm.
        distance_mm: f64,
        /// The path's length, mm.
        length_mm: f64,
    },
    /// [`WarningCode::CutInsideFreedPart`].
    CutInsideFreedPart {
        /// This operation.
        op: OperationId,
        /// The earlier operation that frees the part.
        earlier_op: OperationId,
        /// The shape this operation cuts.
        shape: ShapeRef,
        /// The outline the earlier operation frees.
        freed: ShapeRef,
    },
    /// [`WarningCode::CutInsideTabHeldPart`].
    CutInsideTabHeldPart {
        /// This operation.
        op: OperationId,
        /// The earlier Profile whose tabs alone hold the part.
        earlier_op: OperationId,
        /// The shape this operation cuts.
        shape: ShapeRef,
        /// The innermost outline round `shape` that the earlier Profile
        /// cuts through the stock with tabs.
        held: ShapeRef,
    },
    /// [`WarningCode::ToolChangeAvoidable`].
    ToolChangeAvoidable {
        /// The tool's id.
        tool_id: ToolId,
        /// The tool's name, or `?` when the project has no such tool.
        tool: String,
        /// Every enabled operation using the tool, in order.
        ops: Vec<OperationId>,
    },
    /// [`WarningCode::DrillTargetNotCircle`].
    DrillTargetNotCircle {
        /// The operation.
        op: OperationId,
        /// The shape skipped.
        shape: ShapeRef,
    },
    /// [`WarningCode::DrillHoleTooSmall`].
    DrillHoleTooSmall {
        /// The operation.
        op: OperationId,
        /// The hole skipped.
        shape: ShapeRef,
        /// The hole's diameter.
        hole_mm: f64,
        /// The tool's diameter.
        tool_mm: f64,
    },
    /// [`WarningCode::DrillToolWiderThanHole`].
    DrillToolWiderThanHole {
        /// The operation.
        op: OperationId,
        /// The hole.
        shape: ShapeRef,
        /// The hole's diameter.
        hole_mm: f64,
        /// The tool's diameter.
        tool_mm: f64,
    },
    /// [`WarningCode::DrillPeckDeeperThanHole`].
    DrillPeckDeeperThanHole {
        /// The operation.
        op: OperationId,
        /// The peck depth.
        peck_mm: f64,
        /// The holes' depth.
        depth_mm: f64,
    },
    /// [`WarningCode::DrillRetractBelowStockTop`].
    DrillRetractBelowStockTop {
        /// The operation.
        op: OperationId,
        /// The height above the stock top as set, negative.
        requested_mm: f64,
        /// The height used: 0.
        used_mm: f64,
    },
    /// [`WarningCode::DrillNoHoles`].
    DrillNoHoles {
        /// The operation.
        op: OperationId,
    },
    /// [`WarningCode::CountersinkMouthNotWiderThanHole`].
    CountersinkMouthNotWiderThanHole {
        /// The operation.
        op: OperationId,
        /// The hole skipped.
        shape: ShapeRef,
        /// The mouth's diameter, mm.
        mouth_mm: f64,
        /// The hole's diameter, mm.
        hole_mm: f64,
    },
    /// [`WarningCode::BoreTargetNotCircle`].
    BoreTargetNotCircle {
        /// The operation.
        op: OperationId,
        /// The shape skipped.
        shape: ShapeRef,
    },
    /// [`WarningCode::BoreNoRoom`].
    BoreNoRoom {
        /// The operation.
        op: OperationId,
        /// The hole skipped.
        shape: ShapeRef,
        /// The hole's diameter.
        hole_mm: f64,
        /// The tool's diameter.
        tool_mm: f64,
        /// The operation's radial stock to leave.
        stock_to_leave_mm: f64,
        /// The hole is the tool's size within the flatten tolerance or
        /// wider, so a Drill cuts it.
        drill_fits: bool,
    },
    /// [`WarningCode::BoreLeavesCore`].
    BoreLeavesCore {
        /// The operation.
        op: OperationId,
        /// The hole skipped.
        shape: ShapeRef,
        /// The hole's diameter.
        hole_mm: f64,
        /// The tool's diameter.
        tool_mm: f64,
        /// The operation's radial stock to leave.
        stock_to_leave_mm: f64,
        /// The diameter of the core the helix would leave.
        core_mm: f64,
    },
    /// [`WarningCode::BoreNoHoles`].
    BoreNoHoles {
        /// The operation.
        op: OperationId,
    },
    /// [`WarningCode::RestOfClearsNothing`].
    RestOfClearsNothing {
        /// The operation.
        op: OperationId,
        /// The operation it rests on.
        rest_of: OperationId,
        /// This operation's tool name.
        tool: String,
        /// This operation's tool id.
        tool_id: ToolId,
    },
    /// [`WarningCode::VCarveTargetOpen`].
    VCarveTargetOpen {
        /// The operation.
        op: OperationId,
        /// The open path skipped.
        shape: ShapeRef,
    },
    /// [`WarningCode::VCarveNoMedialAxis`].
    VCarveNoMedialAxis {
        /// The operation.
        op: OperationId,
        /// The region's outline.
        shape: ShapeRef,
    },
    /// [`WarningCode::VCarveSamplingBudget`].
    VCarveSamplingBudget {
        /// The operation.
        op: OperationId,
        /// The medial step the budget set, mm.
        resolution_mm: f64,
    },
    /// [`WarningCode::StartDepthMismatch`].
    StartDepthMismatch {
        /// The operation cut from the start plane.
        op: OperationId,
        /// The earlier operation whose floor holds the footprint: the
        /// containing Pocket, or a V-Carve with a flat depth.
        cleared_by: OperationId,
        /// Which of the two it is.
        floor: FloorKind,
        /// What of the operation the floor holds, as the message names it:
        /// a V-Carve's targets, a countersink's bit at each hole,
        /// a Photo V-Carve's picture's footprint.
        footprint: StartFootprint,
        /// The operation's start depth below the stock top.
        start_depth_mm: f64,
        /// The floor's depth below the stock top: the Pocket's depth
        /// (`None` when it has none set), or the V-Carve's start depth
        /// plus its flat depth.
        floor_depth_mm: Option<f64>,
    },
    /// [`WarningCode::ClearingNoRoom`].
    ClearingNoRoom {
        /// The carve.
        op: OperationId,
        /// The pass's end mill's name.
        tool: String,
        /// Its id.
        tool_id: ToolId,
        /// Its diameter, mm.
        diameter_mm: f64,
    },
    /// [`WarningCode::ClearingNotDescending`].
    ClearingNotDescending {
        /// The carve.
        op: OperationId,
        /// The pass's end mill.
        tool: ToolId,
        /// Its diameter, mm.
        diameter_mm: f64,
        /// The end mill of the pass before it.
        earlier_tool: ToolId,
        /// That one's diameter, mm.
        earlier_diameter_mm: f64,
    },
    /// [`WarningCode::InlayMaleMirrored`].
    InlayMaleMirrored {
        /// The male Inlay.
        op: OperationId,
        /// The mirror line's X, mm, project space.
        axis_x_mm: f64,
    },
    /// [`WarningCode::InlayPlugBaseThin`].
    InlayPlugBaseThin {
        /// The male Inlay.
        op: OperationId,
        /// The board left under the surround's floor, mm.
        base_mm: f64,
    },
    /// [`WarningCode::InlayBandEdgeVWall`].
    InlayBandEdgeVWall {
        /// The male Inlay.
        op: OperationId,
        /// The least margin that would let a clearing pass cut the edge,
        /// mm ([`dc_project::BandEdge::VWall`]).
        margin_needed_mm: f64,
    },
    /// [`WarningCode::InlayBandClipped`].
    InlayBandClipped {
        /// The male Inlay.
        op: OperationId,
        /// The stock edges that clip the band, in [`StockEdge::ALL`]'s
        /// order.
        edges: Vec<StockEdge>,
        /// Whether the band's edge is open, so it is clipped to the
        /// board's edge itself; a V wall is clipped the V-bit's radius
        /// inside it.
        open: bool,
        /// The narrowest band left where it is clipped: the least distance
        /// from the design to a clipping edge, less how far inside it the
        /// band is clipped, mm.
        narrowest_mm: f64,
    },
    /// [`WarningCode::InlayPartsMerged`].
    InlayPartsMerged {
        /// The Inlay.
        op: OperationId,
        /// The one shape.
        first: ShapeRef,
        /// The other.
        second: ShapeRef,
        /// Where they come nearest, the middle of the gap, mm, as drawn
        /// (the male's design before its mirror).
        x_mm: f64,
        /// See `x_mm`.
        y_mm: f64,
        /// The gap there, mm.
        gap_mm: f64,
        /// The merge distance, mm.
        merge_mm: f64,
    },
    /// [`WarningCode::InlayHoleFilled`].
    InlayHoleFilled {
        /// The Inlay.
        op: OperationId,
        /// The hole.
        hole: ShapeRef,
        /// The middle of the hole's box, mm, as drawn (the male's design
        /// before its mirror).
        x_mm: f64,
        /// See `x_mm`.
        y_mm: f64,
        /// The hole's mean width, mm.
        width_mm: f64,
        /// The merge distance, mm.
        merge_mm: f64,
    },
    /// [`WarningCode::InlayMaleBoardUnset`].
    InlayMaleBoardUnset {
        /// The Inlay.
        op: OperationId,
    },
    /// [`WarningCode::InlayMarginIgnored`].
    InlayMarginIgnored {
        /// The Inlay.
        op: OperationId,
        /// `margin_mm` or `outline_rounding_mm`.
        field: &'static str,
    },
    /// [`WarningCode::InlayBoundaryEmpty`].
    InlayBoundaryEmpty {
        /// The Inlay.
        op: OperationId,
        /// The entry's place in `boundary`.
        index: usize,
        /// The instance.
        instance: InstanceId,
        /// The instance's display name.
        instance_name: String,
    },
    /// [`WarningCode::InlayBoundaryHoleIgnored`].
    InlayBoundaryHoleIgnored {
        /// The Inlay.
        op: OperationId,
        /// The entry's place in `boundary`.
        index: usize,
        /// The instance.
        instance: InstanceId,
        /// The instance's display name.
        instance_name: String,
        /// The hole's profile, its place in the instance's definition.
        profile: usize,
    },
    /// [`WarningCode::PhotoLinesOverlap`].
    PhotoLinesOverlap {
        /// The Photo V-Carve.
        op: OperationId,
        /// Its `line_spacing_fraction`, below 1.
        fraction: f64,
    },
    /// [`WarningCode::TaperedCornersSoftened`]: the carve's regions differ
    /// from their opening by the bit's `w_t` (`(X ⊖ w_t) ⊕ w_t`, round
    /// joins) by more than the flatten tolerance, in `count` pieces.
    TaperedCornersSoftened {
        /// The V-Carve.
        op: OperationId,
        /// How many pieces of the carve the opening changes.
        count: usize,
        /// Where the farthest change is, mm, project space: the point of
        /// the outline as drawn that lies farthest from the opening.
        x_mm: f64,
        /// See `x_mm`.
        y_mm: f64,
        /// How far that point lies from the opening, mm.
        change_mm: f64,
        /// The radius a corner must be rounded by to be cut as drawn: the
        /// bit's `w_t = ρ cos β`, mm.
        radius_mm: f64,
    },
    /// [`WarningCode::InlayRoundedForBit`]: the Inlay's design, rounded for
    /// its tapered ball nose (`X′ = ((((X ⊖ R_min) ⊕ R_min) ⊕ w_t) ⊖
    /// w_t)`), differs from the design by more than the flatten tolerance.
    InlayRoundedForBit {
        /// The Inlay.
        op: OperationId,
        /// Points (`R_min`) or notches (`w_t`).
        kind: CornerKind,
        /// Where the largest change is, mm, project space, as drawn (the
        /// male's mirrored back).
        x_mm: f64,
        /// See `x_mm`.
        y_mm: f64,
        /// How far the outline moved there, mm.
        change_mm: f64,
        /// The radius it was rounded by, mm.
        radius_mm: f64,
    },
    /// [`WarningCode::InlayGlueGapBelowBall`].
    InlayGlueGapBelowBall {
        /// The Inlay.
        op: OperationId,
        /// `glue_gap_mm`.
        glue_gap_mm: f64,
        /// The bit's tangent height `h_t`, mm.
        tangent_height_mm: f64,
        /// How far the plug stands proud, mm.
        lift_mm: f64,
        /// How far its walls open at the surface, mm.
        wall_gap_mm: f64,
    },
    /// [`WarningCode::InlayPlugDepthBelowBall`].
    InlayPlugDepthBelowBall {
        /// The Inlay.
        op: OperationId,
        /// `plug_depth_mm`.
        plug_depth_mm: f64,
        /// The bit's tangent height `h_t`, mm.
        tangent_height_mm: f64,
        /// The widest gap at the plug's wall, mm.
        wall_gap_mm: f64,
    },
    /// [`WarningCode::SurfaceOpenMesh`].
    SurfaceOpenMesh {
        /// The surface operation.
        op: OperationId,
    },
    /// [`WarningCode::SurfaceSamplingReduced`].
    SurfaceSamplingReduced {
        /// The surface operation.
        op: OperationId,
        /// The cell the tool and its spacing ask for, mm.
        asked_mm: f64,
        /// The cell the model was sampled with, mm.
        used_mm: f64,
    },
    /// [`WarningCode::SurfaceNoDepth`].
    SurfaceNoDepth {
        /// The surface operation.
        op: OperationId,
        /// The operation's floor, mm above the stock bottom.
        floor_z_mm: f64,
        /// The top of its models, mm above the stock bottom.
        top_z_mm: f64,
    },
    /// [`WarningCode::SurfaceFloorCollapsed`].
    SurfaceFloorCollapsed {
        /// The surface operation.
        op: OperationId,
        /// The level the flat asked for, mm above the stock bottom.
        z_mm: f64,
    },
    /// [`WarningCode::SurfaceBelowStock`].
    SurfaceBelowStock {
        /// The surface operation.
        op: OperationId,
        /// How far below the stock bottom its lowest model reaches, mm.
        by_mm: f64,
    },
    /// [`WarningCode::SurfaceBeyondFlute`].
    SurfaceBeyondFlute {
        /// The surface operation.
        op: OperationId,
        /// The tool's flute length, mm.
        flute_length_mm: f64,
        /// How much deeper below the stock top than the flutes are long
        /// the tool's tip goes, mm.
        by_mm: f64,
    },
    /// [`WarningCode::SurfaceScallopNotUsed`].
    SurfaceScallopNotUsed {
        /// The surface operation.
        op: OperationId,
        /// `scallop_height_mm` as set.
        scallop_height_mm: f64,
        /// The height a tapered ball nose's ball ends at, mm, which the
        /// scallop height is not below; `None` for a tool with no ball.
        ball_height_mm: Option<f64>,
        /// The spacing used, mm: the stepover's.
        spacing_mm: f64,
    },
    /// [`WarningCode::SurfaceSlopeEmpty`].
    SurfaceSlopeEmpty {
        /// The surface operation.
        op: OperationId,
        /// The least slope it cuts, degrees from horizontal: 0 when
        /// `slope_min_deg` is unset.
        slope_min_deg: f64,
        /// The greatest slope it cuts, degrees: 90 when
        /// `slope_max_deg` is unset.
        slope_max_deg: f64,
    },
    /// [`WarningCode::SurfaceRefinementCoarsened`].
    SurfaceRefinementCoarsened {
        /// The surface operation.
        op: OperationId,
        /// The spacing its settings ask of the added rings, mm.
        requested_mm: f64,
        /// The spacing they were laid at, mm.
        effective_mm: f64,
    },
    /// [`WarningCode::SurfaceRefinementTruncated`].
    SurfaceRefinementTruncated {
        /// The surface operation.
        op: OperationId,
        /// How many rings were added before it stopped.
        rings: u64,
    },
    /// [`WarningCode::RestRoughSlots`].
    RestRoughSlots {
        /// The rest rough.
        op: OperationId,
        /// How many inlets it cuts as a slot somewhere.
        places: usize,
        /// The deepest level it cuts one at, mm below the stock top.
        deepest_mm: f64,
    },
    /// [`WarningCode::SurfaceNoRoom`].
    SurfaceNoRoom {
        /// The Surface Rough.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The tool's diameter, mm.
        diameter_mm: f64,
        /// Whether its boundary is *To the model's edge*, where nothing
        /// is cut outside the models' outline below their rim: what is
        /// too narrow is then what is above the models inside it.
        to_edge: bool,
    },
    /// [`WarningCode::SurfaceFreesModel`].
    SurfaceFreesModel {
        /// The surface operation.
        op: OperationId,
        /// The model's instance.
        instance: InstanceId,
        /// Whether the operation's boundary is *To the model's edge*.
        to_edge: bool,
    },
    /// [`WarningCode::PartOnOneTab`].
    PartOnOneTab {
        /// The model's instance.
        instance: InstanceId,
        /// Its name.
        instance_name: String,
        /// How long the one place it is held along is, mm of its
        /// outline.
        held_mm: f64,
    },
    /// [`WarningCode::SideOrder`].
    SideOrder {
        /// The bottom side's Surface Rough.
        rough: OperationId,
        /// The top side's Surface Finish listed after it.
        finish: OperationId,
        /// The model both cut.
        instance: InstanceId,
    },
    /// [`WarningCode::InlaySurfaceSteep`].
    InlaySurfaceSteep {
        /// The carve.
        op: OperationId,
        /// Where it is steepest, mm.
        x_mm: f64,
        /// Where it is steepest, mm.
        y_mm: f64,
        /// How steep, degrees.
        slope_deg: f64,
    },
    /// [`WarningCode::InlayFloorStepped`].
    InlayFloorStepped {
        /// The carve.
        op: OperationId,
        /// The clearing pass's end mill.
        tool: ToolId,
        /// How high its steps are, mm: its step-over times the floor's
        /// steepest slope under it.
        step_mm: f64,
    },
}

impl Warning {
    /// The value of the project the warning is about, as validation names
    /// fields (`operations[op1].male_board.thickness_mm`), for the
    /// warnings about one value; `None` for the others.
    #[must_use]
    pub fn field(&self) -> Option<String> {
        match self {
            Self::InlayMaleBoardUnset { op } => {
                Some(format!("operations[{op}].male_board.thickness_mm"))
            }
            Self::InlayMarginIgnored { op, field }
            | Self::EngravePointPastEnd { op, field, .. } => {
                Some(format!("operations[{op}].{field}"))
            }
            Self::InlayBoundaryEmpty { op, index, .. }
            | Self::InlayBoundaryHoleIgnored { op, index, .. } => {
                Some(format!("operations[{op}].boundary[{index}]"))
            }
            Self::PhotoLinesOverlap { op, .. } => {
                Some(format!("operations[{op}].line_spacing_fraction"))
            }
            Self::InlayGlueGapBelowBall { op, .. } => Some(format!("operations[{op}].glue_gap_mm")),
            Self::InlayPlugDepthBelowBall { op, .. } => {
                Some(format!("operations[{op}].plug_depth_mm"))
            }
            _ => None,
        }
    }
    /// What happened.
    #[must_use]
    pub const fn code(&self) -> WarningCode {
        match self {
            Self::OpenPathSkipped { .. } => WarningCode::OpenPathSkipped,
            Self::SideNeedsOpenPath { .. } => WarningCode::SideNeedsOpenPath,
            Self::ToolTooLarge { .. } => WarningCode::ToolTooLarge,
            Self::DuplicateShapeDropped { .. } => WarningCode::DuplicateShapeDropped,
            Self::TabsOverlap { .. } => WarningCode::TabsOverlap,
            Self::TabsOutsideCutRange { .. } => WarningCode::TabsOutsideCutRange,
            Self::TabsCoverMostOfContour { .. } => WarningCode::TabsCoverMostOfContour,
            Self::TabOnHole { .. } => WarningCode::TabOnHole,
            Self::TabNotCrossed { .. } => WarningCode::TabNotCrossed,
            Self::TabOffOutline { .. } => WarningCode::TabOffOutline,
            Self::TabOnCorner { .. } => WarningCode::TabOnCorner,
            Self::ToolpathsOverlap { .. } => WarningCode::ToolpathsOverlap,
            Self::PocketNoRoom { .. } => WarningCode::PocketNoRoom,
            Self::PocketIslandTooClose { .. } => WarningCode::PocketIslandTooClose,
            Self::EntryFallback { .. } => WarningCode::EntryFallback,
            Self::HelixDiameterReduced { .. } => WarningCode::HelixDiameterReduced,
            Self::LeadShrunk { .. } => WarningCode::LeadShrunk,
            Self::LeadDropped { .. } => WarningCode::LeadDropped,
            Self::ReliefSkipped { .. } => WarningCode::ReliefSkipped,
            Self::ReliefCornerTooTight { .. } => WarningCode::ReliefCornerTooTight,
            Self::ReliefCornerNotCut { .. } => WarningCode::ReliefCornerNotCut,
            Self::LastPassUnused { .. } => WarningCode::LastPassUnused,
            Self::LastPassEdgeFaster { .. } => WarningCode::LastPassEdgeFaster,
            Self::LastPassFlattenedCurve { .. } => WarningCode::LastPassFlattenedCurve,
            Self::EngravePathDegenerate { .. } => WarningCode::EngravePathDegenerate,
            Self::EngravePointPastEnd { .. } => WarningCode::EngravePointPastEnd,
            Self::CutInsideFreedPart { .. } => WarningCode::CutInsideFreedPart,
            Self::CutInsideTabHeldPart { .. } => WarningCode::CutInsideTabHeldPart,
            Self::ToolChangeAvoidable { .. } => WarningCode::ToolChangeAvoidable,
            Self::DrillTargetNotCircle { .. } => WarningCode::DrillTargetNotCircle,
            Self::DrillHoleTooSmall { .. } => WarningCode::DrillHoleTooSmall,
            Self::DrillToolWiderThanHole { .. } => WarningCode::DrillToolWiderThanHole,
            Self::DrillPeckDeeperThanHole { .. } => WarningCode::DrillPeckDeeperThanHole,
            Self::DrillRetractBelowStockTop { .. } => WarningCode::DrillRetractBelowStockTop,
            Self::DrillNoHoles { .. } => WarningCode::DrillNoHoles,
            Self::CountersinkMouthNotWiderThanHole { .. } => {
                WarningCode::CountersinkMouthNotWiderThanHole
            }
            Self::BoreTargetNotCircle { .. } => WarningCode::BoreTargetNotCircle,
            Self::BoreNoRoom { .. } => WarningCode::BoreNoRoom,
            Self::BoreLeavesCore { .. } => WarningCode::BoreLeavesCore,
            Self::BoreNoHoles { .. } => WarningCode::BoreNoHoles,
            Self::RestOfClearsNothing { .. } => WarningCode::RestOfClearsNothing,
            Self::VCarveTargetOpen { .. } => WarningCode::VCarveTargetOpen,
            Self::VCarveNoMedialAxis { .. } => WarningCode::VCarveNoMedialAxis,
            Self::VCarveSamplingBudget { .. } => WarningCode::VCarveSamplingBudget,
            Self::StartDepthMismatch { .. } => WarningCode::StartDepthMismatch,
            Self::ClearingNoRoom { .. } => WarningCode::ClearingNoRoom,
            Self::ClearingNotDescending { .. } => WarningCode::ClearingNotDescending,
            Self::InlayMaleMirrored { .. } => WarningCode::InlayMaleMirrored,
            Self::InlayPlugBaseThin { .. } => WarningCode::InlayPlugBaseThin,
            Self::InlayBandEdgeVWall { .. } => WarningCode::InlayBandEdgeVWall,
            Self::InlayBandClipped { .. } => WarningCode::InlayBandClipped,
            Self::InlayPartsMerged { .. } => WarningCode::InlayPartsMerged,
            Self::InlayHoleFilled { .. } => WarningCode::InlayHoleFilled,
            Self::InlayMaleBoardUnset { .. } => WarningCode::InlayMaleBoardUnset,
            Self::InlayMarginIgnored { .. } => WarningCode::InlayMarginIgnored,
            Self::InlayBoundaryEmpty { .. } => WarningCode::InlayBoundaryEmpty,
            Self::InlayBoundaryHoleIgnored { .. } => WarningCode::InlayBoundaryHoleIgnored,
            Self::PhotoLinesOverlap { .. } => WarningCode::PhotoLinesOverlap,
            Self::TaperedCornersSoftened { .. } => WarningCode::TaperedCornersSoftened,
            Self::InlayRoundedForBit { .. } => WarningCode::InlayRoundedForBit,
            Self::InlayGlueGapBelowBall { .. } => WarningCode::InlayGlueGapBelowBall,
            Self::InlayPlugDepthBelowBall { .. } => WarningCode::InlayPlugDepthBelowBall,
            Self::SurfaceOpenMesh { .. } => WarningCode::SurfaceOpenMesh,
            Self::SurfaceSamplingReduced { .. } => WarningCode::SurfaceSamplingReduced,
            Self::SurfaceNoDepth { .. } => WarningCode::SurfaceNoDepth,
            Self::SurfaceFloorCollapsed { .. } => WarningCode::SurfaceFloorCollapsed,
            Self::SurfaceBelowStock { .. } => WarningCode::SurfaceBelowStock,
            Self::SurfaceBeyondFlute { .. } => WarningCode::SurfaceBeyondFlute,
            Self::SurfaceScallopNotUsed { .. } => WarningCode::SurfaceScallopNotUsed,
            Self::SurfaceSlopeEmpty { .. } => WarningCode::SurfaceSlopeEmpty,
            Self::SurfaceRefinementCoarsened { .. } => WarningCode::SurfaceRefinementCoarsened,
            Self::SurfaceRefinementTruncated { .. } => WarningCode::SurfaceRefinementTruncated,
            Self::SurfaceNoRoom { .. } => WarningCode::SurfaceNoRoom,
            Self::RestRoughSlots { .. } => WarningCode::RestRoughSlots,
            Self::SurfaceFreesModel { .. } => WarningCode::SurfaceFreesModel,
            Self::PartOnOneTab { .. } => WarningCode::PartOnOneTab,
            Self::SideOrder { .. } => WarningCode::SideOrder,
            Self::InlaySurfaceSteep { .. } => WarningCode::InlaySurfaceSteep,
            Self::InlayFloorStepped { .. } => WarningCode::InlayFloorStepped,
        }
    }

    /// The operation the warning is about, for the warnings that name one.
    #[must_use]
    pub const fn op(&self) -> Option<&OperationId> {
        match self {
            Self::TabsOverlap { op, .. }
            | Self::TabsOutsideCutRange { op, .. }
            | Self::TabsCoverMostOfContour { op, .. }
            | Self::TabOnHole { op, .. }
            | Self::TabOnCorner { op, .. }
            | Self::PocketNoRoom { op, .. }
            | Self::PocketIslandTooClose { op, .. }
            | Self::EntryFallback { op, .. }
            | Self::HelixDiameterReduced { op, .. }
            | Self::LeadShrunk { op, .. }
            | Self::LeadDropped { op, .. }
            | Self::ReliefSkipped { op, .. }
            | Self::ReliefCornerTooTight { op, .. }
            | Self::ReliefCornerNotCut { op, .. }
            | Self::LastPassUnused { op }
            | Self::LastPassEdgeFaster { op, .. }
            | Self::LastPassFlattenedCurve { op, .. }
            | Self::EngravePathDegenerate { op, .. }
            | Self::EngravePointPastEnd { op, .. }
            | Self::CutInsideFreedPart { op, .. }
            | Self::CutInsideTabHeldPart { op, .. }
            | Self::DrillTargetNotCircle { op, .. }
            | Self::DrillHoleTooSmall { op, .. }
            | Self::DrillToolWiderThanHole { op, .. }
            | Self::DrillPeckDeeperThanHole { op, .. }
            | Self::DrillRetractBelowStockTop { op, .. }
            | Self::DrillNoHoles { op }
            | Self::CountersinkMouthNotWiderThanHole { op, .. }
            | Self::BoreTargetNotCircle { op, .. }
            | Self::BoreNoRoom { op, .. }
            | Self::BoreLeavesCore { op, .. }
            | Self::BoreNoHoles { op }
            | Self::RestOfClearsNothing { op, .. }
            | Self::VCarveTargetOpen { op, .. }
            | Self::VCarveNoMedialAxis { op, .. }
            | Self::VCarveSamplingBudget { op, .. }
            | Self::StartDepthMismatch { op, .. }
            | Self::ClearingNoRoom { op, .. }
            | Self::ClearingNotDescending { op, .. }
            | Self::InlayMaleMirrored { op, .. }
            | Self::InlayPlugBaseThin { op, .. }
            | Self::InlayBandEdgeVWall { op, .. }
            | Self::InlayBandClipped { op, .. }
            | Self::InlayPartsMerged { op, .. }
            | Self::InlayHoleFilled { op, .. }
            | Self::InlayMarginIgnored { op, .. }
            | Self::InlayBoundaryEmpty { op, .. }
            | Self::InlayBoundaryHoleIgnored { op, .. }
            | Self::PhotoLinesOverlap { op, .. }
            | Self::TaperedCornersSoftened { op, .. }
            | Self::InlayRoundedForBit { op, .. }
            | Self::InlayGlueGapBelowBall { op, .. }
            | Self::InlayPlugDepthBelowBall { op, .. }
            | Self::SurfaceOpenMesh { op }
            | Self::SurfaceSamplingReduced { op, .. }
            | Self::SurfaceNoDepth { op, .. }
            | Self::SurfaceFloorCollapsed { op, .. }
            | Self::SurfaceBelowStock { op, .. }
            | Self::SurfaceBeyondFlute { op, .. }
            | Self::SurfaceScallopNotUsed { op, .. }
            | Self::SurfaceSlopeEmpty { op, .. }
            | Self::SurfaceRefinementCoarsened { op, .. }
            | Self::SurfaceRefinementTruncated { op, .. }
            | Self::SurfaceNoRoom { op, .. }
            | Self::RestRoughSlots { op, .. }
            | Self::SurfaceFreesModel { op, .. }
            | Self::SideOrder { rough: op, .. }
            | Self::InlaySurfaceSteep { op, .. }
            | Self::InlayFloorStepped { op, .. }
            | Self::InlayMaleBoardUnset { op } => Some(op),
            Self::OpenPathSkipped { .. }
            | Self::SideNeedsOpenPath { .. }
            | Self::ToolTooLarge { .. }
            | Self::DuplicateShapeDropped { .. }
            | Self::TabNotCrossed { .. }
            | Self::TabOffOutline { .. }
            | Self::ToolpathsOverlap { .. }
            | Self::PartOnOneTab { .. }
            | Self::ToolChangeAvoidable { .. } => None,
        }
    }

    /// The shape the warning is about, for the warnings that name one, so
    /// a shell can point at it.
    #[must_use]
    pub const fn shape(&self) -> Option<&ShapeRef> {
        match self {
            Self::OpenPathSkipped { shape, .. }
            | Self::SideNeedsOpenPath { shape, .. }
            | Self::ToolTooLarge { shape, .. }
            | Self::DuplicateShapeDropped { shape, .. }
            | Self::TabOnHole { shape, .. }
            | Self::TabNotCrossed { shape, .. }
            | Self::TabOffOutline { shape, .. }
            | Self::TabOnCorner { shape, .. }
            | Self::ToolpathsOverlap { shape, .. }
            | Self::PocketNoRoom { shape, .. }
            | Self::PocketIslandTooClose { shape, .. }
            | Self::EntryFallback { shape, .. }
            | Self::HelixDiameterReduced { shape, .. }
            | Self::LeadShrunk { shape, .. }
            | Self::ReliefCornerTooTight { shape, .. }
            | Self::ReliefCornerNotCut { shape, .. }
            | Self::LastPassEdgeFaster { shape, .. }
            | Self::LastPassFlattenedCurve { shape, .. }
            | Self::EngravePathDegenerate { shape, .. }
            | Self::EngravePointPastEnd { shape, .. }
            | Self::CutInsideFreedPart { shape, .. }
            | Self::CutInsideTabHeldPart { shape, .. }
            | Self::DrillTargetNotCircle { shape, .. }
            | Self::DrillHoleTooSmall { shape, .. }
            | Self::DrillToolWiderThanHole { shape, .. }
            | Self::CountersinkMouthNotWiderThanHole { shape, .. }
            | Self::BoreTargetNotCircle { shape, .. }
            | Self::BoreNoRoom { shape, .. }
            | Self::BoreLeavesCore { shape, .. }
            | Self::VCarveTargetOpen { shape, .. }
            | Self::VCarveNoMedialAxis { shape, .. } => Some(shape),
            Self::TabsOverlap { shape, .. }
            | Self::TabsCoverMostOfContour { shape, .. }
            | Self::LeadDropped { shape, .. } => shape.as_ref(),
            Self::TabsOutsideCutRange { .. }
            | Self::ReliefSkipped { .. }
            | Self::LastPassUnused { .. }
            | Self::ToolChangeAvoidable { .. }
            | Self::DrillPeckDeeperThanHole { .. }
            | Self::DrillRetractBelowStockTop { .. }
            | Self::DrillNoHoles { .. }
            | Self::BoreNoHoles { .. }
            | Self::RestOfClearsNothing { .. }
            | Self::VCarveSamplingBudget { .. }
            | Self::StartDepthMismatch { .. }
            | Self::ClearingNoRoom { .. }
            | Self::ClearingNotDescending { .. }
            | Self::InlayMaleMirrored { .. }
            | Self::InlayPlugBaseThin { .. }
            | Self::InlayBandEdgeVWall { .. }
            | Self::InlayBandClipped { .. }
            | Self::InlayPartsMerged { .. }
            | Self::InlayHoleFilled { .. }
            | Self::InlayMarginIgnored { .. }
            | Self::InlayBoundaryEmpty { .. }
            | Self::InlayBoundaryHoleIgnored { .. }
            | Self::PhotoLinesOverlap { .. }
            | Self::TaperedCornersSoftened { .. }
            | Self::InlayRoundedForBit { .. }
            | Self::InlayGlueGapBelowBall { .. }
            | Self::InlayPlugDepthBelowBall { .. }
            | Self::SurfaceOpenMesh { .. }
            | Self::SurfaceSamplingReduced { .. }
            | Self::SurfaceNoDepth { .. }
            | Self::SurfaceFloorCollapsed { .. }
            | Self::SurfaceBelowStock { .. }
            | Self::SurfaceBeyondFlute { .. }
            | Self::SurfaceScallopNotUsed { .. }
            | Self::SurfaceSlopeEmpty { .. }
            | Self::SurfaceRefinementCoarsened { .. }
            | Self::SurfaceRefinementTruncated { .. }
            | Self::SurfaceNoRoom { .. }
            | Self::RestRoughSlots { .. }
            | Self::SurfaceFreesModel { .. }
            | Self::PartOnOneTab { .. }
            | Self::SideOrder { .. }
            | Self::InlaySurfaceSteep { .. }
            | Self::InlayFloorStepped { .. }
            | Self::InlayMaleBoardUnset { .. } => None,
        }
    }
}

/// `value` rounded to `decimals` places, trailing zeros dropped.
fn rounded(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" { "0" } else { text }.to_owned()
}

/// Lengths are shown to 0.01 mm, tool diameters to 0.001 mm (so a 1/8"
/// bit reads 3.175 mm), shares to 0.1%.
const MM_DECIMALS: usize = 2;
const DIAMETER_DECIMALS: usize = 3;
const PERCENT_DECIMALS: usize = 1;

/// `value_mm` as a length, rounded for display.
fn mm(value_mm: f64) -> String {
    rounded(value_mm, MM_DECIMALS)
}

/// `value_mm` as a tool or hole diameter, rounded for display.
fn diameter(value_mm: f64) -> String {
    rounded(value_mm, DIAMETER_DECIMALS)
}

/// The shape a tab warning is about: `shape` when it is known, else the
/// contour `contour` (0-based, in cut order).
fn shape_or_contour(shape: Option<&ShapeRef>, contour: usize) -> String {
    match shape {
        Some(shape) => shape.to_string(),
        None => format!("contour {} in cut order", contour + 1),
    }
}

/// The name the project file uses for `relief`.
const fn relief_name(relief: CornerRelief) -> &'static str {
    match relief {
        CornerRelief::None => "none",
        CornerRelief::Dogbone => "dogbone",
        CornerRelief::TBone => "t_bone",
    }
}

/// What is cut instead of `tab_count` tabs that would cover most of a
/// contour (`cut_count` of them; `kept_covers_most` when that is the one
/// tab a part keeps and it still covers more than half; `placed` when
/// they are placed tabs, all cut as placed), and the width at which
/// all of them would fit, `max_width_mm`.
fn coverage_advice(
    tab_count: usize,
    cut_count: usize,
    kept_covers_most: bool,
    max_width_mm: Option<f64>,
    placed: bool,
) -> String {
    if placed {
        let (cut, them) = if tab_count == 1 {
            ("It is cut, as placed", "it")
        } else {
            ("All of them are cut, as placed", "them")
        };
        let cut = format!("{cut}, so the part or hole may need cutting free by hand");
        return match max_width_mm {
            Some(width_mm) => format!(
                "{cut}. To let it cut free, make {them} at most {} mm wide.",
                mm(width_mm)
            ),
            None => format!("{cut}. To let it cut free, remove tabs or use a smaller bit."),
        };
    }
    let cut = match (cut_count, kept_covers_most) {
        (0, _) => "No tab is cut there".to_owned(),
        (1, true) if tab_count == 1 => "Its one tab is kept, as a part keeps at least one, so the part may need cutting free by hand".to_owned(),
        (1, true) => "Only 1 of them is cut there, as a part keeps at least one, so the part may need cutting free by hand".to_owned(),
        (1, false) => "Only 1 of them is cut there".to_owned(),
        (n, _) => format!("Only {n} of them are cut there"),
    };
    match max_width_mm {
        Some(width_mm) if tab_count == 1 && cut_count == 1 => format!(
            "{cut}. To let it cut free, make it at most {} mm wide.",
            mm(width_mm)
        ),
        Some(width_mm) if tab_count == 1 => format!(
            "{cut}. To keep it, make it at most {} mm wide.",
            mm(width_mm)
        ),
        Some(width_mm) => format!(
            "{cut}. To keep all {tab_count}, make them at most {} mm wide.",
            mm(width_mm)
        ),
        None if cut_count == 0 => {
            format!("{cut}: this outline is too short for tabs with this bit.")
        }
        None => format!("{cut}."),
    }
}

impl fmt::Display for Warning {
    #[allow(clippy::too_many_lines)] // one sentence per variant
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenPathSkipped {
                shape,
                reason: OpenPathReason::NoLength,
            } => write!(
                f,
                "{shape} is an open path with no length, so there is nothing to cut; it is skipped"
            ),
            Self::OpenPathSkipped {
                shape,
                reason: OpenPathReason::NoSide,
            } => write!(
                f,
                "{shape} is an open path, which has no inside or outside, so it is not cut; an On line, Left or Right Profile or an Engrave cuts along it"
            ),
            Self::SideNeedsOpenPath { shape } => write!(
                f,
                "{shape} is a closed outline, and Left and Right are sides of an open path, so it is not cut; cut it Inside, Outside or On line"
            ),
            Self::ToolTooLarge {
                shape,
                tool,
                diameter_mm,
                ..
            } => write!(
                f,
                "tool `{tool}` ({} mm) does not fit {shape}, so that shape is not cut",
                mm(*diameter_mm)
            ),
            Self::DuplicateShapeDropped {
                shape,
                duplicate_of,
            } => write!(
                f,
                "{shape} is the same outline in the same place as instance `{}` profile {}, so it is cut only once",
                duplicate_of.instance, duplicate_of.profile
            ),
            Self::TabsOverlap {
                contour,
                shape,
                path_length_mm,
                ..
            } => write!(
                f,
                "tabs on {} touch or overlap on its {} mm tool path, so they were joined into longer tabs; use fewer or narrower tabs",
                shape_or_contour(shape.as_ref(), *contour),
                mm(*path_length_mm)
            ),
            Self::TabsOutsideCutRange {
                reason: TabsRangeReason::AboveStockTop,
                tab_top_mm,
                stock_top_mm,
                ..
            } => write!(
                f,
                "the tab top is {} mm above the stock bottom, higher than the {} mm stock top; over each tab every pass lifts clear of the stock",
                mm(*tab_top_mm),
                mm(*stock_top_mm)
            ),
            Self::TabsOutsideCutRange {
                reason: TabsRangeReason::CutStopsAboveTab,
                tab_top_mm,
                deepest_pass_z_mm,
                ..
            } => write!(
                f,
                "the tab top is {} mm above the stock bottom, but the deepest pass stops at {} mm, so the tabs change nothing; lower the tabs or cut deeper",
                mm(*tab_top_mm),
                mm(*deepest_pass_z_mm)
            ),
            Self::TabsCoverMostOfContour {
                contour,
                shape,
                path_length_mm,
                tab_count,
                tab_width_mm,
                diameter_mm,
                tab_span_mm,
                tab_total_mm,
                cut_count,
                max_width_mm,
                placed,
                ..
            } => {
                let share = if *path_length_mm > 0.0 {
                    format!(
                        " ({}%)",
                        rounded(100.0 * tab_total_mm / path_length_mm, PERCENT_DECIMALS)
                    )
                } else {
                    String::new()
                };
                let width = mm(*tab_width_mm);
                let diameter = diameter(*diameter_mm);
                let span = mm(*tab_span_mm);
                let path = mm(*path_length_mm);
                let tabs = if *tab_count == 1 {
                    format!(
                        "its one tab is {width} mm wide, and with the {diameter} mm bit it keeps {span} mm of the tool path raised on a {path} mm path{share}"
                    )
                } else {
                    format!(
                        "each of the {tab_count} tabs is {width} mm wide, and with the {diameter} mm bit each one keeps {span} mm of the tool path raised, {} mm in total on a {path} mm path{share}",
                        mm(*tab_total_mm)
                    )
                };
                write!(
                    f,
                    "tabs on {} would cover more than half of its tool path: {tabs}, so the part or hole would not cut free. {}",
                    shape_or_contour(shape.as_ref(), *contour),
                    coverage_advice(
                        *tab_count,
                        *cut_count,
                        *cut_count == 1 && 2.0 * tab_span_mm > *path_length_mm + EPS_MM,
                        *max_width_mm,
                        *placed
                    )
                )
            }
            Self::TabOnHole { tab, shape, .. } => write!(
                f,
                "tab `{tab}` is on {shape}, which this operation cuts as a hole, so the tab holds the hole's slug in place; the slug is usually waste, so remove the tab (`dreamcarve tabs clear <dcv> --tab {tab}`) unless you mean to keep the slug"
            ),
            Self::TabNotCrossed { tab, shape } => write!(
                f,
                "tab `{tab}` on {shape} is crossed by no enabled Profile operation, so it holds nothing; cut that outline with a Profile, or remove the tab (`dreamcarve tabs clear <dcv> --tab {tab}`)"
            ),
            Self::TabOffOutline {
                tab,
                shape,
                off_mm,
                limit_mm,
            } => write!(
                f,
                "tab `{tab}` on {shape} is {} mm from that outline, more than its width plus the widest bit that cuts round it ({} mm), so it is cut where the outline is nearest it; move it back onto the outline, or check where it lands with `dreamcarve tabs list <dcv>`",
                mm(*off_mm),
                mm(*limit_mm)
            ),
            Self::TabOnCorner {
                shape,
                distance_mm,
                reason: TabOnCornerReason::NoRoom,
                ..
            } => write!(
                f,
                "the tab {} mm along the bit's path round {shape} is on a corner, where the path turns 30° or more within one bit diameter, and cannot slide off it without coming more than half way to the next tab, onto another tab or past the path's end, so it is cut on the corner; use fewer or narrower tabs, or place this one by hand (`dreamcarve tabs place --at`)",
                mm(*distance_mm)
            ),
            Self::TabOnCorner {
                shape,
                distance_mm,
                reason: TabOnCornerReason::Everywhere,
                ..
            } => write!(
                f,
                "the tab {} mm along the bit's path round {shape} is on a corner, and so is every place it could go: the path turns 30° or more within one bit diameter all along it, as round a part small for the bit, so it is cut where it is; use a smaller bit, or place it by hand (`dreamcarve tabs place --at`)",
                mm(*distance_mm)
            ),
            Self::ToolpathsOverlap {
                shape,
                other,
                gap_mm,
                tool,
                diameter_mm,
                needed_mm,
                ..
            } => write!(
                f,
                "the tool paths of {shape} and {other} cut into each other: the shapes are {} mm apart, closer than the {} mm tool `{tool}` ({} mm) needs between them, so cutting one gouges the other. Move them at least {} mm apart or use a smaller bit.",
                mm(*gap_mm),
                mm(*needed_mm),
                mm(*diameter_mm),
                mm(*needed_mm)
            ),
            Self::PocketNoRoom {
                shape,
                tool,
                diameter_mm,
                ..
            } => write!(
                f,
                "tool `{tool}` ({} mm) is wider than the pocket of {shape} somewhere it must pass, so that shape is not cut; use a smaller bit",
                diameter(*diameter_mm)
            ),
            Self::PocketIslandTooClose {
                shape,
                island,
                other,
                gap_mm,
                needed_mm,
                stock_to_leave_mm,
                tool,
                diameter_mm,
                ..
            } => {
                let other = match other {
                    IslandNeighbour::Wall => "the pocket wall".to_owned(),
                    IslandNeighbour::Island(index) => format!("island profile {index}"),
                };
                let needs = if *stock_to_leave_mm > 0.0 {
                    format!(
                        "tool `{tool}` needs with {} mm stock to leave ({} mm)",
                        mm(*stock_to_leave_mm),
                        diameter(*needed_mm)
                    )
                } else {
                    format!("the {} mm tool `{tool}` is wide", diameter(*diameter_mm))
                };
                write!(
                    f,
                    "in the pocket of {shape}, island profile {island} is {} mm from {other}, closer than {needs}, so the material between them is left uncut",
                    mm(*gap_mm),
                )
            }
            Self::EntryFallback {
                shape,
                requested,
                used,
                reason,
                ..
            } => {
                let requested = requested.as_str();
                let why = match reason {
                    FallbackReason::TooManyMoves => format!(
                        "a `{requested}` entry at this angle would take too many moves to reach depth in"
                    ),
                    FallbackReason::NoRoom => {
                        format!("there is no room for a `{requested}` entry in")
                    }
                    FallbackReason::TooSmall => format!(
                        "a `{requested}` entry this small has moves too short for the program's decimal places in"
                    ),
                };
                let (used, advice) = match used {
                    EntryKind::Ramp => ("a zigzag ramp", ""),
                    EntryKind::Plunge | EntryKind::Helix => (
                        "a straight plunge at the plunge rate",
                        "; set the operation's entry to `plunge` to stop this warning",
                    ),
                };
                write!(
                    f,
                    "{why} {shape}, so its passes start with {used} instead{advice}"
                )
            }
            Self::HelixDiameterReduced {
                shape,
                requested_mm,
                used_mm,
                ..
            } => write!(
                f,
                "the helix entry in {shape} is {} mm across, smaller than the {} mm asked for, because a larger one does not fit there",
                diameter(*used_mm),
                diameter(*requested_mm)
            ),
            Self::LeadShrunk {
                shape,
                requested_mm,
                used_mm,
                requested_sweep_deg,
                used_sweep_deg,
                ..
            } => write!(
                f,
                "the lead arc on {shape} is {} mm in radius over {}°, smaller than the {} mm over {}° asked for, because a larger one does not fit there",
                mm(*used_mm),
                rounded(*used_sweep_deg, 0),
                mm(*requested_mm),
                rounded(*requested_sweep_deg, 0)
            ),
            Self::LeadDropped { op, shape, reason } => {
                let shape = shape
                    .as_ref()
                    .map_or_else(|| "a shape".to_owned(), ShapeRef::to_string);
                match reason {
                    LeadDroppedReason::OnLine => write!(
                        f,
                        "operation `{op}` cuts on the line, which has no waste side for a lead, so it cuts without one; remove the lead or cut Inside or Outside"
                    ),
                    LeadDroppedReason::OpenPath => write!(
                        f,
                        "operation `{op}` cuts beside open paths, which take no lead, so it cuts without one; remove the lead"
                    ),
                    LeadDroppedReason::Exit => write!(
                        f,
                        "there is no room for a lead-out arc where the cut on {shape} ends, so it stops on the outline"
                    ),
                    LeadDroppedReason::NoRoom => write!(
                        f,
                        "there is no room for a lead-in arc on {shape}, even at a quarter of the radius, so its passes start on the outline without one"
                    ),
                }
            }
            Self::ReliefSkipped {
                requested, reason, ..
            } => {
                let requested = relief_name(*requested);
                match reason {
                    ReliefSkippedReason::OnLine => write!(
                        f,
                        "corner relief `{requested}` is skipped: an On line Profile has no waste side to cut a notch into, so no corners were relieved"
                    ),
                    ReliefSkippedReason::OpenPath => write!(
                        f,
                        "corner relief `{requested}` is skipped: a Left or Right Profile cuts open paths, whose corners have no inside or outside to relieve, so no corners were relieved"
                    ),
                    ReliefSkippedReason::NoStepDown => write!(
                        f,
                        "corner relief `{requested}` is skipped because the tool has no step_down_mm, which the relief pass steps down at, so no corners were relieved; set the tool's step-down"
                    ),
                }
            }
            Self::ReliefCornerTooTight {
                shape,
                x_mm,
                y_mm,
                reason,
                ..
            } => {
                let why = match reason {
                    ReliefCornerReason::NoWallPath => "the tool path does not turn it within reach",
                    ReliefCornerReason::ShortEdge => {
                        "an edge beside it is shorter than the bit is wide"
                    }
                    ReliefCornerReason::NearOtherWall => {
                        "its notch would come nearer another wall than the bit's radius and cut through the material there"
                    }
                };
                write!(
                    f,
                    "the corner of {shape} at ({}, {}) mm is not relieved: {why}, so it keeps the bit's radius",
                    mm(*x_mm),
                    mm(*y_mm)
                )
            }
            Self::ReliefCornerNotCut {
                shape, x_mm, y_mm, ..
            } => write!(
                f,
                "the corner of {shape} at ({}, {}) mm is not relieved because the main passes did not cut to full depth where its notch starts (a tab over it, or no wall pass), and a notch must not plunge into uncut material; it keeps the bit's radius",
                mm(*x_mm),
                mm(*y_mm)
            ),
            Self::LastPassUnused { .. } => f.write_str(
                "it has a last_pass, but its cut is only one pass deep, so that pass is the last and no pass leaves stock; it cuts as with last_pass null",
            ),
            Self::LastPassEdgeFaster {
                shape,
                radius_mm,
                stock_to_leave_mm,
                feed_mm_min,
                edge_ratio,
                ..
            } => write!(
                f,
                "its last pass round {shape} turns on an inside arc of {} mm, tighter than the {} mm stock to leave, where it runs at {} mm/min, the least the safety pass allows, so its cutting edge there moves at {} times the feed; use a smaller bit, larger inside radii or a smaller stock to leave",
                rounded(*radius_mm, 3),
                mm(*stock_to_leave_mm),
                mm(*feed_mm_min),
                rounded(*edge_ratio, 2)
            ),
            Self::LastPassFlattenedCurve {
                shape,
                radius_mm,
                x_mm,
                y_mm,
                edge_ratio,
                ..
            } => write!(
                f,
                "its last pass round {shape} follows a curve drawn as straight segments, which it does not slow down for, and near ({}, {}) mm its tool path bends on a radius of about {} mm, so its cutting edge there moves at about {} times the feed; lower the feed, use a smaller stock to leave or redraw the curve with arcs",
                mm(*x_mm),
                mm(*y_mm),
                rounded(*radius_mm, 2),
                rounded(*edge_ratio, 1)
            ),
            Self::EngravePathDegenerate { shape, .. } => write!(
                f,
                "{shape} has fewer than two distinct points, so there is nothing to engrave; it is skipped"
            ),
            Self::EngravePointPastEnd {
                shape,
                field,
                distance_mm,
                length_mm,
                ..
            } => {
                let (goes, which) = (
                    if field.starts_with("enter") {
                        "enters"
                    } else {
                        "leaves"
                    },
                    if field.contains("from_start") {
                        "end"
                    } else {
                        "start"
                    },
                );
                write!(
                    f,
                    "{shape} is {} mm long, shorter than the {} mm {field} asks for, so the bit {goes} it at its {which}",
                    mm(*length_mm),
                    mm(*distance_mm)
                )
            }
            Self::CutInsideFreedPart {
                earlier_op,
                shape,
                freed,
                ..
            } => write!(
                f,
                "{shape} lies inside {freed}, which operation `{earlier_op}` cuts free of the stock first, so this cut would run in a loose part; move this operation before `{earlier_op}`, or hold that part with tabs"
            ),
            Self::CutInsideTabHeldPart {
                earlier_op,
                shape,
                held,
                ..
            } => write!(
                f,
                "{shape} lies inside {held}, which operation `{earlier_op}` cuts through the stock first, leaving it held only by its tabs, so this cut would run in a part that can flex, chatter or break a tab; move this operation before `{earlier_op}`, or, for a hole, cut it in the same operation as its part, which cuts holes first"
            ),
            Self::ToolChangeAvoidable { tool_id, tool, ops } => {
                let ops = ops
                    .iter()
                    .map(|id| format!("`{id}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(
                    f,
                    "tool `{tool_id}` (`{tool}`) is used by operations {ops}, which do not run one after another, so it is fitted more than once; put those operations next to each other to save a tool change (operations always run in the order listed)"
                )
            }
            Self::DrillTargetNotCircle { shape, .. } => write!(
                f,
                "{shape} is not a circle; Drill plunges only at the center of circles, so it is not drilled"
            ),
            Self::DrillHoleTooSmall {
                shape,
                hole_mm,
                tool_mm,
                ..
            } => write!(
                f,
                "the {} mm hole {shape} is narrower than the {} mm tool, so it is not drilled: a Drill never moves sideways, so the hole would come out the tool's size; cut it to size with a Bore and an end mill smaller than the hole (a Bore cuts holes bigger than its bit), drill it with a smaller drill, or set allow_tool_wider_than_hole to drill it at the tool's size",
                diameter(*hole_mm),
                diameter(*tool_mm)
            ),
            Self::DrillToolWiderThanHole {
                shape,
                hole_mm,
                tool_mm,
                ..
            } => write!(
                f,
                "the {} mm tool is wider than the {} mm hole {shape}, so the hole comes out the tool's size",
                diameter(*tool_mm),
                mm(*hole_mm)
            ),
            Self::DrillPeckDeeperThanHole {
                peck_mm, depth_mm, ..
            } => write!(
                f,
                "the {} mm peck is at least the {} mm depth of the holes, so each is drilled in one plunge",
                mm(*peck_mm),
                mm(*depth_mm)
            ),
            Self::DrillRetractBelowStockTop { requested_mm, .. } => write!(
                f,
                "retract_mm is {} mm, below the stock top; the tool retracts to the stock top instead, because it must never rapid into material",
                mm(*requested_mm)
            ),
            Self::DrillNoHoles { .. } => write!(
                f,
                "none of its targets is a circle it can drill, so it drills nothing"
            ),
            Self::CountersinkMouthNotWiderThanHole {
                shape,
                mouth_mm,
                hole_mm,
                ..
            } => write!(
                f,
                "the {} mm hole {shape} is at least as wide as the {} mm countersink, so there is no seat to cut and it is not countersunk; use a wider diameter_mm",
                diameter(*hole_mm),
                diameter(*mouth_mm)
            ),
            Self::BoreTargetNotCircle { shape, .. } => write!(
                f,
                "{shape} is not a circle; Bore cuts only circles, so it is not bored"
            ),
            Self::BoreNoRoom {
                shape,
                hole_mm,
                tool_mm,
                stock_to_leave_mm,
                drill_fits,
                ..
            } => {
                write!(
                    f,
                    "the {} mm hole {shape} leaves the {} mm tool",
                    diameter(*hole_mm),
                    diameter(*tool_mm)
                )?;
                if *stock_to_leave_mm > 0.0 {
                    write!(f, " and its {} mm stock to leave", mm(*stock_to_leave_mm))?;
                }
                if *drill_fits {
                    write!(
                        f,
                        " no room to spiral, so it is not bored; a hole the bit's size is a Drill's: drill it with a Drill"
                    )
                } else {
                    write!(
                        f,
                        " no room: the tool does not fit, so it is not bored; use a smaller end mill"
                    )
                }
            }
            Self::BoreLeavesCore {
                shape,
                hole_mm,
                tool_mm,
                core_mm,
                ..
            } => write!(
                f,
                "the {} mm hole {shape} is more than twice the {} mm tool: a helix along its wall would leave a {} mm core standing, which comes loose in a through hole, so it is not bored; clear it with a Pocket, or use a bigger end mill",
                diameter(*hole_mm),
                diameter(*tool_mm),
                diameter(*core_mm)
            ),
            Self::BoreNoHoles { .. } => write!(
                f,
                "none of its targets is a circle it can bore, so it cuts nothing"
            ),
            Self::RestOfClearsNothing { rest_of, tool, .. } => write!(
                f,
                "operation `{rest_of}`, which this one rests on, already reaches everything tool `{tool}` can, so this operation cuts nothing; use a smaller tool, or remove it"
            ),
            Self::VCarveTargetOpen { shape, .. } => write!(
                f,
                "{shape} is an open path, which has no area to V-carve; it is skipped"
            ),
            Self::VCarveNoMedialAxis { shape, .. } => write!(
                f,
                "{shape} is too thin for a medial line to be found, so it is not carved"
            ),
            Self::VCarveSamplingBudget { resolution_mm, .. } => write!(
                f,
                "a carved shape is so long for its width that its medial lines are found every {} mm, coarser than its width alone would give; small details may be smoothed",
                rounded(*resolution_mm, 3)
            ),
            Self::StartDepthMismatch {
                cleared_by,
                floor,
                footprint,
                start_depth_mm,
                floor_depth_mm,
                ..
            } => {
                let depth = floor_depth_mm
                    .map_or_else(|| "has no depth set".to_owned(), |d| format!("is {} mm deep", mm(d)));
                let (what, holding, floor, its_depth) = match floor {
                    FloorKind::Pocket => ("Pocket", "area", "that Pocket's floor", "the Pocket's depth"),
                    FloorKind::VCarve => ("V-Carve", "flat floor", "that floor", "the floor's depth"),
                };
                let held = match footprint {
                    StartFootprint::Targets => "its targets",
                    StartFootprint::BitAtEachHole => "the whole of its V-bit at each hole",
                    StartFootprint::Picture => "its picture's footprint",
                };
                write!(
                    f,
                    "it starts {} mm below the stock top, but operation `{cleared_by}`, the {what} before it whose {holding} contains {held}, {depth}, so the start plane is not {floor}; set start_depth_mm to {its_depth}",
                    mm(*start_depth_mm)
                )
            }
            Self::ClearingNoRoom {
                tool, diameter_mm, ..
            } => write!(
                f,
                "its clearing pass with tool `{tool}` ({} mm) can reach none of the floor the passes before it left, so it cuts nothing; remove it, or use a narrower end mill than the pass before",
                diameter(*diameter_mm)
            ),
            Self::ClearingNotDescending {
                tool,
                diameter_mm,
                earlier_tool,
                earlier_diameter_mm,
                ..
            } => write!(
                f,
                "its clearing pass with tool `{tool}` ({} mm) is wider than the pass before it (`{earlier_tool}`, {} mm); it still runs, but list the largest tool first so each pass clears only what the one before could not reach",
                diameter(*diameter_mm),
                diameter(*earlier_diameter_mm)
            ),
            Self::InlayMaleMirrored { axis_x_mm, .. } => write!(
                f,
                "it is a male inlay, so its design is cut mirrored about X = {} mm, the middle of its targets, to seat face down in the female",
                mm(*axis_x_mm)
            ),
            Self::InlayPlugBaseThin { base_mm, .. } => write!(
                f,
                "it leaves {} mm of board under its plug's surround, less than {} mm; the plug may flex or crack when pressed into the glue",
                mm(*base_mm),
                mm(dc_project::INLAY_MIN_PLUG_BASE_MM)
            ),
            Self::InlayBandEdgeVWall {
                margin_needed_mm, ..
            } => write!(
                f,
                "none of its clearing passes can cut the band's outer edge upright (no end mill fits the band's flat floor, or the V-bit's flank would reach past the edge), so the V-bit cuts it as a sloped wall; raise margin_mm to at least {} mm for the first clearing pass that fits to cut it",
                mm(*margin_needed_mm)
            ),
            Self::InlayBandClipped {
                edges,
                open,
                narrowest_mm,
                ..
            } => {
                let edges: Vec<String> = edges.iter().map(ToString::to_string).collect();
                let (last, rest) = edges.split_last().map_or(("", &[][..]), |(l, r)| (l.as_str(), r));
                let edges = if rest.is_empty() {
                    format!("{last} edge")
                } else {
                    format!("{} and {last} edges", rest.join(", "))
                };
                if *open {
                    write!(
                        f,
                        "its band runs past the stock's {edges}, so it is clipped to the board there and is {} mm wide at its narrowest; the board's edge is the plug's rim there, and a cut-out stops at it",
                        mm(*narrowest_mm)
                    )
                } else {
                    write!(
                        f,
                        "its band runs past the stock's {edges}, so its V wall is cut the V-bit's radius inside the board there, the band {} mm wide at its narrowest",
                        mm(*narrowest_mm)
                    )
                }
            }
            Self::InlayPartsMerged {
                first,
                second,
                x_mm,
                y_mm,
                gap_mm,
                merge_mm,
                ..
            } if first == second => write!(
                f,
                "{first} comes within {} mm of itself at ({}, {}) mm, closer than the {} mm an inlay keeps between two parts, so both sides close the gap there, with no wall in it; draw it at least {} mm open to keep it",
                rounded(*gap_mm, 4),
                rounded(*x_mm, 3),
                rounded(*y_mm, 3),
                rounded(*merge_mm, 4),
                rounded(*merge_mm, 4)
            ),
            Self::InlayPartsMerged {
                first,
                second,
                x_mm,
                y_mm,
                gap_mm,
                merge_mm,
                ..
            } => write!(
                f,
                "{first} and {second} come {} mm apart at ({}, {}) mm, closer than the {} mm an inlay keeps between two parts, so both sides cut them as one shape, with no wall between them; draw them at least {} mm apart to keep them separate",
                rounded(*gap_mm, 4),
                rounded(*x_mm, 3),
                rounded(*y_mm, 3),
                rounded(*merge_mm, 4),
                rounded(*merge_mm, 4)
            ),
            Self::InlayHoleFilled {
                hole,
                x_mm,
                y_mm,
                width_mm,
                merge_mm,
                ..
            } => write!(
                f,
                "{hole} is a hole about {} mm wide at ({}, {}) mm, narrower everywhere than the {} mm an inlay keeps between two parts, so both sides cut it as part of the shape round it, with no wall there; draw it at least {} mm wide to keep it",
                rounded(*width_mm, 4),
                rounded(*x_mm, 3),
                rounded(*y_mm, 3),
                rounded(*merge_mm, 4),
                rounded(*merge_mm, 4)
            ),
            Self::InlayMaleBoardUnset { .. } => f.write_str(
                "its male board has no thickness set, so only the female is cut; measure the male board and set male_board.thickness_mm to cut the male too",
            ),
            Self::PhotoLinesOverlap { fraction, .. } => write!(
                f,
                "its line_spacing_fraction {} is less than 1, so its grooves overlap where the picture is darkest and no ridge is left between them; use 1 or more to keep the ridges",
                rounded(*fraction, 4)
            ),
            Self::TaperedCornersSoftened {
                count,
                x_mm,
                y_mm,
                change_mm,
                radius_mm,
                ..
            } => write!(
                f,
                "its tapered ball nose cannot follow {count} {} sharper than its tip below the surface, so {} walls meet in a round valley instead of a crease, up to {} mm from the corner as drawn at ({}, {}); round the corners by at least {} mm to cut them as the taper would",
                if *count == 1 { "corner" } else { "corners" },
                if *count == 1 { "its" } else { "their" },
                rounded(*change_mm, 3),
                rounded(*x_mm, 3),
                rounded(*y_mm, 3),
                rounded(*radius_mm, 3)
            ),
            Self::InlayRoundedForBit {
                kind,
                x_mm,
                y_mm,
                change_mm,
                radius_mm,
                ..
            } => match kind {
                CornerKind::Point => write!(
                    f,
                    "its tapered ball nose cannot cut a point or a part narrower than its tip and taper allow, so both boards round the design's points to a radius of {} mm; the outline moves up to {} mm, at ({}, {}). Round the drawing yourself, carve less deep, or use a finer tip to keep it",
                    rounded(*radius_mm, 3),
                    rounded(*change_mm, 3),
                    rounded(*x_mm, 3),
                    rounded(*y_mm, 3)
                ),
                CornerKind::Notch => write!(
                    f,
                    "its tapered ball nose cannot cut an inward corner or a gap tighter than its tip, so both boards round the design's notches to a radius of {} mm; the outline moves up to {} mm, at ({}, {}). Round the drawing yourself, or use a finer tip to keep it",
                    rounded(*radius_mm, 3),
                    rounded(*change_mm, 3),
                    rounded(*x_mm, 3),
                    rounded(*y_mm, 3)
                ),
            },
            Self::InlayGlueGapBelowBall {
                glue_gap_mm,
                tangent_height_mm,
                lift_mm,
                wall_gap_mm,
                ..
            } => write!(
                f,
                "its glue_gap_mm {} mm is below its tapered ball nose's tangent height {} mm, so the plug's top edge rides on the pocket's rounded floor: it stands about {} mm proud with its walls {} mm open at the surface; set glue_gap_mm to at least {} mm and test-fit a coupon first",
                rounded(*glue_gap_mm, 3),
                rounded(*tangent_height_mm, 3),
                rounded(*lift_mm, 3),
                rounded(*wall_gap_mm, 3),
                rounded(*tangent_height_mm, 3)
            ),
            Self::InlayPlugDepthBelowBall {
                plug_depth_mm,
                tangent_height_mm,
                wall_gap_mm,
                ..
            } => write!(
                f,
                "its plug_depth_mm {} mm is below its tapered ball nose's tangent height {} mm, so the plug's wall just below the surface is cut by the ball, up to {} mm narrower than the pocket; set plug_depth_mm to at least {} mm",
                rounded(*plug_depth_mm, 3),
                rounded(*tangent_height_mm, 3),
                rounded(*wall_gap_mm, 3),
                rounded(*tangent_height_mm, 3)
            ),
            Self::SurfaceOpenMesh { .. } => f.write_str(
                "its model has holes in its skin, so at some levels its section does not close; the model's whole outline is kept out of there, which leaves more material than a sound mesh would. Repair the mesh in the program that made it",
            ),
            Self::SurfaceSamplingReduced {
                asked_mm, used_mm, ..
            } => write!(
                f,
                "its model is sampled every {} mm where its tool asks for {} mm, to stay within the limit on a surface's size; detail finer than that is cut as the highest point near it. Cut a smaller area with a boundary to sample it finer",
                rounded(*used_mm, 3),
                rounded(*asked_mm, 3)
            ),
            Self::SurfaceNoDepth {
                floor_z_mm,
                top_z_mm,
                ..
            } => write!(
                f,
                "its floor is {} mm above the stock bottom, at or above the top of its models at {} mm, so there is nothing to cut; lower the Pocket round the models, raise the models, or leave less",
                rounded(*floor_z_mm, 3),
                rounded(*top_z_mm, 3)
            ),
            Self::SurfaceFloorCollapsed { z_mm, .. } => write!(
                f,
                "a flat of its model at {} mm above the stock bottom has no room for its tool, so the flat is not cut at its own height and keeps what the level above leaves; a smaller tool, or the finish, reaches it",
                rounded(*z_mm, 3)
            ),
            Self::SurfaceBelowStock { by_mm, .. } => write!(
                f,
                "its model reaches {} mm below the stock bottom, and is cut only as far as the stock goes; raise the model or use thicker stock to cut all of it",
                rounded(*by_mm, 3)
            ),
            Self::SurfaceBeyondFlute {
                flute_length_mm,
                by_mm,
                ..
            } => write!(
                f,
                "its tool's tip goes {} mm deeper below the stock top than its {} mm of flute, so the tool's shank may rub on stock standing beside the cut; rough that deep first, or use a tool with longer flutes",
                rounded(*by_mm, 3),
                rounded(*flute_length_mm, 3)
            ),
            Self::SurfaceScallopNotUsed {
                scallop_height_mm,
                ball_height_mm: Some(ball_height_mm),
                spacing_mm,
                ..
            } => write!(
                f,
                "its scallop_height_mm {} mm is not below {} mm, where its tapered ball nose's ball ends, so the ridge between passes would be cut by the taper and not the ball; its passes are spaced by the stepover, {} mm apart. Set a scallop height below {} mm, or clear it",
                rounded(*scallop_height_mm, 3),
                rounded(*ball_height_mm, 3),
                rounded(*spacing_mm, 3),
                rounded(*ball_height_mm, 3)
            ),
            Self::SurfaceScallopNotUsed {
                scallop_height_mm,
                ball_height_mm: None,
                spacing_mm,
                ..
            } => write!(
                f,
                "its scallop_height_mm {} mm does nothing: a scallop height is the ridge a ball leaves, and its tool has no ball; its passes are spaced by the stepover, {} mm apart. Clear the scallop height, or use a ball nose or a tapered ball nose",
                rounded(*scallop_height_mm, 3),
                rounded(*spacing_mm, 3)
            ),
            Self::SurfaceSlopeEmpty {
                slope_min_deg,
                slope_max_deg,
                ..
            } => write!(
                f,
                "none of the surface it may cut is from {}° to {}° steep, its slope range, so it cuts nothing; widen slope_min_deg and slope_max_deg, or clear them to cut the whole surface",
                rounded(*slope_min_deg, 2),
                rounded(*slope_max_deg, 2)
            ),
            Self::SurfaceRefinementCoarsened {
                requested_mm,
                effective_mm,
                ..
            } => write!(
                f,
                "the rings it adds between its levels were spaced {} mm apart where its settings ask {} mm, to keep it within the work one operation may take; the shallow parts of the surface are left with higher ridges. Cut a smaller area with a boundary, or finish the shallow parts with a Parallel finish and a slope range",
                rounded(*effective_mm, 3),
                rounded(*requested_mm, 3)
            ),
            Self::SurfaceRefinementTruncated { rings, .. } => write!(
                f,
                "it stopped adding rings between its levels after {rings}, the most one operation may add, so some shallow parts of the surface, the lowest, have only their levels' rings; cut a smaller area with a boundary, or finish the shallow parts with a Parallel finish and a slope range"
            ),
            Self::SurfaceNoRoom {
                tool,
                diameter_mm,
                to_edge: true,
                ..
            } => write!(
                f,
                "tool `{tool}` ({} mm) has no room at any of its levels: nothing above its models inside their outline is wide enough for it, and to the model's edge nothing is cut outside the outline below the models' rim, so it cuts nothing; use a smaller tool or leave less, or switch it off and let the finish cut it",
                diameter(*diameter_mm)
            ),
            Self::SurfaceNoRoom {
                tool,
                diameter_mm,
                to_edge: false,
                ..
            } => write!(
                f,
                "tool `{tool}` ({} mm) has no room at any of its levels between its models and its boundary, so it cuts nothing; widen the boundary, leave less, or use a smaller tool",
                diameter(*diameter_mm)
            ),
            Self::RestRoughSlots {
                places, deepest_mm, ..
            } => write!(
                f,
                "it cuts {places} {} narrower than 1.1 times its tool as a full-width slot, the deepest {} mm below the stock top; its tool's own feed and step-down are used there, so check they suit a full-width cut",
                if *places == 1 { "inlet" } else { "inlets" },
                rounded(*deepest_mm, 2)
            ),
            Self::SurfaceFreesModel {
                instance, to_edge, ..
            } => write!(
                f,
                "its cut round the model of instance `{instance}` reaches the stock bottom all the way round, so it frees the model with nothing holding it; raise the model in the stock with Top so a skin is left under it, or cut it out with a Profile and tabs instead{}",
                if *to_edge {
                    ""
                } else {
                    " (the boundary To the model's edge leaves the cut round a model to the Profile)"
                }
            ),
            Self::PartOnOneTab {
                instance,
                instance_name,
                held_mm,
            } => write!(
                f,
                "the model of instance `{instance}` (`{instance_name}`) is held in one place only once both sides are cut, along {} mm of its outline, so it can swing on it under the cutter; add a second tab round it",
                rounded(*held_mm, 1)
            ),
            Self::SideOrder {
                finish, instance, ..
            } => write!(
                f,
                "it roughs the bottom side of the model of instance `{instance}` and is listed before operation `{finish}`, the top side's finish of it; the top side is always cut first, with one turn of the stock, so the list shows an order that is not the one cut. Move it after the top side's operations"
            ),
            Self::InlaySurfaceSteep {
                x_mm,
                y_mm,
                slope_deg,
                ..
            } => write!(
                f,
                "the carved surface under it is {}° steep at ({}, {}) mm: the bit follows it, but the glue gap across a slope that steep is under 0.71 of its height; a flatter place fits better",
                rounded(*slope_deg, 1),
                rounded(*x_mm, 2),
                rounded(*y_mm, 2)
            ),
            Self::InlayFloorStepped { tool, step_mm, .. } => write!(
                f,
                "its clearing pass with end mill `{tool}` leaves steps up to {} mm high on the curved floor, more than half the glue gap; a ball nose or a smaller step-over leaves a smoother floor",
                rounded(*step_mm, 2)
            ),
            Self::InlayMarginIgnored { field, .. } => write!(
                f,
                "it draws its male's edge with a boundary, so {field} does nothing; the boundary replaces both margin_mm and outline_rounding_mm. Set {field} to null, or empty the boundary list to use it"
            ),
            Self::InlayBoundaryEmpty {
                index,
                instance,
                instance_name,
                ..
            } => write!(
                f,
                "it lists boundary[{index}] `{instance}` (`{instance_name}`), but no part of the design is inside it; it still widens the band, so remove it if you did not mean that"
            ),
            Self::InlayBoundaryHoleIgnored {
                index,
                instance,
                instance_name,
                profile,
                ..
            } => write!(
                f,
                "it lists boundary[{index}] `{instance}` (`{instance_name}`), whose profile {profile} is a hole; the band ignores holes, since board left standing in it would hold the plug off the female, so the hole is cut as band too"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
