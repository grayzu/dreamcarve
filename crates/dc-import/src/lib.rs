// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Importers for DreamCarve. Importers bring geometry into the internal
//! Y-up frame (ADR-0001): SVG ([`import_svg`], phase 1) flips Y; DXF
//! ([`import_dxf`], phase 2) is already Y-up and only scales to millimetres.
//! Pictures ([`bitmap::import`], phase 3.5) are decoded to the 8-bit
//! grayscale a project's bitmap stores; placing them is the caller's.
//! Models ([`model::read_mesh`], phase 7) are STL, OBJ and 3MF meshes, read
//! in the file's own frame: which axis is up is the model's to say; a
//! picture of heights ([`model::read_heights`]) is a PNG, JPEG or TIFF read
//! to 16-bit gray, and [`model::outline`] is a mesh's outline from above.
//!
//! Importers take bytes and return values: no file I/O, no printing.
//! Problems that leave a usable result are [`ImportWarning`]s; anything that
//! makes the result untrustworthy is an [`ImportError`].

pub mod bitmap;
pub mod contour;
pub mod dxf;
pub mod model;
pub mod prep;
mod round;
pub mod svg;
mod xml_limits;

pub use bitmap::{BITMAP_PNG_COMPRESSION, ImageFormat};
pub use dxf::{
    DxfImport, DxfImportOptions, DxfLayer, DxfReadError, DxfUnits, HatchProblem,
    JOIN_TOLERANCE_DEFAULT_MM, MAX_BLOCKS_NAMED, MAX_HATCH_BOUNDARIES, MAX_HATCH_EDGES,
    MAX_INSERT_DEPTH, import_dxf,
};
pub use prep::walk::HiddenReason;
pub use svg::{
    MAX_IMPORT_VERTICES, MAX_SVG_ATTRIBUTES, MAX_SVG_DEPTH, MIN_FLATTEN_TOLERANCE_MM, RootUnits,
    SvgImport, SvgImportOptions, import_svg,
};

