// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Geometry primitives for DreamCarve. Y-up, Z-up, millimetres (ADR-0001).
//!
//! Defined by `docs/specs/phase-1/design.md`, "Data model → dc-geometry".
//! Polylines carry arcs as DXF-style bulges; closed outer contours are
//! counter-clockwise and holes clockwise.
//!
//! Phase 7 adds what a model is made of (`docs/specs/phase-7/design.md`,
//! "Data model → dc-geometry"): triangle meshes ([`TriMesh`]), the maps
//! that place them ([`Affine3`]) and height grids ([`HeightGrid`]).

mod affine3;
pub mod biarc;
#[cfg(test)]
mod big_arcs;
mod boolean;
mod boolean_arcs;
mod carve;
mod circle;
mod contour;
mod digest;
mod distance;
mod fill;
mod flatten;
mod heightgrid;
mod intersect;
mod join;
pub mod medial;
mod merge;
pub mod mesh;
mod offset;
mod path;
mod point;
mod polyline;
pub mod profile;
mod region;
mod self_band;
pub mod shapes;
pub mod simplify;
pub mod terrace;
mod transform;
mod trim;
pub mod width;

pub use affine3::Affine3;
pub use boolean::{
    BooleanOp, boolean, boolean_keeping_arcs, difference, difference_within, intersection, union,
};
pub use carve::{
    BandClearance, band_clearance, band_on_board, closed_band, drawn_band, floor_regions,
    inset_outers, is_design_hole, rounded_band, surround, surround_floor_regions, surround_within,
    wall_tolerance_mm, without_rect_sides,
};
pub use circle::{as_circle, fit_circle_kasa};
pub use contour::Contour;
pub use digest::Digest;
pub use distance::{
    Nearest, closest_points, distance_at_least_mm, distance_away_from_mm, distance_mm,
    meeting_points, nearest_point, point_segment_distance_mm, segment_distance_mm,
};
pub use fill::{
    FillRule, ink_outline, ink_without_spaces, merge_fills, resolve_fill, spaces_between,
};
pub use flatten::{FLATTEN_TOLERANCE_DEFAULT_MM, KURBO_FLATTEN_SAFETY, flatten};
pub use heightgrid::{HeightGrid, MAX_GRID_CELLS};
pub use intersect::{Crossing, crossings};
pub use join::{Chain, Joined, join_open};
pub use merge::{FilledHole, MergedParts, NearParts, merge_near_parts};
pub use mesh::{Box3, MAX_BODIES, MAX_TRIANGLES, TriMesh};
pub use offset::{inset_is_empty, offset, offset_open, strip_ends};
pub use path::{
    CornerError, HandleSide, Path, PathHit, PathNode, Span, SpanKind, arc_middle, bulge_through,
};
pub use point::{EPS_MM, MAX_COORDINATE_MM, Point, Point3, Rect, Vec2, approx_eq};
pub use polyline::{Arc, Polyline, Segment, Vertex};
pub use region::{Region, area_mm2, nest};
pub use self_band::SelfBand;
pub use trim::{Trimmed, trim};

/// Something the caller should know about that still gives a usable
/// result. Indices refer to positions in the caller's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeometryWarning {
    /// Contour `index` is the same shape as contour `duplicate_of` (an
    /// earlier input) and was dropped, so it is not cut twice.
    DuplicateContourDropped {
        /// Input position of the dropped contour.
        index: usize,
        /// Input position of the contour that was kept.
        duplicate_of: usize,
    },
}

impl std::fmt::Display for GeometryWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateContourDropped {
                index,
                duplicate_of,
            } => write!(
                f,
                "shape {index} duplicates shape {duplicate_of} and was dropped"
            ),
        }
    }
}
pub use transform::Transform;

/// Why a polyline cannot be used as a [`Contour`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DegenerateReason {
    /// The polyline is open; a contour must be closed.
    Open,
    /// Fewer than two vertices, so no segment encloses anything.
    TooFewVertices,
    /// The enclosed area is zero within [`EPS_MM`] squared.
    ZeroArea,
    /// A transform with zero determinant collapsed the shape.
    SingularTransform,
}

impl std::fmt::Display for DegenerateReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Open => "the polyline is open",
            Self::TooFewVertices => "the polyline has fewer than two vertices",
            Self::ZeroArea => "the polyline encloses no area",
            Self::SingularTransform => "the transform collapses the shape to a line or point",
        })
    }
}