/// Why an import produced no result.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// The bytes are not an SVG document usvg can read (not UTF-8, not
    /// well-formed XML, or no valid size).
    #[error("SVG could not be read: {0}")]
    Svg(#[from] usvg::Error),
    /// The SVG's elements nest more than [`MAX_SVG_DEPTH`] deep, found by
    /// a scan before the XML is parsed, since the parser recurses once a
    /// level with no bound of its own.
    #[error(
        "SVG could not be read: its elements are nested more than {limit} deep; flatten its groups in the program that made it"
    )]
    SvgTooDeep {
        /// The deepest the elements may nest.
        limit: usize,
    },
    /// An element of the SVG carries more than [`MAX_SVG_ATTRIBUTES`]
    /// attributes, found by a scan before the XML is parsed.
    #[error("SVG could not be read: an element has more than {limit} attributes")]
    SvgTooManyAttributes {
        /// The most attributes an element may carry.
        limit: usize,
    },
    /// The SVG has a document type declaration with an internal subset,
    /// or declares entities or document type rules (`<!ENTITY`,
    /// `<!ATTLIST`, `<!ELEMENT`, `<!NOTATION`) anywhere. The parser
    /// expands an entity's markup into elements, so such a file could be
    /// far deeper or larger than its text, and the scan before parsing
    /// does not read a DTD; it refuses one instead. Inkscape and current
    /// exporters write no DOCTYPE, or a plain one, which is read.
    #[error(
        "SVG could not be read: it declares its own entities or document type rules, which DreamCarve does not read; save it again as plain SVG"
    )]
    SvgDeclarations,
    /// The scan before parsing found markup it does not recognise at
    /// `offset`: a comment, CDATA section, processing instruction or tag
    /// that never ends, or a `<` that starts none of them. What cannot
    /// be scanned is not parsed.
    #[error("SVG could not be read: its markup at byte {offset} is not well-formed")]
    SvgMalformed {
        /// The byte offset of the `<` that starts it.
        offset: usize,
    },
    /// The SVG is compressed (SVGZ, a gzip stream). DreamCarve reads
    /// uncompressed SVG only, and refuses compressed bytes before
    /// anything inflates them.
    #[error("SVG could not be read: it is compressed (SVGZ); save it as plain SVG")]
    SvgCompressed,
    /// The bytes are not a readable DXF document (a group code or value
    /// that does not parse, or a truncated file).
    #[error("DXF could not be read: {0}")]
    Dxf(#[from] DxfReadError),
    /// The DXF declares no units DreamCarve can scale from (`$INSUNITS`
    /// absent, 0, or a unit outside inch, foot, mile, mm, cm, m) and the
    /// caller gave no override.
    #[error(
        "DXF declares no usable units ($INSUNITS is {declared}); say which units it is drawn in"
    )]
    UnitsUnknown {
        /// What `$INSUNITS` held: `unitless` when absent or 0, else the
        /// unit's name.
        declared: String,
    },
    /// The join tolerance is negative or not finite.
    #[error("join tolerance {tolerance_mm} mm must be a finite length of 0 or more")]
    InvalidJoinTolerance {
        /// The rejected tolerance, millimetres.
        tolerance_mm: f64,
    },
    /// A path's coordinates are NaN or infinite after transforming to mm.
    #[error("path `{path}` has a coordinate that is not a finite number")]
    NonFinite {
        /// Name the path would have been imported under.
        path: String,
    },
    /// A path reaches further from the origin than
    /// [`dc_geometry::MAX_COORDINATE_MM`] once converted to millimetres.
    #[error("path `{path}` reaches beyond {limit_mm} mm from the origin")]
    CoordinateOutOfRange {
        /// Name the path would have been imported under.
        path: String,
        /// The limit it exceeded, millimetres.
        limit_mm: f64,
    },
    /// Flattening would produce more than `limit` vertices in total.
    #[error(
        "the drawing flattens to more than {limit} vertices; simplify it or raise the tolerance"
    )]
    TooManyVertices {
        /// The vertex cap that was exceeded.
        limit: usize,
    },
    /// Expanding the drawing's block inserts and arrays (INSERT, MINSERT)
    /// would visit more than `limit` entities, almost always nested arrays
    /// of blocks that hold little or nothing.
    #[error(
        "the drawing's block inserts and arrays expand to more than {limit} entities; explode or simplify them"
    )]
    TooMuchWork {
        /// The entity-visit cap that was exceeded.
        limit: usize,
    },
    /// Joining a DXF's open shapes end to end, and dropping its repeated
    /// shapes, would take more than `limit` comparisons (review 1.5):
    /// thousands of line ends crowd within the join tolerance of one
    /// point, or thousands of different shapes have the same corners.
    #[error(
        "joining the drawing's lines takes more than {limit} comparisons: too many of them end at one point, or too many shapes lie on one another; simplify the drawing in the CAD program, or lower the join tolerance"
    )]
    DxfJoinTooMuchWork {
        /// The comparison cap that was exceeded.
        limit: usize,
    },
    /// A DXF HATCH declares more boundary paths than
    /// [`dxf::MAX_HATCH_BOUNDARIES`], or more edges, polyline vertices and
    /// spline knots and control points than [`dxf::MAX_HATCH_EDGES`];
    /// refused before any of them is read (#668).
    #[error(
        "DXF HATCH `{hatch}` declares {declared} {what}, more than the {limit} one hatch may have; simplify or explode it in the CAD program"
    )]
    DxfHatchTooLarge {
        /// The hatch's handle (group 5); empty when it has none.
        hatch: String,
        /// What was counted: `boundary paths` or `edges and vertices`.
        what: &'static str,
        /// The count the file declares, or the running total that passed
        /// the cap.
        declared: i64,
        /// The cap.
        limit: usize,
    },
    /// The page size is NaN, infinite, not positive, or larger than
    /// [`dc_geometry::MAX_COORDINATE_MM`] on a side.
    #[error(
        "SVG page size {width_mm} × {height_mm} mm is not a positive finite size within limits"
    )]
    InvalidPageSize {
        /// Page width, millimetres.
        width_mm: f64,
        /// Page height, millimetres.
        height_mm: f64,
    },
    /// The flattening tolerance is not finite or is below
    /// [`svg::MIN_FLATTEN_TOLERANCE_MM`].
    #[error("flatten tolerance {tolerance_mm} mm must be a finite length of at least 0.001 mm")]
    InvalidTolerance {
        /// The rejected tolerance, millimetres.
        tolerance_mm: f64,
    },
    /// An image-prep threshold is outside `0` to
    /// [`prep::MAX_THRESHOLD_PCT`] percent (3.4, `prep_threshold_range`).
    #[error(
        "{flag} {value_pct} is not between 0 and {} percent of the design's height",
        prep::MAX_THRESHOLD_PCT
    )]
    PrepThresholdRange {
        /// The option, as the command line spells it (`--min-detail`,
        /// `--smooth`).
        flag: &'static str,
        /// The rejected value, percent.
        value_pct: f64,
    },
    /// Nothing is left to prepare: nothing is drawn, the design has no
    /// height, or clean-up dropped everything (3.4, `prep_nothing_left`).
    #[error("nothing is left to prepare: no visible shape of any size remains")]
    PrepNothingLeft,
    /// The prepared pieces cannot be read back as the shapes they were
    /// made as, a defect and not a property of the input (3.4,
    /// `prep_output_unreadable`).
    #[error("the prepared shapes could not be read back: {reason}")]
    PrepOutputUnreadable {
        /// What did not hold.
        reason: String,
    },
    /// A picture (PNG or JPEG) could not be decoded: not the format its
    /// signature claims, truncated, corrupt, empty, or past a decoder
    /// limit ([`bitmap::import`]).
    #[error("the picture could not be read: {reason}")]
    ImageDecode {
        /// What the decoder found.
        reason: String,
    },
    /// A side of the picture is above [`dc_project::MAX_BITMAP_SIDE_PX`],
    /// read from its header before any image data is decoded (security
    /// review M4).
    #[error(
        "the picture is {width_px} × {height_px} px, and a side is at most {limit_px} px; scale it down first"
    )]
    ImageTooLarge {
        /// The picture's width, pixels, as its header says.
        width_px: u32,
        /// The picture's height, pixels, as its header says.
        height_px: u32,
        /// [`dc_project::MAX_BITMAP_SIDE_PX`].
        limit_px: u32,
    },
    /// The file's extension names one picture format and its first bytes
    /// are the other's.
    #[error(
        "the file is named as a {} picture but holds a {}; rename it to match",
        extension.name(),
        found.name()
    )]
    ImageFormatMismatch {
        /// The format the extension names.
        extension: ImageFormat,
        /// The format the signature shows.
        found: ImageFormat,
    },
    /// A mesh file could not be read, for a reason that is not on one
    /// line of it: a binary STL whose length is not the one its count
    /// gives, a file with no triangles ([`model::read_mesh`]).
    #[error("the {format} file could not be read: {reason}")]
    MeshUnreadable {
        /// The format it was read as.
        format: model::ModelFormat,
        /// What was found.
        reason: String,
    },
    /// A line of a text STL or an OBJ could not be read (functional 128:
    /// a file is refused whole, with the line and the reason).
    #[error("the {format} file could not be read: line {line}: {reason}")]
    MeshLine {
        /// The format it was read as.
        format: model::ModelFormat,
        /// The line, counted from 1; for an OBJ line continued with `\`,
        /// the line it began on.
        line: usize,
        /// What was found there.
        reason: String,
    },
    /// The file has more triangles than [`dc_geometry::MAX_TRIANGLES`];
    /// refused from the count, before they are read, where the format
    /// states one.
    #[error(
        "the mesh has more than {limit} triangles; reduce it (decimate or simplify) in the program that made it and add it again"
    )]
    MeshTooLarge {
        /// [`dc_geometry::MAX_TRIANGLES`].
        limit: usize,
    },
    /// An element of a 3MF's model part, or a part of its package, could
    /// not be read (functional 128: a file is refused whole, with the
    /// reason).
    #[error("the 3MF file could not be read: {element}: {reason}")]
    MeshElement {
        /// The element at fault, as `vertex 3 of object 1`, `build item
        /// 2` or `model`.
        element: String,
        /// What was found there.
        reason: String,
    },
    /// A part of a 3MF package unpacks to more than the reader allows
    /// (512 MB for the package), by the size its entry states or by what
    /// it inflates to: a zip bomb, or a model far over
    /// [`dc_geometry::MAX_TRIANGLES`].
    #[error(
        "the 3MF package's part `{part}` unpacks to more than {limit_bytes} bytes; reduce the mesh in the program that made it"
    )]
    MeshPackageTooLarge {
        /// The part's name in the package.
        part: String,
        /// What was left of the package's allowance, bytes.
        limit_bytes: u64,
    },
    /// A 3MF's `model` element declares more namespaces beyond the
    /// core's, or lists more required extensions, than a file may. The
    /// published extensions are a handful.
    #[error(
        "the 3MF file could not be read: its model declares or requires more than {limit} extensions"
    )]
    MeshTooManyExtensions {
        /// The most namespaces, and the most required prefixes, a model
        /// may have.
        limit: usize,
    },
    /// A 3MF requires an extension DreamCarve does not support (it reads
    /// the core specification alone), and the specification says a
    /// consumer must not process such a file (3MF core 3.4; the
    /// maintainer's decision of 2026-12-02).
    #[error(
        "the 3MF file requires {}, which DreamCarve does not read; save it without that extension in the program that made it",
        model::required_extensions(extensions)
    )]
    MeshExtensionRequired {
        /// Each required extension: the prefix the file lists and the
        /// namespace it declares for it, in the prefixes' order.
        extensions: Vec<model::RequiredExtension>,
    },
    /// A 3MF lists a prefix in `requiredextensions` that its model never
    /// declares, which makes the file invalid (3MF core 3.4).
    #[error(
        "the 3MF file could not be read: it requires the extension prefix `{prefix}`, which its model never declares"
    )]
    MeshRequiredPrefixUndeclared {
        /// The first such prefix, in sorted order.
        prefix: String,
    },
    /// [`model::read_mesh`] was given a picture format, which holds
    /// heights and not a mesh.
    #[error("a {format} file is a picture of heights, not a mesh")]
    NotAMesh {
        /// The format given.
        format: model::ModelFormat,
    },
    /// The triangles read do not make a mesh. The readers check what
    /// [`dc_geometry::TriMesh::new`] checks before they build one, so
    /// this is not expected.
    #[error("the mesh is not usable: {0}")]
    MeshGeometry(#[from] dc_geometry::GeometryError),
    /// [`model::read_heights`] was given a mesh format, which holds
    /// triangles and not a picture of heights.
    #[error("a {format} file is a mesh, not a picture of heights")]
    NotAPicture {
        /// The format given.
        format: model::ModelFormat,
    },
    /// Every value of a TIFF of 32-bit float or signed samples that is
    /// neither no-data nor a non-finite number is the one number, so
    /// there is no lowest and highest to spread the heights between
    /// (acceptance 166).
    #[error(
        "the TIFF's values are all {value}, so it has no heights to cut; it needs a lowest and a highest value"
    )]
    HeightsFlat {
        /// The one value, in the file's own units; `NaN` when the file
        /// has no value at all that is a number and not no-data.
        value: f64,
    },
    /// A filled subpath of a contour heightmap's drawing is open, its
    /// ends further apart than [`contour::CONTOUR_JOIN_TOLERANCE_MM`]:
    /// its fill would close it with a straight line nobody drew
    /// (capability 178, `contour_region_open`).
    #[error(
        "`{path}` is filled but not closed: its ends are {gap_mm:.3} mm apart, and the fill would close it with a straight line nobody drew; close it in the program that made it"
    )]
    ContourRegionOpen {
        /// The path's id, or `path-N`.
        path: String,
        /// How far apart its ends are, mm.
        gap_mm: f64,
    },
    /// A mesh covers no area seen from above (every triangle stands on
    /// edge), so it has no outline ([`model::outline`]).
    #[error("the mesh covers no area seen from above, so it has no outline; turn it to lie flat")]
    MeshNoOutline,
}

impl ImportError {
    /// The stable `snake_case` code of an image-prep error (functional
    /// 49g) or of a contour heightmap's (`contour_region_open`); `None`
    /// for the importer's other errors.
    #[must_use]
    pub const fn code(&self) -> Option<&'static str> {
        match self {
            Self::PrepThresholdRange { .. } => Some("prep_threshold_range"),
            Self::PrepNothingLeft => Some("prep_nothing_left"),
            Self::PrepOutputUnreadable { .. } => Some("prep_output_unreadable"),
            Self::ContourRegionOpen { .. } => Some("contour_region_open"),
            _ => None,
        }
    }
}

/// Something in the input that was skipped or reinterpreted. The import
/// result is still usable. Path names are the definition names the paths
/// were (or would have been) imported under.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportWarning {
    /// `count` text elements were skipped; text is out of scope in phase 1.
    /// Convert text to paths in the drawing program to import it.
    TextIgnored {
        /// Number of `<text>` elements in the document.
        count: usize,
    },
    /// `count` raster or nested-SVG images were skipped.
    ImagesIgnored {
        /// Number of `<image>` elements in the document.
        count: usize,
    },
    /// Path `path` is painted with a gradient or pattern. Its geometry was
    /// imported; paint never affects geometry.
    PaintServerIgnored {
        /// Name of the imported definition.
        path: String,
    },
    /// The group `group` has a clip path. Its contents were imported
    /// unclipped.
    ClipPathIgnored {
        /// The group's SVG id, or empty when it has none.
        group: String,
    },
    /// The group `group` has a mask. Its contents were imported unmasked.
    MaskIgnored {
        /// The group's SVG id, or empty when it has none.
        group: String,
    },
    /// Closed subpath `subpath` (0-based, in path order) of `path` encloses
    /// no area and was dropped.
    ZeroAreaDropped {
        /// Name of the path.
        path: String,
        /// Index of the subpath among the path's flattened subpaths.
        subpath: usize,
    },
    /// Path `path` produced no usable geometry and no definition was made.
    EmptyPath {
        /// Name of the path.
        path: String,
    },
    /// The root declares a physical size in `units` but has no `viewBox`.
    /// Per the SVG specification, user units are then CSS pixels (96 per
    /// inch), not `units`; check the imported size.
    PhysicalSizeWithoutViewBox {
        /// The units on the root `width`/`height`.
        units: RootUnits,
    },
    /// DXF entities DreamCarve does not read were skipped: how many of each
    /// type, keyed by the DXF type name (`TEXT`, `DIMENSION`, `MTEXT`, ...).
    /// `POLYLINE (mesh)` counts polygon and polyface meshes; `<TYPE>
    /// (degenerate)` counts entities with no length, too few vertices, an
    /// INSERT scale of 0, or a zero extrusion direction; `<TYPE> (not in
    /// the XY plane)` counts entities whose extrusion direction is not ±Z.
    DxfEntitiesSkipped {
        /// Skipped entities per type name, in name order.
        counts: std::collections::BTreeMap<String, usize>,
    },
    /// An INSERT of block `block` nests more than [`MAX_INSERT_DEPTH`]
    /// levels deep; the levels past the limit were skipped.
    DxfInsertTooDeep {
        /// The block whose insert exceeded the limit.
        block: String,
    },
    /// An INSERT names a block the file does not define; it was skipped.
    /// One warning per block, for the first [`dxf::MAX_BLOCKS_NAMED`] of
    /// them.
    DxfBlockMissing {
        /// The missing block's name.
        block: String,
    },
    /// INSERTs of more undefined blocks than [`dxf::MAX_BLOCKS_NAMED`]
    /// were skipped: the blocks past those named, counted
    /// (`dxf_block_missing`).
    DxfBlocksMissingUnnamed {
        /// How many more distinct blocks.
        count: usize,
    },
    /// More blocks than [`dxf::MAX_BLOCKS_NAMED`] nest past
    /// [`MAX_INSERT_DEPTH`]: the blocks past those named, counted
    /// (`dxf_insert_too_deep`).
    DxfInsertsTooDeepUnnamed {
        /// How many more distinct blocks.
        count: usize,
    },
    /// A DXF from before R2007 is written in a code page DreamCarve has
    /// no table for, such as the multi-byte `ANSI_932` (Shift-JIS), and
    /// some of its text is not ASCII. That text, such as layer names and
    /// so shape names, was read as Windows-1252 and may show wrong
    /// characters; the geometry is not affected.
    DxfCodePageUnsupported {
        /// The `$DWGCODEPAGE` value, as the file writes it.
        code_page: String,
    },
    /// A DXF HATCH's boundary could not be read, so the hatch was skipped
    /// (#668, `dxf_hatch_unreadable`).
    DxfHatchUnreadable {
        /// The hatch's handle (group 5); empty when it has none.
        hatch: String,
        /// Its layer.
        layer: String,
        /// What is wrong with its boundary.
        problem: HatchProblem,
    },
    /// HATCH boundary loops that repeat a closed shape drawn on its own,
    /// such as an associative hatch's boundary polyline, were left out so
    /// the shape is imported once (#668, `dxf_hatch_boundary_duplicate`).
    DxfHatchBoundaryDuplicate {
        /// How many loops were left out.
        count: usize,
    },
    /// Open DXF paths (lines, arcs, open polylines and splines) that
    /// `image-prep` left out: a DXF line has no width, so there is no area
    /// to outline (#669, `dxf_open_path_not_convertible`).
    DxfOpenPathNotConvertible {
        /// How many open paths.
        count: usize,
        /// The name of the first, as `init` would name it.
        first: String,
    },
    /// Outlines of different paths cross (3.4, `shapes_overlap`): `count`
    /// pairs, the first named, and where its two shapes meet.
    ShapesOverlap {
        /// Number of overlapping pairs of paths.
        count: usize,
        /// Name of the earlier path of the first pair.
        first: String,
        /// Name of the later path of the first pair.
        second: String,
        /// X of the middle of the first pair's crossing, mm, Y-up frame.
        x_mm: f64,
        /// Y of the middle of the first pair's crossing, mm, Y-up frame.
        y_mm: f64,
    },
    /// A filled path lies wholly inside another filled path (3.4,
    /// `svg_hole_as_separate_path`): `count` such inner paths.
    SvgHoleAsSeparatePath {
        /// Number of inner paths.
        count: usize,
        /// Name of the first inner path.
        inner: String,
        /// Name of the path that contains it.
        outer: String,
    },
    /// A path has a stroke and no fill (3.4, `svg_stroke_only_path`), so
    /// the importer reads its centreline, an open path.
    SvgStrokeOnlyPath {
        /// Number of such paths.
        count: usize,
        /// Name of the first.
        first: String,
        /// The first one's stroke width, mm.
        width_mm: f64,
    },
    /// Objects that are not drawn (3.4, `svg_hidden_object`): those in a
    /// `display:none` element, which the import leaves out, or, in a
    /// warning of their own, those hidden some other way, which it
    /// imports.
    SvgHiddenObject {
        /// Number of hidden shapes.
        count: usize,
        /// The first one's id, or its layer's.
        first: String,
        /// Why the first is not drawn; `DisplayNone` for the warning
        /// about shapes left out, and never otherwise.
        reason: HiddenReason,
    },
    /// Text, images, clip paths or masks that cannot become shapes (3.4,
    /// `svg_object_not_convertible`), counted over the whole document.
    SvgObjectNotConvertible {
        /// Which kind.
        kind: NotConvertible,
        /// How many there are.
        count: usize,
        /// For a clip path or mask, the id of the first group using it,
        /// or empty; empty for text and images.
        group: String,
    },
    /// The stroker could not build the outline of a path's stroke (3.4,
    /// `prep_stroke_failed`), so the path's stroke was left out of the
    /// prepared drawing.
    PrepStrokeFailed {
        /// Name of the path.
        path: String,
    },
    /// The ink is mostly thin line work, which `--regions` prepares
    /// better (3.4, `prep_regions_suggested`).
    PrepRegionsSuggested {
        /// The ink's median width, mm.
        median_width_mm: f64,
        /// The design's height, mm.
        height_mm: f64,
    },
    /// Ink components that enclose no space leave nothing to cut in
    /// regions mode (3.4, `prep_regions_open_ink`).
    PrepRegionsOpenInk {
        /// How many components have no hole.
        count: usize,
    },
    /// A filled shape covers nearly the whole drawing and has the art
    /// inside it or in front of it: a page background (3.4,
    /// `prep_background_shape`).
    PrepBackgroundShape {
        /// Name of the path.
        path: String,
        /// The share of the drawing's box it covers, 0 to 1.
        covers: f64,
    },
    /// Pieces under the minimum detail were dropped (3.4,
    /// `prep_speck_dropped`).
    PrepSpeckDropped {
        /// How many.
        count: usize,
        /// The widest point of the widest one dropped, mm.
        largest_mm: f64,
        /// The threshold, mm.
        threshold_mm: f64,
    },
    /// Holes under the minimum detail were filled (3.4,
    /// `prep_hole_filled`).
    PrepHoleFilled {
        /// How many.
        count: usize,
        /// The widest point of the widest one filled, mm.
        largest_mm: f64,
    },
    /// Smoothing was left out of pieces where it would have made outlines
    /// cross (3.4, `prep_smooth_skipped`).
    PrepSmoothSkipped {
        /// How many pieces were left as they were.
        count: usize,
    },
    /// The smoothing threshold is above half the minimum detail (3.4,
    /// `prep_smooth_exceeds_detail`).
    PrepSmoothExceedsDetail {
        /// `--smooth`, percent.
        smooth_pct: f64,
        /// `--min-detail`, percent.
        min_detail_pct: f64,
    },
    /// Pieces or holes whose widest point is under the default minimum
    /// detail (3.4, `feature_below_size`).
    FeatureBelowSize {
        /// Number of pieces and holes under the threshold.
        count: usize,
        /// The smallest one's widest point, mm.
        smallest_mm: f64,
        /// The threshold, mm.
        threshold_mm: f64,
        /// The design's height the threshold is relative to, mm.
        height_mm: f64,
    },
    /// The picture has 16 bits per sample; each was taken by its high
    /// byte (capability 48, `image_16_bit`).
    Image16Bit,
    /// Some of the picture's pixels are not opaque; they were composited
    /// on white (capability 48, `image_alpha_flattened`).
    ImageAlphaFlattened,
    /// Some of the picture's pixels are in colour; the picture was
    /// converted to grayscale by Rec. 601 luminance (capability 48,
    /// `image_colour_converted`).
    ImageColourConverted,
    /// `count` faces of an OBJ were left out: each has fewer than three
    /// corners or names a vertex that is not there (acceptance 160,
    /// `mesh_faces_skipped`).
    MeshFacesSkipped {
        /// How many faces were left out.
        count: usize,
        /// The line of the first, counted from 1.
        first_line: usize,
    },
    /// The mesh has more separate pieces than a file is split into, so
    /// it was kept as one body (functional 130, `mesh_too_many_bodies`).
    MeshTooManyBodies {
        /// How many separate pieces the mesh has.
        bodies: usize,
        /// [`dc_geometry::MAX_BODIES`].
        limit: usize,
    },
    /// A 3MF declares an extension and does not require it, which is not
    /// read: the core mesh is, and what the extension adds (slices, beam
    /// lattices, colours, parts in other files of the package) is left
    /// out (functional 128, `mesh_extension_ignored`). A required one
    /// refuses the file ([`ImportError::MeshExtensionRequired`]).
    MeshExtensionIgnored {
        /// The extension's XML namespace.
        namespace: String,
    },
    /// A 3MF has base materials, which are not read (functional 128,
    /// `mesh_materials_ignored`).
    MeshMaterialsIgnored,
    /// A build item of a 3MF places no triangles of a `model` object (an
    /// empty object, or supports alone), so it made no body
    /// (`mesh_build_item_empty`).
    MeshBuildItemEmpty {
        /// The build item, counted from 1.
        item: usize,
    },
    /// `cells` samples of a TIFF of 32-bit float or signed values are the
    /// file's no-data value or not a finite number; they were read as the
    /// lowest height (acceptance 166, `heights_no_data`).
    HeightsNoData {
        /// How many samples.
        cells: usize,
    },
    /// Shapes with no fill (`fill="none"`), or hidden, are not height
    /// regions of a contour heightmap and were left out (contour
    /// heightmap addendum, capability 172, `contour_unfilled_shapes`).
    UnfilledShapes {
        /// How many shapes.
        count: usize,
        /// The first one's id, or `path-N`.
        first: String,
    },
    /// Part of path `path` lies off the page; a contour heightmap's
    /// region is clipped to the page, so that part was left out
    /// (capability 178, `contour_off_page`).
    ContourOffPage {
        /// The path's id, or `path-N`.
        path: String,
    },
}