/// Errors from geometry construction and operations.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GeometryError {
    /// The shape is degenerate and cannot be used.
    #[error("degenerate geometry: {0}")]
    Degenerate(DegenerateReason),
    /// The outline crosses or touches itself: two segments that are not
    /// neighbours meet, or neighbours overlap beyond their shared vertex.
    /// Which area is material is then ambiguous, so it cannot be cut.
    #[error(
        "the outline crosses itself at ({x:.3}, {y:.3}) mm; redraw it so no edge crosses another (in the app, Shape ▸ Repair Outline untangles it; in Inkscape, Path → Break Apart separates joined shapes)",
        x = .at.x,
        y = .at.y
    )]
    SelfIntersecting {
        /// Where the first crossing is, mm in the polyline's coordinates.
        at: Point,
    },
    /// Two closed contours overlap without one containing the other, so
    /// neither part-and-hole nor separate parts describes them. Indices are
    /// input positions, `first` < `second`.
    #[error(
        "shapes {first} and {second} cross each other; separate them or merge them into one shape"
    )]
    ContoursCross {
        /// Input position of the earlier contour.
        first: usize,
        /// Input position of the later contour.
        second: usize,
    },
    /// Contours still cross after the unions that should have joined them:
    /// a defect in the fill resolution, not a problem with the input.
    #[error("the merged shapes still cross each other; this is a defect in the fill resolution")]
    Unresolved,
    /// A non-uniform transform would turn a circular arc into an ellipse,
    /// which a bulge cannot represent.
    #[error("transform does not preserve circular arcs (non-uniform scale or shear)")]
    ArcUnderNonUniformTransform,
    /// A result reaches `reach_mm` from the origin on X or Y, beyond
    /// `limit_mm` ([`MAX_COORDINATE_MM`]), or is not a finite number.
    #[error("geometry reaches {reach_mm} mm from the origin, beyond the {limit_mm} mm limit")]
    CoordinateOutOfRange {
        /// The largest absolute X or Y reached, millimetres; infinite when
        /// a coordinate is not a finite number.
        reach_mm: f64,
        /// The limit it exceeded, millimetres.
        limit_mm: f64,
    },
    /// A mesh was given no triangle.
    #[error("the mesh has no triangles")]
    MeshEmpty,
    /// A mesh has more triangles than [`MAX_TRIANGLES`].
    #[error("the mesh has {triangles} triangles, and a model may have {limit} at most")]
    MeshTooLarge {
        /// How many triangles it has.
        triangles: usize,
        /// The most a mesh may have.
        limit: usize,
    },
    /// A position of a mesh is not a finite number: as it was given, or
    /// once a map had moved it.
    #[error("position {position} of the mesh is not a finite number")]
    MeshNotFinite {
        /// Which position, counted from 0.
        position: usize,
    },
    /// A triangle of a mesh names a position the mesh does not have.
    #[error("triangle {triangle} of the mesh names position {index}, and the mesh has {positions}")]
    MeshIndexOutOfRange {
        /// Which triangle, counted from 0.
        triangle: usize,
        /// The position it names.
        index: u32,
        /// How many positions the mesh has.
        positions: usize,
    },
    /// A height grid was asked for with a cell that is not a positive,
    /// finite size.
    #[error("a height grid's cell is a positive size in millimeters, not {cell_mm}")]
    GridCell {
        /// The cell asked for, millimetres.
        cell_mm: f64,
    },
    /// A height grid was asked for over an area that is not finite, or
    /// whose highest corner is below its lowest.
    #[error("a height grid's area is a rectangle of finite size")]
    GridArea,
    /// A height grid would have more cells than [`MAX_GRID_CELLS`].
    #[error("a height grid of {cells} cells is over the limit of {limit}; use a larger cell")]
    GridTooLarge {
        /// How many cells were asked for.
        cells: f64,
        /// The most a grid may have.
        limit: usize,
    },
    /// A height given for a cell of a height grid is not a finite number.
    #[error("the height given for cell ({i}, {j}) of a height grid is not a finite number")]
    GridHeightNotFinite {
        /// The cell's column, counted from 0 at the lowest X.
        i: u32,
        /// The cell's row, counted from 0 at the lowest Y.
        j: u32,
    },
    /// A geometry routine found its own working data inconsistent:
    /// something it built itself and looks up cannot be missing, and was
    /// (code review finding 1.2). A defect in DreamCarve, never in the
    /// input. The routine stops, because carrying on would leave out a
    /// contour, a hole or a node with no word of it.
    #[error("a defect in DreamCarve's geometry, not in the drawing: {what}")]
    Internal {
        /// The invariant that did not hold, in words.
        what: &'static str,
    },
}

/// `items[index]`, for a lookup the caller's own construction makes sure
/// of; [`GeometryError::Internal`] naming `what` when it is missing, where
/// indexing would panic and `get` with a fallback would leave something
/// out.
pub(crate) fn at<'a, T>(
    items: &'a [T],
    index: usize,
    what: &'static str,
) -> Result<&'a T, GeometryError> {
    items.get(index).ok_or(GeometryError::Internal { what })
}