/// The kinds of SVG content that cannot become shapes
/// ([`ImportWarning::SvgObjectNotConvertible`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotConvertible {
    /// Live `<text>`.
    Text,
    /// A raster or nested-SVG `<image>`.
    Image,
    /// A clip path.
    ClipPath,
    /// A mask.
    Mask,
}

impl NotConvertible {
    /// The kind as the warning table writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::ClipPath => "clip_path",
            Self::Mask => "mask",
        }
    }
}

impl ImportWarning {
    /// The stable `snake_case` code of the warning (functional 49g). The
    /// four existing text, image, clip-path and mask warnings share
    /// `svg_object_not_convertible` with the 3.4 variant that counts them.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::TextIgnored { .. }
            | Self::ImagesIgnored { .. }
            | Self::ClipPathIgnored { .. }
            | Self::MaskIgnored { .. }
            | Self::SvgObjectNotConvertible { .. } => "svg_object_not_convertible",
            Self::PaintServerIgnored { .. } => "svg_paint_server_ignored",
            Self::ZeroAreaDropped { .. } => "svg_zero_area_dropped",
            Self::EmptyPath { .. } => "svg_empty_path",
            Self::PhysicalSizeWithoutViewBox { .. } => "svg_physical_size_without_view_box",
            Self::DxfEntitiesSkipped { .. } => "dxf_entities_skipped",
            Self::DxfInsertTooDeep { .. } | Self::DxfInsertsTooDeepUnnamed { .. } => {
                "dxf_insert_too_deep"
            }
            Self::DxfBlockMissing { .. } | Self::DxfBlocksMissingUnnamed { .. } => {
                "dxf_block_missing"
            }
            Self::DxfCodePageUnsupported { .. } => "dxf_code_page_unsupported",
            Self::DxfHatchUnreadable { .. } => "dxf_hatch_unreadable",
            Self::DxfHatchBoundaryDuplicate { .. } => "dxf_hatch_boundary_duplicate",
            Self::DxfOpenPathNotConvertible { .. } => "dxf_open_path_not_convertible",
            Self::ShapesOverlap { .. } => "shapes_overlap",
            Self::SvgHoleAsSeparatePath { .. } => "svg_hole_as_separate_path",
            Self::SvgStrokeOnlyPath { .. } => "svg_stroke_only_path",
            Self::SvgHiddenObject { .. } => "svg_hidden_object",
            Self::PrepStrokeFailed { .. } => "prep_stroke_failed",
            Self::PrepRegionsSuggested { .. } => "prep_regions_suggested",
            Self::PrepRegionsOpenInk { .. } => "prep_regions_open_ink",
            Self::PrepBackgroundShape { .. } => "prep_background_shape",
            Self::PrepSpeckDropped { .. } => "prep_speck_dropped",
            Self::PrepHoleFilled { .. } => "prep_hole_filled",
            Self::PrepSmoothSkipped { .. } => "prep_smooth_skipped",
            Self::PrepSmoothExceedsDetail { .. } => "prep_smooth_exceeds_detail",
            Self::FeatureBelowSize { .. } => "feature_below_size",
            Self::Image16Bit => "image_16_bit",
            Self::ImageAlphaFlattened => "image_alpha_flattened",
            Self::ImageColourConverted => "image_colour_converted",
            Self::MeshFacesSkipped { .. } => "mesh_faces_skipped",
            Self::MeshTooManyBodies { .. } => "mesh_too_many_bodies",
            Self::MeshExtensionIgnored { .. } => "mesh_extension_ignored",
            Self::MeshMaterialsIgnored => "mesh_materials_ignored",
            Self::MeshBuildItemEmpty { .. } => "mesh_build_item_empty",
            Self::HeightsNoData { .. } => "heights_no_data",
            Self::UnfilledShapes { .. } => "contour_unfilled_shapes",
            Self::ContourOffPage { .. } => "contour_off_page",
        }
    }
}

/// Appended to the messages that `image-prep` fixes.
const IMAGE_PREP_FIXES: &str = "; `dreamcarve image-prep` would fix this";

impl ImportWarning {
    /// The message without the advice to run `dreamcarve image-prep`, for
    /// the report of `image-prep` itself, where the user already has. A
    /// warning that never gave the advice is its [`Display`](std::fmt::Display)
    /// text.
    #[must_use]
    pub fn message_without_advice(&self) -> String {
        let message = self.to_string();
        match message.strip_suffix(IMAGE_PREP_FIXES) {
            Some(rest) => rest.to_owned(),
            None => message,
        }
    }
}

impl std::fmt::Display for ImportWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TextIgnored { count } => write!(
                f,
                "{count} text element(s) skipped; convert text to paths in your drawing program to import it"
            ),
            Self::ImagesIgnored { count } => {
                write!(
                    f,
                    "{count} image(s) skipped; trace images in Inkscape first"
                )
            }
            Self::PaintServerIgnored { path } => write!(
                f,
                "path `{path}` uses a gradient or pattern; its outline was imported"
            ),
            Self::ClipPathIgnored { group } => write!(
                f,
                "clip path on group `{group}` ignored; its shapes were imported unclipped; expand clips and masks in your drawing program"
            ),
            Self::MaskIgnored { group } => write!(
                f,
                "mask on group `{group}` ignored; its shapes were imported unmasked; expand clips and masks in your drawing program"
            ),
            Self::ZeroAreaDropped { path, subpath } => write!(
                f,
                "closed subpath {subpath} of path `{path}` encloses no area and was dropped"
            ),
            Self::EmptyPath { path } => {
                write!(f, "path `{path}` has no usable geometry and was skipped")
            }
            Self::PhysicalSizeWithoutViewBox { units } => write!(
                f,
                "page size is in {units} but there is no viewBox, so coordinates are read as CSS pixels (96 per inch)"
            ),
            Self::DxfEntitiesSkipped { counts } => {
                let total: usize = counts.values().sum();
                write!(
                    f,
                    "dxf_entities_skipped: {total} entity(ies) DreamCarve does not read were skipped: "
                )?;
                for (i, (kind, count)) in counts.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{kind}: {count}")?;
                }
                Ok(())
            }
            Self::DxfInsertTooDeep { block } => write!(
                f,
                "block `{block}` is inserted more than {MAX_INSERT_DEPTH} levels deep; the deeper levels were skipped"
            ),
            Self::DxfBlockMissing { block } => {
                write!(f, "INSERT of undefined block `{block}` was skipped")
            }
            Self::DxfBlocksMissingUnnamed { count } => {
                write!(f, "INSERTs of {count} more undefined blocks were skipped")
            }
            Self::DxfInsertsTooDeepUnnamed { count } => write!(
                f,
                "{count} more blocks are inserted more than {MAX_INSERT_DEPTH} levels deep; the deeper levels were skipped"
            ),
            Self::DxfCodePageUnsupported { code_page } => write!(
                f,
                "the drawing's text is in code page `{code_page}`, which DreamCarve cannot read; layer names were read as Windows-1252 and may show wrong characters"
            ),
            Self::DxfHatchUnreadable {
                hatch,
                layer,
                problem,
            } => write!(
                f,
                "HATCH `{hatch}` on layer `{layer}` was skipped: {problem}; redraw its boundary as closed polylines in the CAD program"
            ),
            Self::DxfOpenPathNotConvertible { count, first } => write!(
                f,
                "{count} open path(s) were left out, the first `{first}`: a DXF line has no width to make an area of; close the shape in the CAD program, or draw the line's outline"
            ),
            Self::DxfHatchBoundaryDuplicate { count } => write!(
                f,
                "{count} HATCH boundary loop(s) repeat a shape drawn on its own and were imported once, as that shape"
            ),
            Self::ShapesOverlap {
                count,
                first,
                second,
                x_mm,
                y_mm,
            } => write!(
                f,
                "{count} pair(s) of shapes overlap; the first is `{first}` and `{second}`, meeting near ({x_mm:.2}, {y_mm:.2}) mm; unite them or move them apart{IMAGE_PREP_FIXES}"
            ),
            Self::SvgHoleAsSeparatePath {
                count,
                inner,
                outer,
            } => write!(
                f,
                "{count} filled path(s) lie wholly inside another filled path; the first is `{inner}` inside `{outer}`. They are separate shapes, a hole only where an operation targets both; make each one path with a hole{IMAGE_PREP_FIXES}"
            ),
            Self::SvgStrokeOnlyPath {
                count,
                first,
                width_mm,
            } => write!(
                f,
                "{count} path(s) have a stroke and no fill; the first is `{first}`, stroked {width_mm:.3} mm wide. Only its centreline is imported, an open path no Inlay or V-Carve can cut; turn strokes into shapes{IMAGE_PREP_FIXES}"
            ),
            // usvg drops a `display:none` subtree: nothing of it is in
            // the project, and `image-prep` has nothing to fix.
            Self::SvgHiddenObject {
                count,
                first,
                reason: HiddenReason::DisplayNone,
            } => write!(
                f,
                "{count} object(s) are in a layer that is not drawn (display:none) and were left out; the first is `{first}`; show the layer in your drawing program to cut them"
            ),
            Self::SvgHiddenObject {
                count,
                first,
                reason,
            } => write!(
                f,
                "{count} object(s) are not drawn ({}) but are imported and would be cut; the first is `{first}`; skip them{IMAGE_PREP_FIXES}",
                reason.describe()
            ),
            Self::SvgObjectNotConvertible { kind, count, group } => {
                let on = if group.is_empty() {
                    String::new()
                } else {
                    format!(", the first on `{group}`")
                };
                match kind {
                    NotConvertible::Text => write!(
                        f,
                        "{count} text element(s) skipped; convert text to paths in your drawing program"
                    ),
                    NotConvertible::Image => write!(
                        f,
                        "{count} image(s) skipped; trace images in Inkscape first"
                    ),
                    NotConvertible::ClipPath => write!(
                        f,
                        "{count} clip path(s) ignored{on}; their shapes are imported unclipped; expand clips and masks in your drawing program"
                    ),
                    NotConvertible::Mask => write!(
                        f,
                        "{count} mask(s) ignored{on}; their shapes are imported unmasked; expand clips and masks in your drawing program"
                    ),
                }
            }
            Self::PrepStrokeFailed { path } => write!(
                f,
                "the stroke of {path} could not be turned into an area and was left out"
            ),
            Self::PrepRegionsSuggested {
                median_width_mm,
                height_mm,
            } => write!(
                f,
                "the ink is thin line work, {median_width_mm:.2} mm wide in the middle of a {height_mm:.1} mm design; `--regions` prepares the spaces between the lines, which is what an inlay of line art cuts"
            ),
            Self::PrepRegionsOpenInk { count } => write!(
                f,
                "{count} piece(s) of ink enclose no space, so regions mode leaves nothing to cut there; close the lines in your drawing program if a space was meant"
            ),
            Self::PrepBackgroundShape { path, covers } => write!(
                f,
                "`{path}` is a filled shape over {:.0}% of the drawing's box with the art inside or in front of it, probably a page background; delete it in your drawing program or the art becomes holes",
                covers * 100.0
            ),
            Self::PrepSpeckDropped {
                count,
                largest_mm,
                threshold_mm,
            } => write!(
                f,
                "{count} piece(s) narrower than {threshold_mm:.3} mm were dropped, the widest {largest_mm:.3} mm; lower `--min-detail` to keep them"
            ),
            Self::PrepHoleFilled { count, largest_mm } => write!(
                f,
                "{count} hole(s) narrower than the minimum detail were filled, the widest {largest_mm:.3} mm; lower `--min-detail` to keep them"
            ),
            Self::PrepSmoothSkipped { count } => write!(
                f,
                "{count} piece(s) were left unsmoothed because smoothing would have made outlines cross"
            ),
            Self::PrepSmoothExceedsDetail {
                smooth_pct,
                min_detail_pct,
            } => write!(
                f,
                "`--smooth` {smooth_pct} is above half of `--min-detail` {min_detail_pct}; smoothing that large could remove what the minimum detail keeps"
            ),
            Self::FeatureBelowSize {
                count,
                smallest_mm,
                threshold_mm,
                height_mm,
            } => write!(
                f,
                "{count} piece(s) or hole(s) are narrower than {threshold_mm:.3} mm at their widest, 0.2% of the design's {height_mm:.1} mm height; the smallest is {smallest_mm:.3} mm. Specks that small are not worth carving{IMAGE_PREP_FIXES}"
            ),
            Self::Image16Bit => f.write_str(
                "the picture has 16 bits per sample; each was rounded down to 8 bits (its high byte)",
            ),
            Self::ImageAlphaFlattened => f.write_str(
                "the picture has transparent pixels; they were laid on white, so they carve as white",
            ),
            Self::ImageColourConverted => f.write_str(
                "the picture is in colour; it was converted to grayscale by luminance (0.299 R + 0.587 G + 0.114 B)",
            ),
            Self::MeshFacesSkipped { count, first_line } => write!(
                f,
                "{count} face(s) of the OBJ were left out, the first on line {first_line}: each has fewer than three corners or names a vertex that is not there"
            ),
            Self::MeshTooManyBodies { bodies, limit } => write!(
                f,
                "the mesh has {bodies} separate pieces, more than the {limit} a file is split into, so it was added as one model"
            ),
            Self::MeshExtensionIgnored { namespace } => write!(
                f,
                "the 3MF uses the {}, which is not read; the plain mesh was read",
                model::extension_name(namespace)
            ),
            Self::MeshMaterialsIgnored => {
                f.write_str("the 3MF has materials or colours, which are not read")
            }
            Self::MeshBuildItemEmpty { item } => write!(
                f,
                "build item {item} of the 3MF has no mesh to cut (it is empty, or supports alone) and was left out"
            ),
            Self::HeightsNoData { cells } => write!(
                f,
                "{cells} cell(s) of the TIFF have no data (the file's no-data value, or not a number); they were read as the lowest height"
            ),
            Self::UnfilledShapes { count, first } => write!(
                f,
                "{count} shape(s) with no fill or hidden, the first `{first}`, are not height regions and were left out"
            ),
            Self::ContourOffPage { path } => write!(
                f,
                "part of `{path}` lies off the page; a region is clipped to the page, so that part was left out"
            ),
        }
    }
}

#[cfg(test)]
mod warning {
    use super::*;

    /// Every variant, the existing ones included, has a stable code
    /// (functional 49g).
    #[test]
    fn existing_import_warnings_have_codes() {
        let cases = [
            (
                ImportWarning::TextIgnored { count: 1 },
                "svg_object_not_convertible",
            ),
            (
                ImportWarning::ImagesIgnored { count: 1 },
                "svg_object_not_convertible",
            ),
            (
                ImportWarning::ClipPathIgnored { group: "g".into() },
                "svg_object_not_convertible",
            ),
            (
                ImportWarning::MaskIgnored { group: "g".into() },
                "svg_object_not_convertible",
            ),
            (
                ImportWarning::PaintServerIgnored { path: "p".into() },
                "svg_paint_server_ignored",
            ),
            (
                ImportWarning::ZeroAreaDropped {
                    path: "p".into(),
                    subpath: 0,
                },
                "svg_zero_area_dropped",
            ),
            (
                ImportWarning::EmptyPath { path: "p".into() },
                "svg_empty_path",
            ),
            (
                ImportWarning::PhysicalSizeWithoutViewBox {
                    units: RootUnits::Millimetres,
                },
                "svg_physical_size_without_view_box",
            ),
            (
                ImportWarning::DxfEntitiesSkipped {
                    counts: std::collections::BTreeMap::new(),
                },
                "dxf_entities_skipped",
            ),
            (
                ImportWarning::DxfInsertTooDeep { block: "b".into() },
                "dxf_insert_too_deep",
            ),
            (
                ImportWarning::DxfBlockMissing { block: "b".into() },
                "dxf_block_missing",
            ),
            (
                ImportWarning::DxfBlocksMissingUnnamed { count: 2 },
                "dxf_block_missing",
            ),
            (
                ImportWarning::DxfInsertsTooDeepUnnamed { count: 2 },
                "dxf_insert_too_deep",
            ),
            (
                ImportWarning::DxfCodePageUnsupported {
                    code_page: "ANSI_932".into(),
                },
                "dxf_code_page_unsupported",
            ),
            (
                ImportWarning::DxfHatchUnreadable {
                    hatch: "2F".into(),
                    layer: "0".into(),
                    problem: HatchProblem::Open { boundary: 1 },
                },
                "dxf_hatch_unreadable",
            ),
            (
                ImportWarning::DxfHatchBoundaryDuplicate { count: 1 },
                "dxf_hatch_boundary_duplicate",
            ),
            (
                ImportWarning::DxfOpenPathNotConvertible {
                    count: 1,
                    first: "cut".into(),
                },
                "dxf_open_path_not_convertible",
            ),
            (
                ImportWarning::PrepStrokeFailed { path: "p".into() },
                "prep_stroke_failed",
            ),
            (
                ImportWarning::PrepRegionsSuggested {
                    median_width_mm: 1.0,
                    height_mm: 60.0,
                },
                "prep_regions_suggested",
            ),
            (
                ImportWarning::PrepRegionsOpenInk { count: 1 },
                "prep_regions_open_ink",
            ),
            (
                ImportWarning::PrepBackgroundShape {
                    path: "p".into(),
                    covers: 1.0,
                },
                "prep_background_shape",
            ),
            (
                ImportWarning::PrepSpeckDropped {
                    count: 1,
                    largest_mm: 0.1,
                    threshold_mm: 0.2,
                },
                "prep_speck_dropped",
            ),
            (
                ImportWarning::PrepHoleFilled {
                    count: 1,
                    largest_mm: 0.1,
                },
                "prep_hole_filled",
            ),
            (
                ImportWarning::PrepSmoothSkipped { count: 1 },
                "prep_smooth_skipped",
            ),
            (
                ImportWarning::PrepSmoothExceedsDetail {
                    smooth_pct: 0.2,
                    min_detail_pct: 0.2,
                },
                "prep_smooth_exceeds_detail",
            ),
            (ImportWarning::Image16Bit, "image_16_bit"),
            (ImportWarning::ImageAlphaFlattened, "image_alpha_flattened"),
            (
                ImportWarning::ImageColourConverted,
                "image_colour_converted",
            ),
        ];
        for (warning, code) in cases {
            assert_eq!(warning.code(), code, "{warning}");
        }
    }

    /// The fixes the existing messages gained.
    #[test]
    fn existing_messages_name_their_fix() {
        let text = ImportWarning::TextIgnored { count: 2 }.to_string();
        assert!(text.contains("convert text to paths in your drawing program"));
        let image = ImportWarning::ImagesIgnored { count: 1 }.to_string();
        assert!(image.contains("trace images in Inkscape first"));
        let clip = ImportWarning::ClipPathIgnored { group: "g".into() }.to_string();
        assert!(clip.contains("expand clips and masks"));
        let mask = ImportWarning::MaskIgnored { group: "g".into() }.to_string();
        assert!(mask.contains("expand clips and masks"));
    }
}
