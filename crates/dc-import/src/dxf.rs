// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/import/dxf.ts

//! DXF import: each shape in model space becomes one feature definition
//! with one instance, named after its layer (`docs/specs/phase-2/design.md`,
//! "Algorithms → DXF import (dc-import::dxf)").
//!
//! The file is read by DreamCarve's own group-code reader (`groups`, then
//! `document`), ASCII and binary, as upstream parses it itself; every
//! group code read is cited from Autodesk's published DXF Reference. The
//! `$INSUNITS` table, the entity set, bulge arcs, the INSERT transform and
//! its skip rules, stitching with closing, and the dedupe follow
//! PureCutCNC. Changed from upstream: DXF is already Y-up, so there is no Y
//! flip and no arc-direction flip (ADR-0001); `ELLIPSE` is read; the
//! extrusion direction and MINSERT arrays are applied; the join tolerance
//! defaults to 0.01 mm instead of 0.5 mm; every skipped entity is counted
//! in a warning instead of dropped silently; arcs stay arcs (bulges)
//! instead of being sampled; and text before R2007 is read in the code
//! page `$DWGCODEPAGE` names (`code_page`, #209).

mod code_page;
mod document;
mod entities;
mod groups;
mod hatch;
mod spline;
mod stitch;

pub use hatch::{MAX_HATCH_BOUNDARIES, MAX_HATCH_EDGES};

use std::collections::BTreeMap;

use crate::{ImportError, ImportWarning, round};
use dc_geometry::{EPS_MM, FLATTEN_TOLERANCE_DEFAULT_MM, Rect, Transform};
use dc_project::{DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, Units};

use crate::svg::{MAX_IMPORT_VERTICES, MIN_FLATTEN_TOLERANCE_MM};
use code_page::CodePage;
use entities::{Shape, Walker};

/// Why bytes are not a readable DXF file: a group that cannot be framed or
/// whose value does not fit its code's type (DXF Reference, "Group Code
/// Value Types"). Lines count from 1; binary offsets from the file's first
/// byte.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DxfReadError {
    /// An ASCII group code line that is not an integer.
    #[error("line {line}: `{text}` is not a group code")]
    BadCode {
        /// The line of the code.
        line: usize,
        /// What the line holds.
        text: String,
    },
    /// An ASCII value that does not parse as its code's type.
    #[error("line {line}: group code {code} needs a {expected}, not `{text}`")]
    BadValue {
        /// The line of the value.
        line: usize,
        /// The group code.
        code: i32,
        /// The type the code's value has.
        expected: &'static str,
        /// What the line holds.
        text: String,
    },
    /// The file ends after a group code, before its value.
    #[error("line {line}: group code {code} has no value; the file ends early")]
    MissingValue {
        /// The line of the code.
        line: usize,
        /// The group code.
        code: i32,
    },
    /// A binary file ends inside a group.
    #[error("binary DXF ends inside the group at byte {offset}")]
    TruncatedBinary {
        /// Where the cut-off value starts.
        offset: usize,
    },
    /// A binary group code the reference does not define, so its value's
    /// length is unknown.
    #[error("binary DXF has group code {code} at byte {offset}, which DXF does not define")]
    UnknownBinaryCode {
        /// The group code.
        code: i32,
        /// Where the code starts.
        offset: usize,
    },
}

/// Why a HATCH's boundary could not be read, so the hatch was skipped
/// ([`ImportWarning::DxfHatchUnreadable`]). Boundaries count from 1, in
/// the order the hatch lists them.
#[derive(Debug, Clone, PartialEq)]
pub enum HatchProblem {
    /// The hatch has no boundary path that encloses an area.
    NoBoundary,
    /// Boundary data is cut short or out of order: the group `code` was
    /// expected and is missing or not a number. Boundary 0 is the hatch's
    /// boundary count.
    Malformed {
        /// The boundary being read.
        boundary: usize,
        /// The group code expected.
        code: i32,
    },
    /// An edge's type (group 72) is not 1 to 4 (line, circular arc,
    /// elliptic arc, spline).
    UnknownEdge {
        /// The boundary.
        boundary: usize,
        /// The type the file gives.
        edge_type: i64,
    },
    /// The boundary's edges do not meet end to end in a closed loop.
    Open {
        /// The boundary.
        boundary: usize,
    },
    /// The boundary crosses itself.
    SelfIntersecting {
        /// The boundary.
        boundary: usize,
        /// X of the first crossing, mm, Y-up.
        x_mm: f64,
        /// Y of the first crossing, mm, Y-up.
        y_mm: f64,
    },
    /// Two boundaries cross, so they make no region by even-odd.
    BoundariesCross {
        /// The earlier boundary.
        first: usize,
        /// The later boundary.
        second: usize,
    },
}

impl std::fmt::Display for HatchProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBoundary => f.write_str("it has no boundary that encloses an area"),
            Self::Malformed { boundary: 0, code } => {
                write!(f, "its boundary count (group {code}) is missing or wrong")
            }
            Self::Malformed { boundary, code } => write!(
                f,
                "boundary {boundary} is cut short: group code {code} is missing or wrong"
            ),
            Self::UnknownEdge {
                boundary,
                edge_type,
            } => write!(
                f,
                "boundary {boundary} has an edge of type {edge_type}, which DXF does not define"
            ),
            Self::Open { boundary } => write!(f, "boundary {boundary} is not closed"),
            Self::SelfIntersecting {
                boundary,
                x_mm,
                y_mm,
            } => write!(
                f,
                "boundary {boundary} crosses itself near ({x_mm:.2}, {y_mm:.2}) mm"
            ),
            Self::BoundariesCross { first, second } => {
                write!(f, "boundaries {first} and {second} cross")
            }
        }
    }
}

/// Default distance within which the ends of two open segments on one
/// layer are joined, mm. CAD programs write touching ends exactly; this
/// covers their float rounding and nothing a cutter could resolve.
pub const JOIN_TOLERANCE_DEFAULT_MM: f64 = 0.01;

/// How many levels of INSERT within INSERT are expanded. Deeper nesting is
/// skipped with [`ImportWarning::DxfInsertTooDeep`]; it is almost always a
/// block that inserts itself.
pub const MAX_INSERT_DEPTH: usize = 12;

/// How many distinct blocks [`ImportWarning::DxfBlockMissing`] names, and
/// how many [`ImportWarning::DxfInsertTooDeep`] does. The blocks past it
/// are counted in one warning each
/// ([`ImportWarning::DxfBlocksMissingUnnamed`],
/// [`ImportWarning::DxfInsertsTooDeepUnnamed`]): a drawing can name as
/// many blocks as it has lines, and a report that long helps nobody.
pub const MAX_BLOCKS_NAMED: usize = 20;

/// The drawing units a DXF declares in `$INSUNITS`, among those DreamCarve
/// scales from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DxfUnits {
    /// `$INSUNITS` 1.
    Inches,
    /// `$INSUNITS` 2.
    Feet,
    /// `$INSUNITS` 3.
    Miles,
    /// `$INSUNITS` 4.
    Millimetres,
    /// `$INSUNITS` 5.
    Centimetres,
    /// `$INSUNITS` 6.
    Metres,
}

impl DxfUnits {
    /// Millimetres per drawing unit.
    #[must_use]
    pub const fn mm_per_unit(self) -> f64 {
        match self {
            Self::Inches => 25.4,
            Self::Feet => 25.4 * 12.0,
            Self::Miles => 25.4 * 12.0 * 5280.0,
            Self::Millimetres => 1.0,
            Self::Centimetres => 10.0,
            Self::Metres => 1000.0,
        }
    }

    /// The display units a project made from a drawing in these units
    /// takes when none are chosen: inches for the imperial units, and
    /// millimetres for the metric ones. A drawing made in inches is
    /// measured in inches, and its thickness and depths are typed so.
    #[must_use]
    pub const fn display_units(self) -> dc_project::Units {
        match self {
            Self::Inches | Self::Feet | Self::Miles => dc_project::Units::Inch,
            Self::Millimetres | Self::Centimetres | Self::Metres => dc_project::Units::Mm,
        }
    }
}

impl std::fmt::Display for DxfUnits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Inches => "inch",
            Self::Feet => "foot",
            Self::Miles => "mile",
            Self::Millimetres => "mm",
            Self::Centimetres => "cm",
            Self::Metres => "m",
        })
    }
}

/// Parameters of a DXF import.
#[derive(Debug, Clone, PartialEq)]
pub struct DxfImportOptions {
    /// The drawing's units, overriding `$INSUNITS`. Required when the file
    /// declares none; `None` reads the file's.
    pub units: Option<Units>,
    /// Open segments on one layer whose ends lie within this distance are
    /// joined, and a chain whose ends meet within it is closed, mm. Zero
    /// joins only ends that coincide.
    pub join_tolerance_mm: f64,
    /// Only shapes on these layers are imported; `None` imports every
    /// layer. Layer `0` matches `"0"`.
    pub layers: Option<Vec<String>>,
    /// Furthest a flattened SPLINE or ELLIPSE may stray from the curve, mm.
    /// At least [`MIN_FLATTEN_TOLERANCE_MM`].
    pub flatten_tolerance_mm: f64,
    /// Most vertices the whole import may produce before it fails with
    /// [`ImportError::TooManyVertices`].
    pub max_vertices: usize,
}

impl DxfImportOptions {
    /// Options that read the file's units, join within
    /// [`JOIN_TOLERANCE_DEFAULT_MM`], import every layer, and flatten at
    /// [`FLATTEN_TOLERANCE_DEFAULT_MM`] under [`MAX_IMPORT_VERTICES`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            units: None,
            join_tolerance_mm: JOIN_TOLERANCE_DEFAULT_MM,
            layers: None,
            flatten_tolerance_mm: FLATTEN_TOLERANCE_DEFAULT_MM,
            max_vertices: MAX_IMPORT_VERTICES,
        }
    }
}

impl Default for DxfImportOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// The result of a DXF import, in millimetres, Y-up, with the DXF origin
/// as the origin.
#[derive(Debug, Clone, PartialEq)]
pub struct DxfImport {
    /// One definition per shape, in document order of the shape's first
    /// entity. Ids are `d1`, `d2`, ...; names are the layer name, or
    /// `<layer>-N` (N from 1, in document order) when a layer holds several
    /// shapes.
    pub definitions: Vec<FeatureDefinition>,
    /// One instance per definition, same order. Ids are `i1`, `i2`, ...;
    /// identity transform, `z_top_mm` and `z_bottom_mm` unset (`None`).
    pub instances: Vec<FeatureInstance>,
    /// Bounds of all imported polylines, mm; `None` when nothing imported.
    pub bounds: Option<Rect>,
    /// The units `$INSUNITS` declared, when DreamCarve knows them; `None`
    /// when absent or unsupported (then `options.units` was used).
    pub units: Option<DxfUnits>,
    /// Millimetres per drawing unit, as applied.
    pub mm_per_unit: f64,
    /// Every model-space layer that holds a shape or an entity DreamCarve
    /// does not read, in name order, whatever `options.layers` kept: the
    /// list a caller offers to choose layers from (phase 4, capability 55).
    pub layers: Vec<DxfLayer>,
}

/// One layer of a DXF and what importing it would bring in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DxfLayer {
    /// The layer's name; `0` for the default layer.
    pub name: String,
    /// Closed shapes on it, once stitched and deduped.
    pub closed: usize,
    /// Open shapes on it, once stitched and deduped.
    pub open: usize,
    /// Entities on it DreamCarve does not read, per type name, as
    /// [`ImportWarning::DxfEntitiesSkipped`] counts them.
    pub skipped: BTreeMap<String, usize>,
}

/// Imports the DXF document in `bytes`.
///
/// Reads `LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`, `POLYLINE` (with bulges,
/// kept as arcs), `SPLINE` and `ELLIPSE` (flattened to
/// `options.flatten_tolerance_mm`), and `INSERT` (expanded with its
/// transform, up to [`MAX_INSERT_DEPTH`] deep) from model space. Shapes are
/// scaled to millimetres by `$INSUNITS` or `options.units`. Open segments
/// on one layer are stitched within `options.join_tolerance_mm`, identical
/// shapes on one layer deduped, and every other entity type counted in
/// [`ImportWarning::DxfEntitiesSkipped`]. Layer names are UTF-8, or before
/// R2007 in the code page `$DWGCODEPAGE` names; one without a table is
/// read as Windows-1252 with [`ImportWarning::DxfCodePageUnsupported`].
///
/// # Errors
///
/// [`ImportError`] when the bytes are not a readable DXF, the units are
/// unknown and not overridden, a coordinate is not finite or beyond
/// [`dc_geometry::MAX_COORDINATE_MM`], an option is out of range, or the
/// drawing is past a work limit: the vertex limit, the block-insert limit
/// ([`ImportError::TooMuchWork`]), or the comparisons joining and deduping
/// may make ([`ImportError::DxfJoinTooMuchWork`]).
pub fn import_dxf(
    bytes: &[u8],
    options: &DxfImportOptions,
) -> Result<(DxfImport, Vec<ImportWarning>), ImportError> {
    import_within(bytes, options, &mut Work::new())
}

/// The work one import did, kept whether it succeeds or is refused. The
/// tests bound an import by it, where a clock would only say how fast the
/// machine was that day (review 1.11).
#[derive(Debug)]
struct Work {
    /// The comparisons of the dedupe and the stitch, and their limit.
    joins: stitch::JoinBudget,
    /// Block entities placed by INSERT and MINSERT expansion.
    #[cfg_attr(not(test), allow(dead_code, reason = "read by the tests"))]
    placements: usize,
    /// Vertices taken from the vertex limit: those made, and every count
    /// a file declares, taken before the items it counts are read.
    #[cfg_attr(not(test), allow(dead_code, reason = "read by the tests"))]
    vertices: usize,
}

impl Work {
    fn new() -> Self {
        Self {
            joins: stitch::JoinBudget::new(),
            placements: 0,
            vertices: 0,
        }
    }
}

/// [`import_dxf`], which records in `work` what it did.
fn import_within(
    bytes: &[u8],
    options: &DxfImportOptions,
    work: &mut Work,
) -> Result<(DxfImport, Vec<ImportWarning>), ImportError> {
    let tolerance_mm = options.flatten_tolerance_mm;
    if !(tolerance_mm.is_finite() && tolerance_mm >= MIN_FLATTEN_TOLERANCE_MM) {
        return Err(ImportError::InvalidTolerance { tolerance_mm });
    }
    let join_mm = options.join_tolerance_mm;
    if !(join_mm.is_finite() && join_mm >= 0.0) {
        return Err(ImportError::InvalidJoinTolerance {
            tolerance_mm: join_mm,
        });
    }

    let (document, mut warnings) = read_document(bytes)?;

    let declared = document.insunits.and_then(DxfUnits::from_insunits);
    let mm_per_unit = match (options.units, declared) {
        (Some(Units::Mm), _) => 1.0,
        (Some(Units::Inch), _) => 25.4,
        (None, Some(units)) => units.mm_per_unit(),
        (None, None) => {
            return Err(ImportError::UnitsUnknown {
                declared: insunits_name(document.insunits.unwrap_or(0)),
            });
        }
    };

    // No Y flip: DXF is Y-up (ADR-0001). The scale is the whole transform.
    let scale = Transform::scale(mm_per_unit, mm_per_unit);
    let mut walker = Walker::new(
        &document.blocks,
        tolerance_mm,
        join_mm,
        options.max_vertices,
    );
    let walked = document
        .entities
        .iter()
        .filter(|entity| !entity.in_paper_space())
        .try_for_each(|entity| walker.walk(entity, scale, None, 0));
    work.placements = walker.placements();
    work.vertices = walker.vertices();
    walked?;

    let skipped = walker.skipped;
    let skipped_per_layer = walker.skipped_per_layer;
    if !skipped.is_empty() {
        warnings.push(ImportWarning::DxfEntitiesSkipped { counts: skipped });
    }
    for block in walker.too_deep.named() {
        warnings.push(ImportWarning::DxfInsertTooDeep {
            block: block.clone(),
        });
    }
    match walker.too_deep.unnamed() {
        0 => {}
        count => warnings.push(ImportWarning::DxfInsertsTooDeepUnnamed { count }),
    }
    for block in walker.missing.named() {
        warnings.push(ImportWarning::DxfBlockMissing {
            block: block.clone(),
        });
    }
    match walker.missing.unnamed() {
        0 => {}
        count => warnings.push(ImportWarning::DxfBlocksMissingUnnamed { count }),
    }
    for hatch in walker.unreadable {
        warnings.push(ImportWarning::DxfHatchUnreadable {
            hatch: hatch.handle,
            layer: hatch.layer,
            problem: hatch.problem,
        });
    }

    // Every layer is stitched, so the layer list counts what each would
    // import; the filter applies after. Dedupe and stitching never cross
    // layers and keep each layer's order, so this keeps the same shapes,
    // in the same order, as filtering first.
    let kept = |layer: &str| {
        options
            .layers
            .as_ref()
            .is_none_or(|layers| layers.iter().any(|l| l == layer))
    };
    let joins = &mut work.joins;
    let shapes = stitch::stitch(stitch::dedupe(walker.shapes, joins)?, join_mm, joins)?;
    // Rounded once stitching has decided closure (#389). A chain that
    // closed on itself can enclose nothing (collinear lines), and rounding
    // can leave a shape too few points.
    let rounded_or_none = |p: &dc_geometry::Polyline| {
        round::round_polyline(p)
            .filter(|p| !(p.is_closed() && p.signed_area_mm2().abs() <= EPS_MM * EPS_MM))
    };
    let shapes: Vec<Shape> = shapes
        .into_iter()
        .filter_map(|s| {
            let rounded = rounded_or_none(&s.polyline);
            if rounded.is_none() && s.polyline.is_closed() && kept(&s.layer) {
                warnings.push(ImportWarning::ZeroAreaDropped {
                    path: s.layer.clone(),
                    subpath: 0,
                });
            }
            let inner = s.inner.iter().filter_map(rounded_or_none).collect();
            rounded.map(|polyline| Shape {
                polyline,
                inner,
                ..s
            })
        })
        .collect();
    // A HATCH loop that repeats a shape drawn on its own gives way to it:
    // first on its own layer, so the layer list counts what each layer
    // imports alone, then across the layers kept.
    let duplicate_mm = join_mm.max(EPS_MM);
    let mut budget = stitch::MatchBudget::new();
    let (shapes, removed) = stitch::drop_hatch_duplicates(shapes, duplicate_mm, true, &mut budget);
    let layers = layer_list(&shapes, skipped_per_layer);
    let shapes: Vec<Shape> = shapes.into_iter().filter(|s| kept(&s.layer)).collect();
    let (shapes, removed_across) =
        stitch::drop_hatch_duplicates(shapes, duplicate_mm, false, &mut budget);
    let duplicates = removed.iter().filter(|layer| kept(layer)).count() + removed_across.len();
    if duplicates > 0 {
        warnings.push(ImportWarning::DxfHatchBoundaryDuplicate { count: duplicates });
    }

    // Names: the layer, numbered when the layer holds several shapes.
    let mut per_layer: BTreeMap<&str, usize> = BTreeMap::new();
    for shape in &shapes {
        *per_layer.entry(shape.layer.as_str()).or_insert(0) += 1;
    }
    let mut numbered: BTreeMap<&str, usize> = BTreeMap::new();
    let mut definitions = Vec::with_capacity(shapes.len());
    let mut instances = Vec::with_capacity(shapes.len());
    let mut bounds: Option<Rect> = None;
    for shape in &shapes {
        let name = if per_layer.get(shape.layer.as_str()).copied().unwrap_or(0) > 1 {
            let k = numbered.entry(shape.layer.as_str()).or_insert(0);
            *k += 1;
            format!("{}-{k}", shape.layer)
        } else {
            shape.layer.clone()
        };
        for b in shape.loops().filter_map(dc_geometry::Polyline::bounds) {
            bounds = Some(match bounds {
                Some(acc) => acc.including(b.min).including(b.max),
                None => b,
            });
        }
        let n = definitions.len() + 1;
        let definition = DefinitionId::new(format!("d{n}"));
        instances.push(FeatureInstance {
            id: InstanceId::new(format!("i{n}")),
            definition: definition.clone(),
            transform: Transform::IDENTITY,
            name: name.clone(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
        definitions.push(FeatureDefinition {
            id: definition,
            name,
            shape: None,
            profiles: shape.loops().cloned().collect(),
            model: None,
        });
    }

    Ok((
        DxfImport {
            definitions,
            instances,
            bounds,
            units: declared,
            mm_per_unit,
            layers,
        },
        warnings,
    ))
}

/// The layers of `shapes` (every layer's, stitched) and of the skipped
/// entities, in name order.
fn layer_list(
    shapes: &[Shape],
    skipped_per_layer: BTreeMap<String, BTreeMap<String, usize>>,
) -> Vec<DxfLayer> {
    let mut layers: BTreeMap<String, DxfLayer> = skipped_per_layer
        .into_iter()
        .map(|(name, skipped)| {
            let layer = DxfLayer {
                name: name.clone(),
                closed: 0,
                open: 0,
                skipped,
            };
            (name, layer)
        })
        .collect();
    for shape in shapes {
        let layer = layers
            .entry(shape.layer.clone())
            .or_insert_with(|| DxfLayer {
                name: shape.layer.clone(),
                closed: 0,
                open: 0,
                skipped: BTreeMap::new(),
            });
        if shape.polyline.is_closed() {
            layer.closed += 1;
        } else {
            layer.open += 1;
        }
    }
    layers.into_values().collect()
}

/// The document in `bytes`, its text read as UTF-8, else, before R2007,
/// in the code page `$DWGCODEPAGE` names (#209). The header is read in a
/// first pass, with Windows-1252; the file is read again only when some
/// text was not UTF-8 and the header names another code page. A code page
/// without a table is warned about only then, so a file whose text is all
/// ASCII gets no warning.
fn read_document(bytes: &[u8]) -> Result<(document::Document, Vec<ImportWarning>), ImportError> {
    let first = groups::read(bytes, CodePage::WINDOWS_1252)?;
    let document = document::read(&first.groups);
    if !first.not_utf8 || document.text_is_utf8() {
        return Ok((document, Vec::new()));
    }
    let Some(name) = document.dwgcodepage.clone() else {
        return Ok((document, Vec::new()));
    };
    match CodePage::from_dwgcodepage(&name) {
        Some(CodePage::WINDOWS_1252) => Ok((document, Vec::new())),
        Some(code_page) => {
            let groups = groups::read(bytes, code_page)?;
            Ok((document::read(&groups.groups), Vec::new()))
        }
        None => Ok((
            document,
            vec![ImportWarning::DxfCodePageUnsupported { code_page: name }],
        )),
    }
}

impl DxfUnits {
    /// The `$INSUNITS` value as units DreamCarve scales from; `None` for 0
    /// (unitless) and every unit outside the six.
    const fn from_insunits(code: i64) -> Option<Self> {
        match code {
            1 => Some(Self::Inches),
            2 => Some(Self::Feet),
            3 => Some(Self::Miles),
            4 => Some(Self::Millimetres),
            5 => Some(Self::Centimetres),
            6 => Some(Self::Metres),
            _ => None,
        }
    }
}

/// The name of an `$INSUNITS` value DreamCarve does not scale from, for
/// [`ImportError::UnitsUnknown`] (DXF Reference, "HEADER Section Group
/// Codes", `$INSUNITS`).
fn insunits_name(code: i64) -> String {
    let name = match code {
        0 => "unitless",
        7 => "kilometres",
        8 => "microinches",
        9 => "mils",
        10 => "yards",
        11 => "angstroms",
        12 => "nanometres",
        13 => "microns",
        14 => "decimetres",
        15 => "decametres",
        16 => "hectometres",
        17 => "gigametres",
        18 => "astronomical units",
        19 => "light years",
        20 => "parsecs",
        21 => "US survey feet",
        22 => "US survey inches",
        23 => "US survey yards",
        24 => "US survey miles",
        other => return format!("{other}, which DXF does not define"),
    };
    name.to_owned()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        reason = "tests"
    )]

    use super::*;
    use crate::{SvgImportOptions, import_svg};
    use dc_geometry::{
        MAX_COORDINATE_MM, Point, Polyline, Segment, Transform, Vec2, assert_approx_eq,
    };
    use dc_project::{DefinitionId, InstanceId};
    use std::collections::BTreeMap;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    /// Coordinates in the fixtures are short decimals; this covers the
    /// rounding of a transform or a unit conversion.
    const TOL_MM: f64 = 1e-6;

    macro_rules! fixture {
        ($name:literal) => {
            include_bytes!(concat!("../../../tests/fixtures/dxf/", $name))
        };
    }

    fn import(bytes: &[u8]) -> (DxfImport, Vec<ImportWarning>) {
        import_dxf(bytes, &DxfImportOptions::new()).expect("import succeeds")
    }

    fn import_with(bytes: &[u8], options: DxfImportOptions) -> (DxfImport, Vec<ImportWarning>) {
        import_dxf(bytes, &options).expect("import succeeds")
    }

    fn names(result: &DxfImport) -> Vec<&str> {
        result.definitions.iter().map(|d| d.name.as_str()).collect()
    }

    fn def<'a>(result: &'a DxfImport, name: &str) -> &'a FeatureDefinition {
        result
            .definitions
            .iter()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("no definition named {name}; have {:?}", names(result)))
    }

    /// The one profile of the definition named `name`.
    fn only<'a>(result: &'a DxfImport, name: &str) -> &'a Polyline {
        let profiles = &def(result, name).profiles;
        assert_eq!(profiles.len(), 1, "{name} has one profile");
        &profiles[0]
    }

    fn assert_rect(r: Rect, min: (f64, f64), max: (f64, f64), tol: f64) {
        assert_approx_eq!(r.min.x, min.0, tol);
        assert_approx_eq!(r.min.y, min.1, tol);
        assert_approx_eq!(r.max.x, max.0, tol);
        assert_approx_eq!(r.max.y, max.1, tol);
    }

    fn skipped(warnings: &[ImportWarning]) -> Option<&BTreeMap<String, usize>> {
        warnings.iter().find_map(|w| match w {
            ImportWarning::DxfEntitiesSkipped { counts } => Some(counts),
            _ => None,
        })
    }

    /// Every vertex plus three interior points of every segment, following
    /// arcs; enough to catch a segment that leaves the curve it should lie on.
    fn sample(poly: &Polyline) -> Vec<Point> {
        let mut points: Vec<Point> = poly.vertices().iter().map(|v| v.point()).collect();
        for seg in poly.segments() {
            let len = seg.length_mm();
            for k in 1..4 {
                if let Some((p, _)) = seg.point_at(len * f64::from(k) / 4.0) {
                    points.push(p);
                }
            }
        }
        points
    }

    fn distance_to_segment(p: Point, seg: &Segment) -> f64 {
        match seg.arc() {
            Some(arc) => {
                let v = p - arc.centre;
                let angle = v.y.atan2(v.x);
                let from_start = if arc.sweep_rad > 0.0 {
                    (angle - arc.start_angle_rad).rem_euclid(TAU)
                } else {
                    (arc.start_angle_rad - angle).rem_euclid(TAU)
                };
                if from_start <= arc.sweep_rad.abs() {
                    (v.length() - arc.radius_mm).abs()
                } else {
                    p.distance_to(seg.start).min(p.distance_to(seg.end))
                }
            }
            None => {
                let d = seg.end - seg.start;
                let len2 = d.dot(d);
                if len2 <= 0.0 {
                    return p.distance_to(seg.start);
                }
                let t = ((p - seg.start).dot(d) / len2).clamp(0.0, 1.0);
                p.distance_to(seg.start + d * t)
            }
        }
    }

    fn distance_to_polyline(p: Point, poly: &Polyline) -> f64 {
        poly.segments()
            .map(|seg| distance_to_segment(p, &seg))
            .fold(f64::INFINITY, f64::min)
    }

    /// The furthest any sampled point of `a` lies from `b`, or of `b` from
    /// `a`: a sampled Hausdorff distance, mm.
    fn deviation_mm(a: &Polyline, b: &Polyline) -> f64 {
        let one_way = |from: &Polyline, to: &Polyline| {
            sample(from)
                .into_iter()
                .map(|p| distance_to_polyline(p, to))
                .fold(0.0, f64::max)
        };
        one_way(a, b).max(one_way(b, a))
    }

    // ── units ────────────────────────────────────────────────────────────

    #[test]
    fn insunits_mm_inch_cm_m_scale_correctly() {
        let cases: [(&[u8], DxfUnits, f64); 4] = [
            (fixture!("units_mm.dxf"), DxfUnits::Millimetres, 1.0),
            (fixture!("units_inch.dxf"), DxfUnits::Inches, 25.4),
            (fixture!("units_cm.dxf"), DxfUnits::Centimetres, 10.0),
            (fixture!("units_m.dxf"), DxfUnits::Metres, 1000.0),
        ];
        for (bytes, units, mm) in cases {
            let (result, warnings) = import(bytes);
            assert!(warnings.is_empty(), "{units}: {warnings:?}");
            assert_eq!(result.units, Some(units));
            assert_approx_eq!(result.mm_per_unit, mm, TOL_MM);
            // The fixture is one LINE from (0, 0) to (1, 0) in drawing units.
            let line = only(&result, "0");
            assert!(!line.is_closed(), "{units}: a LINE is open");
            assert_approx_eq!(line.length_mm(), mm, TOL_MM);
            assert_rect(line.bounds().unwrap(), (0.0, 0.0), (mm, 0.0), TOL_MM);
        }
    }

    #[test]
    fn missing_insunits_is_error_without_override() {
        let err = import_dxf(fixture!("no_units.dxf"), &DxfImportOptions::new()).unwrap_err();
        match err {
            ImportError::UnitsUnknown { declared } => assert_eq!(declared, "unitless"),
            other => panic!("unexpected error {other:?}"),
        }
        let (result, _) = import_with(
            fixture!("no_units.dxf"),
            DxfImportOptions {
                units: Some(Units::Mm),
                ..DxfImportOptions::new()
            },
        );
        assert_eq!(result.units, None);
        assert_approx_eq!(only(&result, "0").length_mm(), 1.0, TOL_MM);
    }

    #[test]
    fn units_override_wins() {
        let (result, _) = import_with(
            fixture!("units_mm.dxf"),
            DxfImportOptions {
                units: Some(Units::Inch),
                ..DxfImportOptions::new()
            },
        );
        assert_eq!(
            result.units,
            Some(DxfUnits::Millimetres),
            "the file's units are reported"
        );
        assert_approx_eq!(result.mm_per_unit, 25.4, TOL_MM);
        assert_approx_eq!(only(&result, "0").length_mm(), 25.4, TOL_MM);

        let (result, _) = import_with(
            fixture!("units_inch.dxf"),
            DxfImportOptions {
                units: Some(Units::Mm),
                ..DxfImportOptions::new()
            },
        );
        assert_approx_eq!(only(&result, "0").length_mm(), 1.0, TOL_MM);
    }

    // ── entities ─────────────────────────────────────────────────────────

    #[test]
    fn line_arc_circle_lwpolyline_import() {
        let (result, warnings) = import(fixture!("entities.dxf"));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(names(&result), ["line", "arc", "circle", "lwpolyline"]);

        let line = only(&result, "line");
        assert!(!line.is_closed());
        assert_eq!(line.vertices().len(), 2);
        assert!(line.segments().all(|s| s.is_line()));
        assert_rect(line.bounds().unwrap(), (0.0, 0.0), (10.0, 0.0), TOL_MM);

        let arc = only(&result, "arc");
        assert!(!arc.is_closed());
        assert_eq!(arc.vertices().len(), 2);

        let circle = only(&result, "circle");
        assert!(circle.is_closed());
        assert_eq!(circle.vertices().len(), 2);

        let poly = only(&result, "lwpolyline");
        assert!(poly.is_closed());
        assert_eq!(poly.vertices().len(), 4);
    }

    /// The ARC is centred on (10, 10) with radius 5 from 0° to 90°. It
    /// imports as one bulge segment with that centre and radius, not as
    /// sampled lines (functional spec, capability 20: "arcs stay arcs").
    #[test]
    fn arc_keeps_centre_and_radius_as_bulge() {
        let (result, _) = import(fixture!("entities.dxf"));
        let poly = only(&result, "arc");
        let seg = poly.segments().next().unwrap();
        let arc = seg.arc().expect("the segment is an arc");
        assert_approx_eq!(arc.centre.x, 10.0, TOL_MM);
        assert_approx_eq!(arc.centre.y, 10.0, TOL_MM);
        assert_approx_eq!(arc.radius_mm, 5.0, TOL_MM);
        assert_approx_eq!(arc.start_angle_rad, 0.0, TOL_MM);
        assert_approx_eq!(arc.sweep_rad, FRAC_PI_2, TOL_MM);
        assert_approx_eq!(poly.vertices()[0].bulge, (FRAC_PI_2 / 4.0).tan(), TOL_MM);
        assert_approx_eq!(seg.start.x, 15.0, TOL_MM);
        assert_approx_eq!(seg.start.y, 10.0, TOL_MM);
        assert_approx_eq!(seg.end.x, 10.0, TOL_MM);
        assert_approx_eq!(seg.end.y, 15.0, TOL_MM);
    }

    /// A CIRCLE at (30, 30) with radius 4 is the closed two-vertex bulge-1
    /// polyline at (cx ± r, cy), counter-clockwise, as `Polyline::circle`
    /// builds one.
    #[test]
    fn circle_is_two_bulge_arcs() {
        let (result, _) = import(fixture!("entities.dxf"));
        let circle = only(&result, "circle");
        assert_eq!(
            circle,
            &Polyline::circle(Point::new(30.0, 30.0), 4.0),
            "two bulge-1 vertices at (34, 30) and (26, 30)"
        );
        assert_approx_eq!(circle.signed_area_mm2(), PI * 16.0, 1e-9);
    }

    /// No Y flip (ADR-0001: DXF is Y-up like DreamCarve). A bulge of +0.5
    /// from (0, 20) to (10, 20) is a counter-clockwise arc whose middle
    /// dips below the chord, to y = 17.5; a flipped import would raise it.
    #[test]
    fn bulge_sign_is_not_flipped() {
        let (result, _) = import(fixture!("entities.dxf"));
        let poly = only(&result, "lwpolyline");
        assert_approx_eq!(poly.vertices()[0].bulge, 0.5, TOL_MM);
        let seg = poly.segments().next().unwrap();
        let arc = seg.arc().unwrap();
        assert!(arc.sweep_rad > 0.0, "counter-clockwise: {arc:?}");
        let (middle, _) = seg.point_at(seg.length_mm() / 2.0).unwrap();
        assert_approx_eq!(middle.x, 5.0, TOL_MM);
        assert_approx_eq!(middle.y, 17.5, TOL_MM);
    }

    #[test]
    fn polyline_with_vertex_entities() {
        let (result, warnings) = import(fixture!("polyline_vertex.dxf"));
        // The polyface mesh (flag 16) is skipped and counted.
        assert_eq!(names(&result), ["poly"]);
        let poly = only(&result, "poly");
        assert!(poly.is_closed());
        let bulges: Vec<f64> = poly.vertices().iter().map(|v| v.bulge).collect();
        assert_eq!(bulges.len(), 4);
        for (got, want) in bulges.iter().zip([1.0, 0.0, -0.5, 0.0]) {
            assert_approx_eq!(*got, want, TOL_MM);
        }
        assert_eq!(poly.vertices()[1].point(), Point::new(10.0, 0.0));
        let counts = skipped(&warnings).expect("the mesh is counted");
        assert_eq!(counts.get("POLYLINE (mesh)"), Some(&1));
    }

    #[test]
    fn closed_flag_closes_polyline() {
        let (closed, _) = import(fixture!("entities.dxf"));
        assert!(only(&closed, "lwpolyline").is_closed());
        let (open, _) = import(fixture!("lwpolyline_open.dxf"));
        let poly = only(&open, "lwpolyline");
        assert!(!poly.is_closed());
        assert_eq!(poly.vertices().len(), 4);
    }

    /// The cubic B-spline (knots 0 0 0 0 ½ 1 1 1 1, control points (0,0)
    /// (10,20) (20,−20) (30,20) (40,0)) is exactly two cubic Béziers: (0,0)
    /// (10,20) (15,0) (20,0) and (20,0) (25,0) (30,20) (40,0). The imported
    /// arcs lie within the tolerance of them, meeting tangent (after the
    /// maintainer's request of 2026-12-01: 91 short lines before). The
    /// rational quadratic (weights 1, √½, 1) is exactly a quarter circle
    /// of radius 10 about (50, 50); its arcs lie within the tolerance of
    /// that circle (33 lines before).
    #[test]
    fn spline_imports_as_tangent_arcs() {
        let options = DxfImportOptions::new();
        let tolerance = options.flatten_tolerance_mm;
        let (result, warnings) = import_with(fixture!("spline.dxf"), options);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(names(&result), ["spline", "rational"]);

        let spline = only(&result, "spline");
        assert!(!spline.is_closed());
        assert_tangent_arcs(spline, 48);
        let first = spline.vertices()[0].point();
        let last = spline.vertices().last().unwrap().point();
        assert_approx_eq!(first.x, 0.0, TOL_MM);
        assert_approx_eq!(first.y, 0.0, TOL_MM);
        assert_approx_eq!(last.x, 40.0, TOL_MM);
        assert_approx_eq!(last.y, 0.0, TOL_MM);
        let beziers = [
            kurbo::CubicBez::new((0.0, 0.0), (10.0, 20.0), (15.0, 0.0), (20.0, 0.0)),
            kurbo::CubicBez::new((20.0, 0.0), (25.0, 0.0), (30.0, 20.0), (40.0, 0.0)),
        ];
        for p in sample(spline) {
            let distance = beziers
                .iter()
                .map(|b| {
                    kurbo::ParamCurveNearest::nearest(b, kurbo::Point::new(p.x, p.y), 1e-9)
                        .distance_sq
                        .sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                distance <= tolerance + 1e-6,
                "{p:?} is {distance} mm from the spline"
            );
        }

        let quarter = only(&result, "rational");
        assert!(!quarter.is_closed());
        assert_tangent_arcs(quarter, 4);
        let centre = Point::new(50.0, 50.0);
        for p in sample(quarter) {
            let err = (p.distance_to(centre) - 10.0).abs();
            assert!(err <= tolerance + 1e-6, "{p:?} is {err} mm off the circle");
        }
        let first = quarter.vertices()[0].point();
        let last = quarter.vertices().last().unwrap().point();
        assert_approx_eq!(first.x, 60.0, TOL_MM);
        assert_approx_eq!(first.y, 50.0, TOL_MM);
        assert_approx_eq!(last.x, 50.0, TOL_MM);
        assert_approx_eq!(last.y, 60.0, TOL_MM);
    }

    /// The ELLIPSE is centred on (50, 50), major axis (20, 0), ratio 0.5: a
    /// 40 × 20 mm ellipse. The half ellipse at (100, 50) has its major axis
    /// along +Y and runs from parameter 0 to π, through the minor axis on
    /// the −X side (the minor axis is 90° counter-clockwise from the major).
    /// After the maintainer's request (2026-12-01): both are tangent arcs
    /// within the tolerance, not 128 and 64 short lines.
    #[test]
    fn ellipse_imports_as_tangent_arcs() {
        let options = DxfImportOptions::new();
        let tolerance = options.flatten_tolerance_mm;
        let (result, warnings) = import_with(fixture!("ellipse.dxf"), options);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(names(&result), ["ellipse", "half"]);

        let ellipse = only(&result, "ellipse");
        assert!(ellipse.is_closed());
        assert_tangent_arcs(ellipse, 48);
        assert_rect(
            ellipse.bounds().unwrap(),
            (30.0, 40.0),
            (70.0, 60.0),
            tolerance,
        );
        // Nearest point on the true ellipse, by a fine parametric sweep:
        // 40 000 steps on a ~97 mm perimeter leave gaps under 0.003 mm.
        let steps = 40_000;
        let on_ellipse: Vec<Point> = (0..steps)
            .map(|i| {
                let t = TAU * f64::from(i) / f64::from(steps);
                Point::new(50.0 + 20.0 * t.cos(), 50.0 + 10.0 * t.sin())
            })
            .collect();
        for p in sample(ellipse) {
            let err = on_ellipse
                .iter()
                .map(|q| p.distance_to(*q))
                .fold(f64::INFINITY, f64::min);
            assert!(
                err <= tolerance + 0.003,
                "{p:?} is {err} mm off the ellipse"
            );
        }

        let half = only(&result, "half");
        assert!(!half.is_closed());
        assert_tangent_arcs(half, 24);
        assert_rect(
            half.bounds().unwrap(),
            (95.0, 40.0),
            (100.0, 60.0),
            tolerance,
        );
        let first = half.vertices()[0].point();
        let last = half.vertices().last().unwrap().point();
        assert_approx_eq!(first.x, 100.0, TOL_MM);
        assert_approx_eq!(first.y, 60.0, TOL_MM);
        assert_approx_eq!(last.x, 100.0, TOL_MM);
        assert_approx_eq!(last.y, 40.0, TOL_MM);
    }

    /// Every side an arc, at most `most` vertices, meeting tangent at
    /// every vertex (a closed profile's start too).
    fn assert_tangent_arcs(profile: &Polyline, most: usize) {
        let count = profile.vertices().len();
        assert!(count <= most, "{count} vertices");
        assert!(
            profile.segments().all(|s| s.arc().is_some()),
            "every side an arc: {:?}",
            profile.vertices()
        );
        let path = dc_geometry::Path::from_polyline(profile);
        for node in 0..path.nodes().len() {
            assert!(!path.is_corner(node), "node {node} is a corner");
        }
    }

    /// The ellipse `centre + u·cos t + v·sin t` for `t` over `from..to`,
    /// 40,000 points: gaps under 0.003 mm on these ellipses.
    fn ellipse_points(centre: Point, u: Vec2, v: Vec2, from: f64, to: f64) -> Vec<Point> {
        (0..=40_000)
            .map(|k| {
                let t = from + (to - from) * f64::from(k) / 40_000.0;
                centre + u * t.cos() + v * t.sin()
            })
            .collect()
    }

    /// Every sample of `profile` is within `tolerance` of `curve`'s points
    /// (plus their spacing), and they within it of `profile`.
    fn assert_near(profile: &Polyline, curve: &[Point], tolerance: f64) {
        for p in sample(profile) {
            let err = curve
                .iter()
                .map(|q| p.distance_to(*q))
                .fold(f64::INFINITY, f64::min);
            assert!(err <= tolerance + 0.003, "{p:?} is {err} mm off the curve");
        }
        for q in curve.iter().step_by(40) {
            let err = dc_geometry::nearest_point(profile, *q).map_or(f64::INFINITY, |n| n.gap_mm);
            assert!(
                err <= tolerance + 1e-6,
                "the curve at {q:?} is {err} mm off"
            );
        }
    }

    /// An ELLIPSE entity on (50, 50) with major axis `major`, `ratio` and
    /// parameters `start`..`end`.
    fn ellipse_entity(major: Vec2, ratio: f64, start: f64, end: f64) -> String {
        format!(
            "0\nELLIPSE\n8\ne\n10\n50.0\n20\n50.0\n30\n0.0\n11\n{:?}\n21\n{:?}\n31\n0.0\n\
             40\n{ratio:?}\n41\n{start:?}\n42\n{end:?}\n",
            major.x, major.y
        )
    }

    /// A turned ellipse (major axis at 45°, ratio 0.4) and part of one
    /// (parameters 0.3 to 2.5) are tangent arcs within the tolerance of
    /// the true curve, 120 and 43 short lines before; the part ends where
    /// its parameters say.
    #[test]
    fn turned_and_partial_ellipses_import_as_tangent_arcs() {
        let tolerance = DxfImportOptions::new().flatten_tolerance_mm;
        let centre = Point::new(50.0, 50.0);
        let major = Vec2::new(20.0 / 2f64.sqrt(), 20.0 / 2f64.sqrt());
        let minor = Vec2::new(-major.y * 0.4, major.x * 0.4);
        let (result, warnings) =
            import(dxf_entities(&ellipse_entity(major, 0.4, 0.0, TAU)).as_bytes());
        assert!(warnings.is_empty(), "{warnings:?}");
        let turned = only(&result, "e");
        assert!(turned.is_closed());
        assert_tangent_arcs(turned, 48);
        assert_near(
            turned,
            &ellipse_points(centre, major, minor, 0.0, TAU),
            tolerance,
        );

        let major = Vec2::new(20.0, 0.0);
        let minor = Vec2::new(0.0, 10.0);
        let (result, _) = import(dxf_entities(&ellipse_entity(major, 0.5, 0.3, 2.5)).as_bytes());
        let part = only(&result, "e");
        assert!(!part.is_closed());
        assert_tangent_arcs(part, 16);
        assert_near(
            part,
            &ellipse_points(centre, major, minor, 0.3, 2.5),
            tolerance,
        );
        let first = part.vertices()[0].point();
        let last = part.vertices().last().unwrap().point();
        // Coordinates are rounded to 1e-5 mm on import.
        assert_approx_eq!(first.x, 50.0 + 20.0 * 0.3f64.cos(), 1e-5);
        assert_approx_eq!(first.y, 50.0 + 10.0 * 0.3f64.sin(), 1e-5);
        assert_approx_eq!(last.x, 50.0 + 20.0 * 2.5f64.cos(), 1e-5);
        assert_approx_eq!(last.y, 50.0 + 10.0 * 2.5f64.sin(), 1e-5);
    }

    // ── inserts ──────────────────────────────────────────────────────────

    /// Block `SQ` is a 10 mm square at the origin. Inserted at (100, 50)
    /// with scale 2 and rotation 90°, `T · R · S · T(−base)` maps (x, y) to
    /// (100 − 2y, 50 + 2x): the square spans x 80..100, y 50..70.
    #[test]
    fn insert_applies_translation_rotation_scale() {
        let (result, warnings) = import(fixture!("insert.dxf"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let part = only(&result, "part");
        assert!(part.is_closed());
        assert_eq!(part.vertices().len(), 4);
        assert_rect(part.bounds().unwrap(), (80.0, 50.0), (100.0, 70.0), TOL_MM);
        // Rotation keeps the winding: still counter-clockwise.
        assert!(part.signed_area_mm2() > 0.0);
        assert_approx_eq!(part.signed_area_mm2(), 400.0, 1e-6);
    }

    /// Block `NEST` inserts `SQ` at (5, 0); `NEST` is inserted at (0, 100)
    /// at scale 2. Both transforms apply: x 10..30, y 100..120.
    #[test]
    fn nested_insert_accumulates() {
        let (result, _) = import(fixture!("insert.dxf"));
        let nested = only(&result, "nested");
        assert!(nested.is_closed());
        assert_rect(
            nested.bounds().unwrap(),
            (10.0, 100.0),
            (30.0, 120.0),
            TOL_MM,
        );
    }

    /// Block `ARCB` is a counter-clockwise quarter circle from (10, 0) to
    /// (0, 10) about the origin, as a bulge. Inserted with X scale −1 it is
    /// mirrored: it runs from (−10, 0) to (0, 10) clockwise, so the bulge
    /// is negated and the centre stays at the origin.
    #[test]
    fn mirrored_insert_negates_bulges() {
        let (result, _) = import(fixture!("insert_mirror.dxf"));
        let mirrored = only(&result, "mirrored");
        assert_eq!(mirrored.vertices().len(), 2);
        let b = (FRAC_PI_2 / 4.0).tan();
        assert_approx_eq!(mirrored.vertices()[0].bulge, -b, TOL_MM);
        assert_approx_eq!(mirrored.vertices()[0].x, -10.0, TOL_MM);
        assert_approx_eq!(mirrored.vertices()[0].y, 0.0, TOL_MM);
        let arc = mirrored.segments().next().unwrap().arc().unwrap();
        assert!(arc.sweep_rad < 0.0, "clockwise after the mirror");
        assert_approx_eq!(arc.centre.x, 0.0, TOL_MM);
        assert_approx_eq!(arc.centre.y, 0.0, TOL_MM);
        assert_approx_eq!(arc.radius_mm, 10.0, TOL_MM);
    }

    /// Under X scale 2, Y scale 1 the quarter circle becomes a quarter
    /// ellipse, which no single bulge can hold: it is tangent arcs within
    /// the tolerance of the ellipse (x/2)² + y² = 100 (after the
    /// maintainer's request of 2026-12-01; flattened to lines before).
    #[test]
    fn non_uniform_scaled_arc_is_tangent_arcs() {
        let options = DxfImportOptions::new();
        let tolerance = options.flatten_tolerance_mm;
        let (result, _) = import_with(fixture!("insert_mirror.dxf"), options);
        let stretched = only(&result, "stretched");
        assert!(stretched.segments().any(|s| s.arc().is_some()));
        assert!(
            stretched.vertices().len() < 16,
            "{}",
            stretched.vertices().len()
        );
        assert_rect(
            stretched.bounds().unwrap(),
            (0.0, 0.0),
            (20.0, 10.0),
            tolerance,
        );
        for p in sample(stretched) {
            let err = (Vec2::new(p.x / 2.0, p.y).length() - 10.0).abs();
            // The implicit error is at most twice the distance to the curve.
            assert!(
                err <= 2.0 * tolerance + 1e-6,
                "{p:?} is {err} off the ellipse"
            );
        }
    }

    /// Block `LOOP` holds a line and an insert of itself one unit up. The
    /// expansion stops after `MAX_INSERT_DEPTH` levels with a warning
    /// naming the block, and what was expanded is kept.
    #[test]
    fn insert_depth_limit_warns() {
        let (result, warnings) = import(fixture!("insert_deep.dxf"));
        assert!(
            warnings.contains(&ImportWarning::DxfInsertTooDeep {
                block: "LOOP".into()
            }),
            "{warnings:?}"
        );
        // Levels 0 ..= MAX_INSERT_DEPTH each add a line at y = level; the
        // lines do not touch, so none stitch.
        let lines: Vec<_> = result
            .definitions
            .iter()
            .flat_map(|d| &d.profiles)
            .collect();
        assert_eq!(lines.len(), MAX_INSERT_DEPTH + 1);
        let top = lines
            .iter()
            .map(|p| p.bounds().unwrap().max.y)
            .fold(0.0, f64::max);
        assert_approx_eq!(top, MAX_INSERT_DEPTH as f64, TOL_MM);
    }

    /// An INSERT of the undefined block `name` on layer `0`.
    fn insert_of(name: &str) -> String {
        format!("0\nINSERT\n8\n0\n2\n{name}\n10\n0.0\n20\n0.0\n")
    }

    /// Review 1.12: each undefined block is warned about once, in the
    /// order first inserted, however often it is inserted; past
    /// [`MAX_BLOCKS_NAMED`] names the rest are counted in one warning, so
    /// a file of many distinct names cannot flood the report.
    #[test]
    fn missing_blocks_are_named_once_and_the_rest_counted() {
        let n = MAX_BLOCKS_NAMED + 5;
        let entities: String = (0..n)
            .chain(0..n)
            .map(|i| insert_of(&format!("GONE{i}")))
            .collect();
        let (_, warnings) = import(dxf_with_blocks(&[], &entities).as_bytes());
        let named: Vec<&str> = warnings
            .iter()
            .filter_map(|w| match w {
                ImportWarning::DxfBlockMissing { block } => Some(block.as_str()),
                _ => None,
            })
            .collect();
        let expected: Vec<String> = (0..MAX_BLOCKS_NAMED).map(|i| format!("GONE{i}")).collect();
        assert_eq!(named, expected);
        let rest: Vec<_> = warnings
            .iter()
            .filter(|w| matches!(w, ImportWarning::DxfBlocksMissingUnnamed { .. }))
            .collect();
        assert_eq!(
            rest,
            [&ImportWarning::DxfBlocksMissingUnnamed { count: 5 }],
            "{warnings:?}"
        );
        assert_eq!(
            rest[0].to_string(),
            "INSERTs of 5 more undefined blocks were skipped"
        );
    }

    /// As many missing blocks as are named get no "more" warning.
    #[test]
    fn missing_blocks_up_to_the_cap_are_all_named() {
        let entities: String = (0..MAX_BLOCKS_NAMED)
            .map(|i| insert_of(&format!("GONE{i}")))
            .collect();
        let (_, warnings) = import(dxf_with_blocks(&[], &entities).as_bytes());
        assert_eq!(warnings.len(), MAX_BLOCKS_NAMED, "{warnings:?}");
        assert!(
            warnings
                .iter()
                .all(|w| matches!(w, ImportWarning::DxfBlockMissing { .. })),
            "{warnings:?}"
        );
    }

    /// The same cap for blocks inserted too deep: each of these blocks
    /// inserts itself, so each passes the depth limit.
    #[test]
    fn too_deep_blocks_are_named_once_and_the_rest_counted() {
        let n = MAX_BLOCKS_NAMED + 3;
        let names: Vec<String> = (0..n).map(|i| format!("LOOP{i}")).collect();
        let bodies: Vec<String> = names.iter().map(|name| insert_of(name)).collect();
        let blocks: Vec<(&str, &str)> = names
            .iter()
            .zip(&bodies)
            .map(|(name, body)| (name.as_str(), body.as_str()))
            .collect();
        let entities: String = names.iter().map(|name| insert_of(name)).collect();
        let (_, warnings) = import(dxf_with_blocks(&blocks, &entities).as_bytes());
        let named = warnings
            .iter()
            .filter(|w| matches!(w, ImportWarning::DxfInsertTooDeep { .. }))
            .count();
        assert_eq!(named, MAX_BLOCKS_NAMED, "{warnings:?}");
        assert!(
            warnings.contains(&ImportWarning::DxfInsertsTooDeepUnnamed { count: 3 }),
            "{warnings:?}"
        );
    }

    /// Model- and paper-space blocks, blocks named with a leading `_`, the
    /// `AME_*`/`AVE_RENDER` solid-modeller blocks, inserts on the `ASHADE`,
    /// `HATCH` and `AME_*` layers, and blocks with no readable geometry are
    /// skipped silently, as upstream.
    #[test]
    fn system_blocks_and_layers_skipped() {
        let (result, warnings) = import(fixture!("system_blocks.dxf"));
        assert!(result.definitions.is_empty(), "{:?}", names(&result));
        assert!(result.instances.is_empty());
        assert_eq!(result.bounds, None);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    // ── spaces and skips ─────────────────────────────────────────────────

    #[test]
    fn paper_space_entities_skipped() {
        let (result, warnings) = import(fixture!("paper_space.dxf"));
        assert_eq!(names(&result), ["model"]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    /// Acceptance test 34: a file with TEXT and a DIMENSION imports its
    /// shapes and warns `dxf_entities_skipped` with `TEXT: 1, DIMENSION: 1`.
    #[test]
    fn unsupported_entities_counted_in_one_warning() {
        let (result, warnings) = import(fixture!("unsupported.dxf"));
        assert_eq!(names(&result), ["kept"]);
        let skipped_warnings: Vec<_> = warnings
            .iter()
            .filter(|w| matches!(w, ImportWarning::DxfEntitiesSkipped { .. }))
            .collect();
        assert_eq!(skipped_warnings.len(), 1, "{warnings:?}");
        let counts = skipped(&warnings).unwrap();
        let expected: BTreeMap<String, usize> = [("TEXT", 1), ("MTEXT", 1), ("DIMENSION", 1)]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        assert_eq!(counts, &expected);
        let text = skipped_warnings[0].to_string();
        assert!(text.contains("dxf_entities_skipped"), "{text}");
        assert!(
            text.contains("TEXT: 1") && text.contains("DIMENSION: 1"),
            "{text}"
        );
        assert!(
            warnings.contains(&ImportWarning::DxfBlockMissing {
                block: "MISSING".into()
            }),
            "{warnings:?}"
        );
    }

    // ── layers ───────────────────────────────────────────────────────────

    #[test]
    fn layer_names_become_shape_names() {
        let (result, _) = import(fixture!("layers.dxf"));
        assert_eq!(names(&result), ["a-1", "a-2", "b", "0"]);
        for (n, (inst, def)) in result.instances.iter().zip(&result.definitions).enumerate() {
            assert_eq!(def.id, DefinitionId::new(format!("d{}", n + 1)));
            assert_eq!(inst.id, InstanceId::new(format!("i{}", n + 1)));
            assert_eq!(inst.definition, def.id);
            assert_eq!(inst.name, def.name);
            assert_eq!(inst.transform, Transform::IDENTITY);
            assert_eq!(inst.z_top_mm, None);
            assert_eq!(inst.z_bottom_mm, None);
            assert!(inst.visible);
            assert!(!inst.locked);
        }
    }

    #[test]
    fn layer_filter_keeps_only_named_layers() {
        let filter = |layers: &[&str]| DxfImportOptions {
            layers: Some(layers.iter().map(|s| (*s).to_owned()).collect()),
            ..DxfImportOptions::new()
        };
        let (result, _) = import_with(fixture!("layers.dxf"), filter(&["a"]));
        assert_eq!(names(&result), ["a-1", "a-2"]);
        let (result, _) = import_with(fixture!("layers.dxf"), filter(&["0"]));
        assert_eq!(names(&result), ["0"]);
        let (result, _) = import_with(fixture!("layers.dxf"), filter(&["b", "0"]));
        assert_eq!(names(&result), ["b", "0"]);
        let (result, _) = import_with(fixture!("layers.dxf"), filter(&["none"]));
        assert!(result.definitions.is_empty());
        assert_eq!(result.bounds, None);
    }

    /// The layer list the app's import sheet ticks (phase 4, capability
    /// 55): every model-space layer in name order, with the closed and
    /// open shapes it imports once stitched and deduped, and what on it
    /// was not read. The list is the file's, whatever the filter keeps.
    #[test]
    fn layers_list_every_layer_whatever_the_filter() {
        let (all, _) = import(fixture!("layers.dxf"));
        let summary: Vec<(&str, usize, usize)> = all
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.closed, l.open))
            .collect();
        assert_eq!(summary, [("0", 1, 0), ("a", 0, 2), ("b", 1, 0)]);
        assert!(all.layers.iter().all(|l| l.skipped.is_empty()));
        let only_b = DxfImportOptions {
            layers: Some(vec!["b".to_owned()]),
            ..DxfImportOptions::new()
        };
        let (filtered, _) = import_with(fixture!("layers.dxf"), only_b);
        assert_eq!(names(&filtered), ["b"]);
        assert_eq!(filtered.layers, all.layers);

        // Unread entities are listed on their layer; a layer that holds
        // nothing readable is listed with no shapes.
        let (unsupported, _) = import(fixture!("unsupported.dxf"));
        let listed: Vec<String> = unsupported
            .layers
            .iter()
            .map(|l| format!("{} {} {} {:?}", l.name, l.closed, l.open, l.skipped))
            .collect();
        assert_eq!(
            listed,
            [
                r#"dims 0 0 {"DIMENSION": 1}"#,
                "kept 0 1 {}",
                r#"notes 0 0 {"MTEXT": 1, "TEXT": 1}"#,
            ]
        );

        // Stitched: the plaque's pocket is eight entities, one shape.
        let (plaque, _) = import(include_bytes!("../../../tests/fixtures/plaque.dxf"));
        let shapes: usize = plaque.layers.iter().map(|l| l.closed + l.open).sum();
        assert_eq!(shapes, plaque.definitions.len());
    }

    /// Block geometry on layer `0` belongs to the layer of the INSERT that
    /// places it, so the shapes are named `part` and `nested`, not `0`.
    #[test]
    fn block_entities_on_layer_0_inherit_insert_layer() {
        let (result, _) = import(fixture!("insert.dxf"));
        assert_eq!(names(&result), ["part", "nested"]);
    }

    // ── stitching and dedupe ─────────────────────────────────────────────

    /// Acceptance test 34: four LINE entities whose ends meet form one
    /// closed shape.
    #[test]
    fn four_lines_stitch_into_closed_shape() {
        let (result, warnings) = import(fixture!("stitch_closed.dxf"));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(names(&result), ["box"]);
        let shape = only(&result, "box");
        assert!(shape.is_closed());
        assert_eq!(shape.vertices().len(), 4);
        assert_approx_eq!(shape.signed_area_mm2().abs(), 100.0, 1e-9);
        assert_rect(shape.bounds().unwrap(), (0.0, 0.0), (10.0, 10.0), TOL_MM);
    }

    /// Acceptance test 34: lines that leave a 0.5 mm gap stay one open
    /// chain at the default 0.01 mm tolerance; a 1 mm tolerance closes it.
    #[test]
    fn gap_beyond_tolerance_stays_open() {
        let (result, _) = import(fixture!("stitch_gap.dxf"));
        assert_eq!(names(&result), ["box"]);
        let chain = only(&result, "box");
        assert!(!chain.is_closed());
        assert_eq!(chain.vertices().len(), 5);
        assert_approx_eq!(chain.length_mm(), 39.5, TOL_MM);

        let (result, _) = import_with(
            fixture!("stitch_gap.dxf"),
            DxfImportOptions {
                join_tolerance_mm: 1.0,
                ..DxfImportOptions::new()
            },
        );
        let shape = only(&result, "box");
        assert!(shape.is_closed());
        assert_eq!(shape.vertices().len(), 4);
    }

    #[test]
    fn stitching_does_not_cross_layers() {
        let (result, _) = import(fixture!("stitch_layers.dxf"));
        assert_eq!(names(&result), ["a", "b"]);
        assert!(!only(&result, "a").is_closed());
        assert!(!only(&result, "b").is_closed());
        assert_eq!(only(&result, "a").vertices().len(), 2);
    }

    /// Two LINEs along the same points in opposite directions and two
    /// equal CIRCLEs on layer `dup` import once each; the same line on
    /// another layer is a shape of its own.
    #[test]
    fn identical_shapes_are_deduped() {
        let (result, _) = import(fixture!("dedupe.dxf"));
        assert_eq!(names(&result), ["dup-1", "dup-2", "other"]);
        assert!(!only(&result, "dup-1").is_closed());
        assert!(only(&result, "dup-2").is_closed());
    }

    // ── the test part ────────────────────────────────────────────────────

    /// Acceptance test 34: `plaque.dxf` imports to the same shapes as
    /// `plaque.svg`, named alike and in the same order, within 0.01 mm;
    /// the arcs keep the centres and radii the file states; the HOLE block's
    /// instances land at their insertion points at scale 2.5.
    #[test]
    fn plaque_dxf_matches_plaque_svg_within_0_01() {
        let (from_dxf, dxf_warnings) = import(include_bytes!("../../../tests/fixtures/plaque.dxf"));
        assert!(dxf_warnings.is_empty(), "{dxf_warnings:?}");
        let (from_svg, svg_warnings) = import_svg(
            include_bytes!("../../../tests/fixtures/plaque.svg"),
            &SvgImportOptions::new(),
        )
        .unwrap();
        assert!(svg_warnings.is_empty(), "{svg_warnings:?}");

        assert_eq!(
            names(&from_dxf),
            [
                "outline", "pocket", "island", "square", "holes-1", "holes-2", "holes-3",
                "holes-4", "border", "squiggle"
            ]
        );
        let svg_names: Vec<&str> = from_svg
            .definitions
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(svg_names, names(&from_dxf));

        for (a, b) in from_dxf.definitions.iter().zip(&from_svg.definitions) {
            assert_eq!(a.profiles.len(), 1, "{}", a.name);
            assert_eq!(b.profiles.len(), 1, "{}", b.name);
            let (pa, pb) = (&a.profiles[0], &b.profiles[0]);
            assert_eq!(pa.is_closed(), pb.is_closed(), "{}", a.name);
            let deviation = deviation_mm(pa, pb);
            assert!(
                deviation <= 0.01,
                "{} differs by {deviation} mm between DXF and SVG",
                a.name
            );
        }

        // Arcs stay arcs with the stated centre and radius.
        let pocket = only(&from_dxf, "pocket");
        assert!(pocket.is_closed());
        let pocket_arcs: Vec<_> = pocket.segments().filter_map(|s| s.arc()).collect();
        assert_eq!(pocket_arcs.len(), 4, "four rounded corners");
        for arc in &pocket_arcs {
            assert_approx_eq!(arc.radius_mm, 5.0, TOL_MM);
            assert_approx_eq!(arc.sweep_rad, FRAC_PI_2, TOL_MM);
        }
        assert!(
            pocket_arcs
                .iter()
                .any(|a| a.centre.distance_to(Point::new(120.0, 47.0)) <= TOL_MM)
        );
        let island = only(&from_dxf, "island");
        assert_eq!(island, &Polyline::circle(Point::new(75.0, 67.0), 10.0));

        // The block's instances: insertion point and scale applied.
        for (name, centre) in [
            ("holes-1", Point::new(17.0, 17.0)),
            ("holes-2", Point::new(133.0, 17.0)),
            ("holes-3", Point::new(133.0, 83.0)),
            ("holes-4", Point::new(17.0, 83.0)),
        ] {
            let hole = only(&from_dxf, name);
            assert!(hole.is_closed());
            let arc = hole.segments().next().unwrap().arc().unwrap();
            assert_approx_eq!(arc.centre.x, centre.x, TOL_MM);
            assert_approx_eq!(arc.centre.y, centre.y, TOL_MM);
            assert_approx_eq!(arc.radius_mm, 2.5, TOL_MM);
        }

        assert_rect(from_dxf.bounds.unwrap(), (0.0, 0.0), (150.0, 100.0), TOL_MM);
    }

    // ── limits and errors ────────────────────────────────────────────────

    #[test]
    fn coordinate_limit_applies() {
        let err =
            import_dxf(fixture!("coordinate_limit.dxf"), &DxfImportOptions::new()).unwrap_err();
        match err {
            ImportError::CoordinateOutOfRange { path, limit_mm } => {
                assert_eq!(path, "far");
                assert_approx_eq!(limit_mm, MAX_COORDINATE_MM, 0.0);
            }
            other => panic!("unexpected error {other:?}"),
        }
        // The same line in inches reaches 177.8 m: still refused.
        let err = import_dxf(
            fixture!("coordinate_limit.dxf"),
            &DxfImportOptions {
                units: Some(Units::Inch),
                ..DxfImportOptions::new()
            },
        )
        .unwrap_err();
        assert!(
            matches!(err, ImportError::CoordinateOutOfRange { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn invalid_options_are_rejected() {
        let bytes = fixture!("units_mm.dxf");
        for tolerance_mm in [-0.1, f64::NAN, f64::INFINITY] {
            let options = DxfImportOptions {
                join_tolerance_mm: tolerance_mm,
                ..DxfImportOptions::new()
            };
            assert!(matches!(
                import_dxf(bytes, &options),
                Err(ImportError::InvalidJoinTolerance { .. })
            ));
        }
        let options = DxfImportOptions {
            flatten_tolerance_mm: 0.0,
            ..DxfImportOptions::new()
        };
        assert!(matches!(
            import_dxf(bytes, &options),
            Err(ImportError::InvalidTolerance { .. })
        ));
        assert!(matches!(
            import_dxf(
                b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nabc\n",
                &DxfImportOptions::new()
            ),
            Err(ImportError::Dxf(_))
        ));
    }

    #[test]
    fn import_is_deterministic() {
        let bytes = include_bytes!("../../../tests/fixtures/plaque.dxf");
        assert_eq!(import(bytes), import(bytes));
    }

    // ── extrusion direction (OCS) ────────────────────────────────────────

    /// The first segment's arc of the one profile on `name`.
    fn first_arc(result: &DxfImport, name: &str) -> dc_geometry::Arc {
        only(result, name)
            .segments()
            .next()
            .and_then(|s| s.arc())
            .unwrap_or_else(|| panic!("{name} starts with an arc"))
    }

    /// Under extrusion (0, 0, −1) the arbitrary axis algorithm makes the
    /// OCS X axis world −X and keeps Y: every OCS point (x, y) is world
    /// (−x, y) and counter-clockwise about the normal is clockwise seen from
    /// +Z. The CIRCLE at OCS (10, 0) is centred on (−10, 0); the ARC about
    /// OCS (20, 5), radius 5, 0°–90° runs clockwise from (−25, 5) to
    /// (−20, 10); the LWPOLYLINE's bulge +0.5 becomes −0.5.
    #[test]
    fn negative_extrusion_mirrors_x() {
        let (result, _) = import(fixture!("extrusion.dxf"));

        let circle = first_arc(&result, "circle");
        assert_approx_eq!(circle.centre.x, -10.0, TOL_MM);
        assert_approx_eq!(circle.centre.y, 0.0, TOL_MM);
        assert_approx_eq!(circle.radius_mm, 3.0, TOL_MM);
        assert!(only(&result, "circle").is_closed());
        assert!(
            only(&result, "circle").signed_area_mm2() < 0.0,
            "the mirror reverses the winding"
        );
        // The same circle with normal (0, 0, +1) is not moved.
        assert_eq!(
            only(&result, "up"),
            &Polyline::circle(Point::new(10.0, 0.0), 3.0)
        );

        let poly = only(&result, "arc");
        assert!(!poly.is_closed());
        let b = (FRAC_PI_2 / 4.0).tan();
        assert_approx_eq!(poly.vertices()[0].x, -25.0, TOL_MM);
        assert_approx_eq!(poly.vertices()[0].y, 5.0, TOL_MM);
        assert_approx_eq!(poly.vertices()[0].bulge, -b, TOL_MM);
        assert_approx_eq!(poly.vertices()[1].x, -20.0, TOL_MM);
        assert_approx_eq!(poly.vertices()[1].y, 10.0, TOL_MM);
        let arc = first_arc(&result, "arc");
        assert_approx_eq!(arc.centre.x, -20.0, TOL_MM);
        assert_approx_eq!(arc.centre.y, 5.0, TOL_MM);
        assert_approx_eq!(arc.radius_mm, 5.0, TOL_MM);
        assert_approx_eq!(arc.sweep_rad, -FRAC_PI_2, TOL_MM);

        let lw = only(&result, "lwpolyline");
        assert!(!lw.is_closed());
        let got: Vec<(f64, f64, f64)> = lw.vertices().iter().map(|v| (v.x, v.y, v.bulge)).collect();
        for (got, want) in got
            .iter()
            .zip([(0.0, 0.0, -0.5), (-10.0, 0.0, 0.0), (-10.0, 10.0, 0.0)])
        {
            assert_approx_eq!(got.0, want.0, TOL_MM);
            assert_approx_eq!(got.1, want.1, TOL_MM);
            assert_approx_eq!(got.2, want.2, TOL_MM);
        }
        assert_eq!(got.len(), 3);
        // The arc's middle, (5, −2.5) in the OCS, is mirrored with it.
        let seg = lw.segments().next().unwrap();
        let (middle, _) = seg.point_at(seg.length_mm() / 2.0).unwrap();
        assert_approx_eq!(middle.x, -5.0, TOL_MM);
        assert_approx_eq!(middle.y, -2.5, TOL_MM);

        // The block's square is placed at OCS (100, 0): world x −110..−100,
        // wound clockwise.
        let insert = only(&result, "insert");
        assert_rect(
            insert.bounds().unwrap(),
            (-110.0, 0.0),
            (-100.0, 10.0),
            TOL_MM,
        );
        assert_approx_eq!(insert.signed_area_mm2(), -100.0, 1e-6);

        // An ELLIPSE's centre and major axis are world coordinates; the
        // normal only decides the side of the minor axis (N × major). The
        // half ellipse from parameter 0 to π runs from (20, 50) to
        // (−20, 50) through (0, 40), below the major axis.
        let tolerance = DxfImportOptions::new().flatten_tolerance_mm;
        let ellipse = only(&result, "ellipse");
        assert!(!ellipse.is_closed());
        assert_rect(
            ellipse.bounds().unwrap(),
            (-20.0, 40.0),
            (20.0, 50.0),
            tolerance,
        );
        let first = ellipse.vertices()[0].point();
        assert_approx_eq!(first.x, 20.0, TOL_MM);
        assert_approx_eq!(first.y, 50.0, TOL_MM);

        assert_eq!(
            names(&result),
            ["circle", "arc", "lwpolyline", "ellipse", "insert", "up"]
        );
    }

    /// A normal other than ±Z puts the entity in a plane DreamCarve cannot
    /// project without distorting it: it is skipped and counted, by type,
    /// as not in the XY plane.
    #[test]
    fn tilted_extrusion_is_skipped_with_warning() {
        let (result, warnings) = import(fixture!("extrusion.dxf"));
        assert!(!names(&result).contains(&"tilted"), "{:?}", names(&result));
        let counts = skipped(&warnings).expect("the tilted entities are counted");
        let expected: BTreeMap<String, usize> = [
            ("ARC (not in the XY plane)", 1),
            ("CIRCLE (not in the XY plane)", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        assert_eq!(counts, &expected);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    // ── MINSERT ──────────────────────────────────────────────────────────

    /// The lower-left corner of each profile on layer `layer`, sorted.
    fn corners(result: &DxfImport, layer: &str) -> Vec<(f64, f64)> {
        let mut corners: Vec<(f64, f64)> = result
            .definitions
            .iter()
            .filter(|d| d.name == layer || d.name.starts_with(&format!("{layer}-")))
            .flat_map(|d| &d.profiles)
            .map(|p| {
                let b = p.bounds().unwrap();
                ((b.min.x * 1e6).round() / 1e6, (b.min.y * 1e6).round() / 1e6)
            })
            .collect();
        corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
        corners
    }

    /// A MINSERT (INSERT with 70 = 3 columns, 71 = 2 rows, 44 = 20 column
    /// spacing, 45 = 10 row spacing) of a unit square at (100, 100) places
    /// six squares at (100 + 20c, 100 + 10r). The spacing is in drawing
    /// units, rotated with the insert but not scaled: the second array,
    /// rotated 90° at scale 2, steps its columns along +Y by 20.
    #[test]
    fn minsert_places_every_cell() {
        let (result, warnings) = import(fixture!("minsert.dxf"));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            names(&result),
            [
                "grid-1",
                "grid-2",
                "grid-3",
                "grid-4",
                "grid-5",
                "grid-6",
                "rotated-1",
                "rotated-2"
            ]
        );
        assert_eq!(
            corners(&result, "grid"),
            [
                (100.0, 100.0),
                (100.0, 110.0),
                (120.0, 100.0),
                (120.0, 110.0),
                (140.0, 100.0),
                (140.0, 110.0)
            ]
        );
        for n in 1..=6 {
            let square = only(&result, &format!("grid-{n}"));
            assert!(square.is_closed());
            assert_approx_eq!(square.signed_area_mm2(), 1.0, 1e-9);
        }
        assert_eq!(corners(&result, "rotated"), [(-2.0, 0.0), (-2.0, 20.0)]);
        for n in 1..=2 {
            assert_approx_eq!(
                only(&result, &format!("rotated-{n}")).signed_area_mm2(),
                4.0,
                1e-9
            );
        }
    }

    // ── POLYLINE fit vertices ────────────────────────────────────────────

    /// A spline-fit POLYLINE (flag 4) carries its frame control points
    /// (VERTEX flag 16) and the fitted curve's vertices (flag 8). Only the
    /// fitted vertices are the curve AutoCAD draws; the frame is dropped.
    #[test]
    fn spline_fit_polyline_drops_frame_vertices() {
        let (result, warnings) = import(fixture!("polyline_fit.dxf"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let spline = only(&result, "spline");
        assert!(!spline.is_closed());
        let points: Vec<(f64, f64)> = spline.vertices().iter().map(|v| (v.x, v.y)).collect();
        assert_eq!(
            points,
            [
                (0.0, 0.0),
                (5.0, 7.0),
                (10.0, 9.0),
                (15.0, 7.0),
                (20.0, 0.0)
            ]
        );
        assert!(spline.segments().all(|s| s.is_line()));
    }

    /// A curve-fit POLYLINE (flag 2) keeps its own vertices and the extra
    /// vertices curve fitting added (VERTEX flag 1), with their bulges:
    /// together they are the fitted curve.
    #[test]
    fn curve_fit_polyline_keeps_every_vertex() {
        let (result, _) = import(fixture!("polyline_fit.dxf"));
        let curve = only(&result, "curve");
        let got: Vec<(f64, f64, f64)> = curve
            .vertices()
            .iter()
            .map(|v| (v.x, v.y, v.bulge))
            .collect();
        assert_eq!(got, [(0.0, 50.0, 0.2), (5.0, 53.0, 0.1), (10.0, 50.0, 0.0)]);
    }

    // ── the group-code reader ────────────────────────────────────────────

    /// What a group code's value is stored as in binary DXF, by the code
    /// ranges of the DXF reference's "Group Code Value Types" table; only
    /// the ranges the fixtures use.
    fn binary_kind(code: i32) -> char {
        match code {
            0..=9 | 100 | 102 | 105 | 300..=309 | 330..=369 | 999 | 1000..=1003 => 's',
            10..=59 | 110..=149 | 210..=239 | 1010..=1059 => 'd',
            60..=79 | 170..=179 | 270..=289 | 370..=389 | 1060..=1070 => 'h',
            90..=99 | 420..=429 | 1071 => 'i',
            290..=299 => 'b',
            310..=319 | 1004 => 'x',
            other => panic!("no binary kind for group code {other}"),
        }
    }

    /// Writes an ASCII DXF as binary DXF: the 22-byte sentinel, then each
    /// pair as a group code (2 bytes from R13 on, else 1 byte with 255
    /// escaping a 2-byte code) and its value (strings NUL-terminated,
    /// little-endian numbers, R13+ booleans as one byte, binary chunks as a
    /// length byte and the bytes).
    /// String values are copied byte for byte, so they may be in any code
    /// page.
    fn to_binary(ascii: &[u8], two_byte_codes: bool) -> Vec<u8> {
        let mut out = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
        let mut lines = ascii.split(|&b| b == b'\n').map(<[u8]>::trim_ascii);
        while let (Some(code), Some(value_bytes)) = (lines.next(), lines.next()) {
            let code: i32 = std::str::from_utf8(code).unwrap().parse().unwrap();
            let value = String::from_utf8_lossy(value_bytes);
            let code16 = u16::try_from(code).unwrap();
            if two_byte_codes {
                out.extend_from_slice(&code16.to_le_bytes());
            } else if code < 255 {
                out.push(u8::try_from(code).unwrap());
            } else {
                out.push(255);
                out.extend_from_slice(&code16.to_le_bytes());
            }
            match binary_kind(code) {
                's' => {
                    out.extend_from_slice(value_bytes);
                    out.push(0);
                }
                'd' => out.extend_from_slice(&value.parse::<f64>().unwrap().to_le_bytes()),
                'h' => out.extend_from_slice(&value.parse::<i16>().unwrap().to_le_bytes()),
                'i' => out.extend_from_slice(&value.parse::<i32>().unwrap().to_le_bytes()),
                'b' if two_byte_codes => out.push(value.parse::<u8>().unwrap()),
                'b' => out.extend_from_slice(&value.parse::<i16>().unwrap().to_le_bytes()),
                _ => {
                    let bytes: Vec<u8> = (0..value.len() / 2)
                        .map(|i| u8::from_str_radix(&value[2 * i..2 * i + 2], 16).unwrap())
                        .collect();
                    out.push(u8::try_from(bytes.len()).unwrap());
                    out.extend_from_slice(&bytes);
                }
            }
        }
        out
    }

    /// A LINE and a HATCH with an empty boundary path, an extended-data
    /// string and a binary chunk: the HATCH is seen, and since its boundary
    /// encloses nothing it is skipped with a warning that names it.
    const HATCH_DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
        0\nSECTION\n2\nENTITIES\n\
        0\nLINE\n8\nkept\n10\n0.0\n20\n0.0\n30\n0.0\n11\n10.0\n21\n0.0\n31\n0.0\n\
        0\nHATCH\n5\n2F\n330\n1F\n100\nAcDbEntity\n8\nfill\n100\nAcDbHatch\n\
        10\n0.0\n20\n0.0\n30\n0.0\n210\n0.0\n220\n0.0\n230\n1.0\n2\nSOLID\n70\n1\n71\n0\n\
        91\n1\n92\n2\n72\n0\n73\n1\n93\n0\n97\n0\n75\n0\n76\n1\n98\n0\n\
        1001\nACAD\n1000\nnote\n1004\n0A0B0C\n310\nDEADBEEF\n290\n1\n\
        0\nENDSEC\n0\nEOF\n";

    /// Issue #124: every entity type in the file is seen by the reader, so
    /// nothing is swallowed, in ASCII or in binary DXF (both code widths).
    #[test]
    fn swallowed_types_counted_in_binary_dxf() {
        let hatch = |result: &DxfImport, warnings: &[ImportWarning]| {
            assert_eq!(names(result), ["kept"]);
            assert_eq!(
                warnings,
                [ImportWarning::DxfHatchUnreadable {
                    hatch: "2F".into(),
                    layer: "fill".into(),
                    problem: HatchProblem::NoBoundary,
                }]
            );
        };
        let (result, warnings) = import(HATCH_DXF.as_bytes());
        hatch(&result, &warnings);
        for two_byte_codes in [true, false] {
            let (result, warnings) = import(&to_binary(HATCH_DXF.as_bytes(), two_byte_codes));
            hatch(&result, &warnings);
        }
    }

    /// The plaque written as binary DXF, with R13+ two-byte codes and with
    /// R12 one-byte codes, imports exactly as the ASCII file does.
    #[test]
    fn binary_dxf_imports_like_ascii() {
        let ascii = include_bytes!("../../../tests/fixtures/plaque.dxf");
        let expected = import(ascii);
        for two_byte_codes in [true, false] {
            assert_eq!(
                import(&to_binary(ascii, two_byte_codes)),
                expected,
                "two-byte codes: {two_byte_codes}"
            );
        }
    }

    /// A square LWPOLYLINE and a CIRCLE in an R2018 (`AC1032`) file, one
    /// group code or value per line, LF line endings.
    const SQUARE_AND_CIRCLE_DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n\
        9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
        0\nLWPOLYLINE\n8\nsquare\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n20.0\n20\n0.0\n\
        10\n20.0\n20\n20.0\n10\n0.0\n20\n20.0\n\
        0\nCIRCLE\n8\ncircle\n10\n40.0\n20\n10.0\n30\n0.0\n40\n5.0\n\
        0\nENDSEC\n0\nEOF\n";

    /// `text` with every line ending replaced by the one `ending` returns
    /// for line `n` (counting from 0).
    fn with_line_endings(text: &str, ending: impl Fn(usize) -> &'static str) -> Vec<u8> {
        text.lines()
            .enumerate()
            .flat_map(|(n, line)| [line, ending(n)])
            .collect::<String>()
            .into_bytes()
    }

    /// Issue #667: DXF lines end at `\r\n`, `\n` or a lone `\r` (old Mac
    /// style), mixed within one file. The same drawing written with each
    /// imports to the same shapes, and no `\r` reaches a value.
    #[test]
    fn reads_lf_crlf_and_cr_line_endings() {
        let lf = SQUARE_AND_CIRCLE_DXF.as_bytes();
        let expected = import(lf);
        assert_eq!(names(&expected.0), ["square", "circle"]);
        assert!(expected.1.is_empty(), "{:?}", expected.1);
        let variants: [(&str, Vec<u8>); 3] = [
            ("CRLF", with_line_endings(SQUARE_AND_CIRCLE_DXF, |_| "\r\n")),
            ("CR", with_line_endings(SQUARE_AND_CIRCLE_DXF, |_| "\r")),
            (
                "mixed",
                with_line_endings(SQUARE_AND_CIRCLE_DXF, |n| ["\r", "\r\n", "\n"][n % 3]),
            ),
        ];
        for (what, bytes) in variants {
            assert!(!bytes.contains(&b'\n') || what != "CR", "{what}");
            assert_eq!(import(&bytes), expected, "{what} line endings");
        }
        // A file that ends without a line ending, after a lone CR line.
        let unterminated = with_line_endings(SQUARE_AND_CIRCLE_DXF.trim_end(), |_| "\r");
        let unterminated = &unterminated[..unterminated.len() - 1];
        assert_eq!(import(unterminated), expected, "no final line ending");
    }

    #[test]
    fn parser_rejects_odd_line_count_and_bad_codes() {
        let reject = |bytes: &[u8], what: &str| {
            let result = import_dxf(bytes, &DxfImportOptions::new());
            assert!(
                matches!(result, Err(ImportError::Dxf(_))),
                "{what}: {result:?}"
            );
        };
        // A group code with no value line after it.
        reject(b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8", "odd line count");
        // A group code line that is not an integer.
        reject(b"0\nSECTION\n2\nENTITIES\n0\nLINE\nx8\nkept\n", "bad code");
        // A real-valued group whose value is not a number.
        reject(
            b"0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n40\n1..0\n",
            "bad real",
        );
        // A binary file cut off inside a double.
        let mut binary = to_binary(HATCH_DXF.as_bytes(), true);
        binary.truncate(binary.len() - 60);
        reject(&binary, "truncated binary");
        // A binary group code outside every range of the DXF reference.
        let mut unknown = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
        unknown.extend_from_slice(&[0, 0]);
        unknown.extend_from_slice(b"SECTION\0");
        unknown.extend_from_slice(&85_u16.to_le_bytes());
        unknown.extend_from_slice(&[1, 2, 3, 4]);
        reject(&unknown, "unknown binary code");
    }

    // ── work limit ───────────────────────────────────────────────────────

    /// A DXF whose blocks are `blocks` (name, body entities) and whose
    /// ENTITIES section is `entities`.
    fn dxf_with_blocks(blocks: &[(&str, &str)], entities: &str) -> String {
        let mut dxf = String::from(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n",
        );
        for (name, body) in blocks {
            dxf.push_str(&format!(
                "0\nBLOCK\n8\n0\n2\n{name}\n70\n0\n10\n0.0\n20\n0.0\n{body}0\nENDBLK\n"
            ));
        }
        dxf.push_str(&format!(
            "0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
        ));
        dxf
    }

    /// A MINSERT of `block`, `n` × `n` cells 1 apart.
    fn minsert(block: &str, n: usize) -> String {
        format!(
            "0\nINSERT\n8\narray\n2\n{block}\n10\n0.0\n20\n0.0\n70\n{n}\n71\n{n}\n44\n1.0\n45\n1.0\n"
        )
    }

    /// A zero-length LINE: read, but it yields no vertices.
    const DOT: &str = "0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n0.0\n21\n0.0\n";

    /// The placement limit of an import with the default options.
    const MAX_PLACEMENTS: usize = MAX_IMPORT_VERTICES / 10;

    /// Imports `dxf`, which must be refused for the block entities it
    /// would place, and returns how many it had placed by then: the work
    /// the refusal cost, whatever the machine's speed.
    fn placements_when_refused(dxf: &str) -> usize {
        let mut work = Work::new();
        let result = import_within(dxf.as_bytes(), &DxfImportOptions::new(), &mut work);
        assert!(
            matches!(result, Err(ImportError::TooMuchWork { limit }) if limit == MAX_PLACEMENTS),
            "{result:?}"
        );
        work.placements
    }

    /// A 1000 × 1000 MINSERT of a block that yields no vertices would walk
    /// a million cells while the vertex limit never trips; it is refused
    /// before the first cell: nothing was placed. A block with nothing
    /// readable at all is never expanded (upstream's rule), so its million
    /// cells place nothing either.
    #[test]
    fn huge_minsert_of_empty_block_fails_fast() {
        let dots = dxf_with_blocks(&[("DOT", DOT)], &minsert("DOT", 1000));
        assert_eq!(placements_when_refused(&dots), 0);
        let empty = dxf_with_blocks(&[("EMPTY", "")], &minsert("EMPTY", 1000));
        let mut work = Work::new();
        let (result, _) = import_within(empty.as_bytes(), &DxfImportOptions::new(), &mut work)
            .expect("import succeeds");
        assert!(result.definitions.is_empty());
        assert_eq!(work.placements, 0);
    }

    /// Three nested 100 × 100 MINSERTs are 10¹² visits of the innermost
    /// block; the per-visit count stops the walk at the limit, one
    /// placement past it.
    #[test]
    fn nested_minserts_fail_fast() {
        let inner = minsert("C", 100);
        let middle = minsert("B", 100);
        let dxf = dxf_with_blocks(
            &[("C", DOT), ("B", &inner), ("A", &middle)],
            &minsert("A", 100),
        );
        let placed = placements_when_refused(&dxf);
        assert!(
            (1..=MAX_PLACEMENTS + 1).contains(&placed),
            "{placed} placements"
        );
    }

    /// An INSERT's attributes (ATTRIB, after `66 = 1`, up to SEQEND) are
    /// text and are counted, not dropped silently; the block is still
    /// placed.
    #[test]
    fn insert_attributes_are_counted() {
        let dxf = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
            0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nTAG\n70\n2\n10\n0.0\n20\n0.0\n30\n0.0\n3\nTAG\n\
            0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n5.0\n21\n0.0\n31\n0.0\n\
            0\nATTDEF\n8\n0\n10\n0.0\n20\n1.0\n30\n0.0\n40\n1.0\n1\n\n3\nName\n2\nNAME\n70\n0\n\
            0\nENDBLK\n8\n0\n0\nENDSEC\n\
            0\nSECTION\n2\nENTITIES\n\
            0\nINSERT\n8\npart\n66\n1\n2\nTAG\n10\n10.0\n20\n10.0\n30\n0.0\n\
            0\nATTRIB\n8\npart\n10\n10.0\n20\n11.0\n30\n0.0\n40\n1.0\n1\nbolt\n2\nNAME\n70\n0\n\
            0\nSEQEND\n8\npart\n0\nENDSEC\n0\nEOF\n";
        let (result, warnings) = import(dxf.as_bytes());
        assert_eq!(names(&result), ["part"]);
        assert_rect(
            only(&result, "part").bounds().unwrap(),
            (10.0, 10.0),
            (15.0, 10.0),
            TOL_MM,
        );
        let counts = skipped(&warnings).expect("the attribute is counted");
        assert_eq!(counts.get("ATTRIB"), Some(&1), "{counts:?}");
        assert_eq!(counts.get("ATTDEF"), Some(&1), "{counts:?}");
    }

    /// Before R2007 a DXF is written in the drawing's code page, usually
    /// Windows-1252; a layer name that is not UTF-8 is read in that code
    /// page. `\U+XXXX` escapes are decoded.
    #[test]
    fn non_utf8_names_are_read_as_windows_1252() {
        let mut dxf = b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
            0\nSECTION\n2\nENTITIES\n0\nLINE\n8\ncaf"
            .to_vec();
        dxf.push(0xE9);
        dxf.extend_from_slice(b" \x80\n10\n0.0\n20\n0.0\n11\n1.0\n21\n0.0\n");
        dxf.extend_from_slice(b"0\nLINE\n8\nd\\U+00E9cor\n10\n0.0\n20\n5.0\n11\n1.0\n21\n5.0\n");
        dxf.extend_from_slice(b"0\nENDSEC\n0\nEOF\n");
        let (result, _) = import(&dxf);
        assert_eq!(names(&result), ["caf\u{e9} \u{20ac}", "d\u{e9}cor"]);
    }

    /// A DXF with `$ACADVER` and `$DWGCODEPAGE` in its header and one LINE
    /// on each layer, whose names are given as raw bytes.
    fn dxf_in_code_page(acadver: &str, code_page: &str, layers: &[&[u8]]) -> Vec<u8> {
        let mut dxf = format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{acadver}\n9\n$DWGCODEPAGE\n3\n{code_page}\n\
            9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
        )
        .into_bytes();
        for (k, layer) in layers.iter().enumerate() {
            dxf.extend_from_slice(b"0\nLINE\n8\n");
            dxf.extend_from_slice(layer);
            dxf.extend_from_slice(format!("\n10\n0.0\n20\n{k}.0\n11\n1.0\n21\n{k}.0\n").as_bytes());
        }
        dxf.extend_from_slice(b"0\nENDSEC\n0\nEOF\n");
        dxf
    }

    /// Whether a warning names the code page `name`.
    fn warns_about_code_page(warnings: &[ImportWarning], name: &str) -> bool {
        warnings.iter().any(|w| w.to_string().contains(name))
    }

    /// Issue #209: an R2000 file saved in Windows-1251 (`$DWGCODEPAGE
    /// ANSI_1251`) has its layer names, and so its shape names, decoded in
    /// that code page, in ASCII and binary DXF alike. "Стены" and "Ёлка"
    /// in CP1251 bytes (Microsoft's `CP1251.TXT`).
    #[test]
    fn cp1251_layer_names_decode() {
        let walls: &[u8] = &[0xD1, 0xF2, 0xE5, 0xED, 0xFB];
        let tree: &[u8] = &[0xA8, 0xEB, 0xEA, 0xE0];
        let dxf = dxf_in_code_page("AC1015", "ANSI_1251", &[walls, tree]);
        for bytes in [dxf.clone(), to_binary(&dxf, true), to_binary(&dxf, false)] {
            let (result, warnings) = import(&bytes);
            assert_eq!(names(&result), ["Стены", "Ёлка"]);
            assert!(warnings.is_empty(), "{warnings:?}");
        }
    }

    /// Issue #209: a code page DreamCarve has no table for (here the
    /// multi-byte Shift-JIS, `ANSI_932`) is read as Windows-1252, as
    /// before, with a warning that names it. A file in such a code page
    /// whose text is all ASCII reads correctly and gets no warning.
    #[test]
    fn unknown_code_page_warns_and_falls_back() {
        // "壁" (wall) in Shift-JIS; as Windows-1252 bytes it reads "•Ç".
        let wall: &[u8] = &[0x95, 0xC7];
        let dxf = dxf_in_code_page("AC1015", "ANSI_932", &[wall]);
        let (result, warnings) = import(&dxf);
        assert_eq!(names(&result), ["\u{2022}\u{c7}"]);
        assert_eq!(
            warnings,
            [ImportWarning::DxfCodePageUnsupported {
                code_page: "ANSI_932".into()
            }]
        );
        assert!(warns_about_code_page(&warnings, "ANSI_932"), "{warnings:?}");
        for bytes in [to_binary(&dxf, true), to_binary(&dxf, false)] {
            assert_eq!(import(&bytes), (result.clone(), warnings.clone()));
        }

        let ascii = dxf_in_code_page("AC1015", "ANSI_932", &[b"walls"]);
        let (result, warnings) = import(&ascii);
        assert_eq!(names(&result), ["walls"]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    /// Issue #209: from R2007 (`AC1021`) on, text is UTF-8 whatever
    /// `$DWGCODEPAGE` says (a Russian AutoCAD writes `ANSI_1251` there), so
    /// such a file reads as before: UTF-8, else Windows-1252.
    #[test]
    fn utf8_file_is_unchanged() {
        let dxf = dxf_in_code_page("AC1027", "ANSI_1251", &["Стены".as_bytes()]);
        let (result, warnings) = import(&dxf);
        assert_eq!(names(&result), ["Стены"]);
        assert!(warnings.is_empty(), "{warnings:?}");

        // Not UTF-8: Windows-1252 as before, not the code page the header
        // names (0xE9 is "й" in CP1251).
        let dxf = dxf_in_code_page("AC1021", "ANSI_1251", &[b"caf\xE9"]);
        let (result, warnings) = import(&dxf);
        assert_eq!(names(&result), ["caf\u{e9}"]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    // ── HATCH (#668) ─────────────────────────────────────────────────────

    /// A millimetre DXF whose ENTITIES section is `entities`.
    fn dxf_entities(entities: &str) -> String {
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
             0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
        )
    }

    /// A solid HATCH with handle `handle` on `layer`, extrusion `normal`,
    /// and `paths` (each from its 92), followed by its style, pattern type
    /// and one seed point, whose 10/20 the boundary reader must not take.
    fn hatch(handle: &str, layer: &str, normal: [f64; 3], paths: &[String]) -> String {
        let [nx, ny, nz] = normal;
        format!(
            "0\nHATCH\n5\n{handle}\n330\n1F\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbHatch\n\
             10\n0.0\n20\n0.0\n30\n0.0\n210\n{nx}\n220\n{ny}\n230\n{nz}\n2\nSOLID\n70\n1\n71\n1\n\
             91\n{}\n{}75\n0\n76\n1\n98\n1\n10\n999.0\n20\n999.0\n",
            paths.len(),
            paths.concat()
        )
    }

    const UP: [f64; 3] = [0.0, 0.0, 1.0];

    /// A polyline boundary path through `(x, y, bulge)`, closed, with one
    /// source object.
    fn polyline_path(vertices: &[(f64, f64, f64)]) -> String {
        let mut path = format!("92\n7\n72\n1\n73\n1\n93\n{}\n", vertices.len());
        for (x, y, bulge) in vertices {
            path.push_str(&format!("10\n{x:?}\n20\n{y:?}\n42\n{bulge:?}\n"));
        }
        path.push_str("97\n1\n330\nAB\n");
        path
    }

    /// An edge boundary path of `edges`, with no source object.
    fn edge_path(edges: &[String]) -> String {
        format!("92\n1\n93\n{}\n{}97\n0\n", edges.len(), edges.concat())
    }

    fn line_edge(a: (f64, f64), b: (f64, f64)) -> String {
        format!(
            "72\n1\n10\n{:?}\n20\n{:?}\n11\n{:?}\n21\n{:?}\n",
            a.0, a.1, b.0, b.1
        )
    }

    /// An arc edge; for a clockwise one the angles are stored as their
    /// complements, as AutoCAD writes them.
    fn arc_edge(centre: (f64, f64), radius: f64, start: f64, end: f64, ccw: bool) -> String {
        format!(
            "72\n2\n10\n{:?}\n20\n{:?}\n40\n{radius:?}\n50\n{start:?}\n51\n{end:?}\n73\n{}\n",
            centre.0,
            centre.1,
            i32::from(ccw)
        )
    }

    fn ellipse_edge(
        centre: (f64, f64),
        major: (f64, f64),
        ratio: f64,
        start: f64,
        end: f64,
    ) -> String {
        format!(
            "72\n3\n10\n{:?}\n20\n{:?}\n11\n{:?}\n21\n{:?}\n40\n{ratio:?}\n50\n{start:?}\n51\n{end:?}\n73\n1\n",
            centre.0, centre.1, major.0, major.1
        )
    }

    /// A non-rational spline edge with R2010 fit data (none).
    fn spline_edge(degree: usize, knots: &[f64], control: &[(f64, f64)]) -> String {
        let mut edge = format!(
            "72\n4\n94\n{degree}\n73\n0\n74\n0\n95\n{}\n96\n{}\n",
            knots.len(),
            control.len()
        );
        for k in knots {
            edge.push_str(&format!("40\n{k:?}\n"));
        }
        for (x, y) in control {
            edge.push_str(&format!("10\n{x:?}\n20\n{y:?}\n"));
        }
        edge.push_str("97\n0\n");
        edge
    }

    /// A closed LWPOLYLINE on `layer` through `(x, y, bulge)`.
    fn lwpolyline(layer: &str, vertices: &[(f64, f64, f64)]) -> String {
        let mut e = format!("0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n1\n", vertices.len());
        for (x, y, bulge) in vertices {
            e.push_str(&format!("10\n{x:?}\n20\n{y:?}\n42\n{bulge:?}\n"));
        }
        e
    }

    fn hatch_import(entities: &str) -> (DxfImport, Vec<ImportWarning>) {
        import(dxf_entities(entities).as_bytes())
    }

    /// An ARC entity on `layer`, counter-clockwise from `start` to `end`
    /// degrees.
    fn arc_entity(layer: &str, centre: (f64, f64), radius: f64, start: f64, end: f64) -> String {
        format!(
            "0\nARC\n8\n{layer}\n10\n{:?}\n20\n{:?}\n40\n{radius:?}\n50\n{start:?}\n51\n{end:?}\n",
            centre.0, centre.1
        )
    }

    /// #694: an arc past a half turn imports as its two halves, arcs of
    /// the same circle that each sweep half of it, so no stored bulge is
    /// past 1. The test covers an ARC of 270°, an LWPOLYLINE bulge of 2.4
    /// (269.5°) and a HATCH arc edge of 270°.
    #[test]
    fn arc_past_a_half_turn_imports_as_two_segments() {
        let entities = [
            arc_entity("arc", (10.0, 10.0), 5.0, 0.0, 270.0),
            lwpolyline("lw", &[(30.0, 0.0, 2.4), (40.0, 0.0, 0.0)]),
            hatch(
                "H1",
                "fill",
                UP,
                &[edge_path(&[
                    arc_edge((60.0, 10.0), 5.0, 0.0, 270.0, true),
                    line_edge((60.0, 5.0), (65.0, 10.0)),
                ])],
            ),
        ]
        .concat();
        let (result, warnings) = hatch_import(&entities);
        assert!(warnings.is_empty(), "{warnings:?}");
        let lw_sweep = 4.0 * 2.4_f64.atan();
        let lw_radius = 10.0 * (1.0 + 2.4 * 2.4) / (4.0 * 2.4);
        // Past a half turn the centre is on the same side of the chord
        // as the arc's middle.
        let lw_centre = Point::new(35.0, 5.0 * (1.0 - 2.4 * 2.4) / (2.0 * 2.4));
        let cases = [
            ("arc", Point::new(10.0, 10.0), 5.0, 1.5 * PI, false),
            ("lw", lw_centre, lw_radius, lw_sweep, true),
            ("fill", Point::new(60.0, 10.0), 5.0, 1.5 * PI, true),
        ];
        for (name, centre, radius_mm, sweep_rad, closed) in cases {
            let shape = only(&result, name);
            assert_eq!(shape.is_closed(), closed, "{name}");
            assert!(
                shape.vertices().iter().all(|v| v.bulge.abs() <= 1.0),
                "{name}: {shape:?}"
            );
            let arcs: Vec<_> = shape.segments().filter_map(|s| s.arc()).collect();
            assert_eq!(arcs.len(), 2, "{name}: {arcs:?}");
            for arc in &arcs {
                assert!(arc.centre.distance_to(centre) <= TOL_MM, "{name}: {arc:?}");
                assert_approx_eq!(arc.radius_mm, radius_mm, TOL_MM);
                assert_approx_eq!(arc.sweep_rad, sweep_rad / 2.0, TOL_MM);
            }
            assert_eq!(shape.vertices().len(), 3, "{name}: {shape:?}");
        }
        // The hatch encloses the arc's circular segment: r²/2·(θ − sin θ),
        // to within the rounding of imported coordinates.
        let fill = only(&result, "fill");
        let segment_mm2 = 12.5 * (1.5 * PI - (1.5 * PI).sin());
        assert_approx_eq!(fill.signed_area_mm2().abs(), segment_mm2, 1e-5);
    }

    /// #694: the vertex a split adds is charged to the import's vertex
    /// limit. A 270° ARC is three vertices once split, so a limit of two
    /// refuses it, while a 90° ARC still imports under that limit.
    #[test]
    fn arc_past_a_half_turn_is_charged_to_the_vertex_limit() {
        let two = DxfImportOptions {
            max_vertices: 2,
            ..DxfImportOptions::new()
        };
        let quarter_arc = dxf_entities(&arc_entity("arc", (0.0, 0.0), 5.0, 0.0, 90.0));
        assert!(import_dxf(quarter_arc.as_bytes(), &two).is_ok());
        let big_arc = dxf_entities(&arc_entity("arc", (0.0, 0.0), 5.0, 0.0, 270.0));
        assert!(matches!(
            import_dxf(big_arc.as_bytes(), &two),
            Err(ImportError::TooManyVertices { limit: 2 })
        ));
        let three = DxfImportOptions {
            max_vertices: 3,
            ..DxfImportOptions::new()
        };
        assert!(import_dxf(big_arc.as_bytes(), &three).is_ok());
    }

    /// The bulge of a quarter arc.
    fn quarter() -> f64 {
        (FRAC_PI_2 / 4.0).tan()
    }

    /// A 40 × 20 rectangle at the origin with corners rounded to radius 5.
    fn rounded_rectangle() -> Vec<(f64, f64, f64)> {
        let b = quarter();
        vec![
            (5.0, 0.0, 0.0),
            (35.0, 0.0, b),
            (40.0, 5.0, 0.0),
            (40.0, 15.0, b),
            (35.0, 20.0, 0.0),
            (5.0, 20.0, b),
            (0.0, 15.0, 0.0),
            (0.0, 5.0, b),
        ]
    }

    /// A polyline boundary with bulges imports as one closed shape that
    /// keeps its four corner arcs.
    #[test]
    fn hatch_polyline_boundary_imports_as_a_shape() {
        let (result, warnings) = hatch_import(&hatch(
            "A1",
            "fill",
            UP,
            &[polyline_path(&rounded_rectangle())],
        ));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(names(&result), ["fill"]);
        let shape = only(&result, "fill");
        assert!(shape.is_closed());
        assert_eq!(shape.vertices().len(), 8);
        let arcs: Vec<_> = shape.segments().filter_map(|s| s.arc()).collect();
        assert_eq!(arcs.len(), 4, "four rounded corners");
        for arc in &arcs {
            assert_approx_eq!(arc.radius_mm, 5.0, TOL_MM);
            assert_approx_eq!(arc.sweep_rad, FRAC_PI_2, TOL_MM);
        }
        assert_approx_eq!(
            shape.signed_area_mm2(),
            40.0 * 20.0 - (4.0 - PI) * 25.0,
            1e-6
        );
        assert_rect(result.bounds.unwrap(), (0.0, 0.0), (40.0, 20.0), TOL_MM);
    }

    /// One edge boundary of every edge type: a line along the bottom, a
    /// counter-clockwise half circle out to the right, a clockwise half
    /// circle back along the top (stored with complementary angles, so it
    /// dips down to (15, 5)), a half ellipse over the top left, and a
    /// quadratic spline down the left side bowing out to x = −2.5.
    #[test]
    fn hatch_edge_boundary_lines_arcs_ellipses_splines() {
        let edges = [
            line_edge((0.0, 0.0), (20.0, 0.0)),
            arc_edge((20.0, 5.0), 5.0, -90.0, 90.0, true),
            arc_edge((15.0, 10.0), 5.0, 0.0, 180.0, false),
            ellipse_edge((5.0, 10.0), (5.0, 0.0), 0.5, 0.0, 180.0),
            spline_edge(
                2,
                &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                &[(0.0, 10.0), (-5.0, 5.0), (0.0, 0.0)],
            ),
        ];
        let (result, warnings) = hatch_import(&hatch("A2", "fill", UP, &[edge_path(&edges)]));
        assert!(warnings.is_empty(), "{warnings:?}");
        let shape = only(&result, "fill");
        assert!(shape.is_closed());
        let tolerance = DxfImportOptions::new().flatten_tolerance_mm;
        // x from the spline's −2.5 to the right half circle's 25; y from
        // the bottom line to the ellipse's top at 12.5.
        assert_rect(
            shape.bounds().unwrap(),
            (-2.5, 0.0),
            (25.0, 12.5),
            tolerance,
        );
        // The two circular arcs stay arcs of their circles; the ellipse
        // and the spline are tangent arcs too.
        let arcs: Vec<_> = shape.segments().filter_map(|s| s.arc()).collect();
        assert!(
            shape.segments().filter(|s| s.is_line()).count() <= 2,
            "the line, and the stretch ending it"
        );
        let right = arcs
            .iter()
            .find(|a| a.centre.distance_to(Point::new(20.0, 5.0)) <= TOL_MM)
            .expect("the counter-clockwise arc");
        assert_approx_eq!(right.radius_mm, 5.0, TOL_MM);
        assert_approx_eq!(right.sweep_rad, PI, TOL_MM);
        let top = arcs
            .iter()
            .find(|a| a.centre.distance_to(Point::new(15.0, 10.0)) <= TOL_MM)
            .expect("the clockwise arc");
        assert_approx_eq!(top.sweep_rad, -PI, TOL_MM);
        // The clockwise arc passes through (15, 5), below its chord.
        let dip = sample(shape)
            .into_iter()
            .filter(|p| (p.x - 15.0).abs() <= 0.01 && p.y > 2.0 && p.y < 10.0)
            .map(|p| p.y)
            .fold(f64::INFINITY, f64::min);
        assert_approx_eq!(dip, 5.0, 0.01);
        // The ellipse and the spline are within the tolerance.
        for p in sample(shape) {
            if p.y > 10.0 + TOL_MM {
                let err = (((p.x - 5.0) / 5.0).powi(2) + ((p.y - 10.0) / 2.5).powi(2)).sqrt() - 1.0;
                assert!(err.abs() * 2.5 <= tolerance + 1e-6, "{p:?} off the ellipse");
            }
        }
    }

    /// A polyline outer square with a circle edge boundary inside: one
    /// shape with two profiles that nest as a part with a hole.
    #[test]
    fn hatch_with_island_is_a_shape_with_a_hole() {
        let square = polyline_path(&[
            (0.0, 0.0, 0.0),
            (50.0, 0.0, 0.0),
            (50.0, 50.0, 0.0),
            (0.0, 50.0, 0.0),
        ]);
        let circle = edge_path(&[arc_edge((25.0, 25.0), 10.0, 0.0, 360.0, true)]);
        // The island first: the outer loop still comes first in the shape.
        let (result, warnings) = hatch_import(&hatch("A3", "pocket", UP, &[circle, square]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(names(&result), ["pocket"]);
        let profiles = &def(&result, "pocket").profiles;
        assert_eq!(profiles.len(), 2);
        assert_rect(
            profiles[0].bounds().unwrap(),
            (0.0, 0.0),
            (50.0, 50.0),
            TOL_MM,
        );
        assert_eq!(
            profiles[1],
            Polyline::circle(Point::new(25.0, 25.0), 10.0),
            "the island stays a circle of two arcs"
        );
        let contours = profiles
            .iter()
            .map(|p| dc_geometry::Contour::new(p.clone()).unwrap())
            .collect();
        let (regions, _) = dc_geometry::nest(contours).unwrap();
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].holes().len(), 1);
        assert_approx_eq!(regions[0].area_mm2(), 2500.0 - PI * 100.0, 1e-6);
    }

    /// Under extrusion (0, 0, −1) a hatch's OCS X is world −X, as for any
    /// other entity: a boundary at OCS x 0..15 lands at world x −15..0, and
    /// its counter-clockwise arc (about the normal) turns clockwise seen
    /// from +Z. A tilted hatch is counted, not read.
    #[test]
    fn hatch_in_a_rotated_ocs_is_placed_in_world_coordinates() {
        let edges = [
            line_edge((0.0, 0.0), (10.0, 0.0)),
            arc_edge((10.0, 5.0), 5.0, -90.0, 90.0, true),
            line_edge((10.0, 10.0), (0.0, 10.0)),
            line_edge((0.0, 10.0), (0.0, 0.0)),
        ];
        let entities = hatch("B1", "down", [0.0, 0.0, -1.0], &[edge_path(&edges)])
            + &hatch("B2", "tilted", [0.0, 1.0, 0.0], &[edge_path(&edges)]);
        let (result, warnings) = hatch_import(&entities);
        assert_eq!(names(&result), ["down"]);
        let shape = only(&result, "down");
        assert_rect(shape.bounds().unwrap(), (-15.0, 0.0), (0.0, 10.0), TOL_MM);
        let arc = shape.segments().find_map(|s| s.arc()).unwrap();
        assert_approx_eq!(arc.centre.x, -10.0, TOL_MM);
        assert_approx_eq!(arc.centre.y, 5.0, TOL_MM);
        assert_approx_eq!(arc.sweep_rad.abs(), PI, TOL_MM);
        // Clockwise from (−10, 0) to (−10, 10) through (−15, 5).
        let seg = shape.segments().find(|s| s.arc().is_some()).unwrap();
        let (middle, _) = seg.point_at(seg.length_mm() / 2.0).unwrap();
        assert_approx_eq!(middle.x, -15.0, TOL_MM);
        assert_approx_eq!(middle.y, 5.0, TOL_MM);
        let counts = skipped(&warnings).expect("the tilted hatch is counted");
        assert_eq!(counts.get("HATCH (not in the XY plane)"), Some(&1));
        assert_eq!(counts.len(), 1, "{counts:?}");
    }

    /// An associative hatch's boundary is also drawn as an LWPOLYLINE.
    /// The hatch comes first in the file and lists the boundary from
    /// another vertex in the other direction; it is still the drawn
    /// polyline that is kept, once, with a warning. Across layers the rule
    /// applies to the layers imported: with only the hatch's layer, the
    /// hatch is the shape. A hatch with an island whose outer loop is drawn
    /// keeps the island as its shape.
    #[test]
    fn associative_hatch_does_not_duplicate_its_boundary() {
        let rectangle = rounded_rectangle();
        let mut reordered = rectangle.clone();
        reordered.rotate_left(3);
        let reversed: Vec<(f64, f64, f64)> = {
            let p = Polyline::new(
                reordered
                    .iter()
                    .map(|&(x, y, b)| dc_geometry::Vertex::new(x, y, b))
                    .collect(),
                true,
            )
            .reversed();
            p.vertices().iter().map(|v| (v.x, v.y, v.bulge)).collect()
        };
        let entities =
            hatch("C1", "0", UP, &[polyline_path(&reversed)]) + &lwpolyline("0", &rectangle);
        let (result, warnings) = hatch_import(&entities);
        assert_eq!(names(&result), ["0"]);
        assert_eq!(def(&result, "0").profiles.len(), 1);
        assert_eq!(
            warnings,
            [ImportWarning::DxfHatchBoundaryDuplicate { count: 1 }]
        );
        assert!(warnings[0].to_string().contains("1 HATCH boundary loop"));

        // Hatch on `fill`, its boundary drawn on `outline`.
        let entities = hatch("C2", "fill", UP, &[polyline_path(&rectangle)])
            + &lwpolyline("outline", &rectangle);
        let (both, warnings) = hatch_import(&entities);
        assert_eq!(names(&both), ["outline"]);
        assert_eq!(
            warnings,
            [ImportWarning::DxfHatchBoundaryDuplicate { count: 1 }]
        );
        let summary: Vec<(&str, usize)> = both
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.closed))
            .collect();
        assert_eq!(summary, [("fill", 1), ("outline", 1)]);
        let (fill_only, warnings) = import_with(
            dxf_entities(&entities).as_bytes(),
            DxfImportOptions {
                layers: Some(vec!["fill".to_owned()]),
                ..DxfImportOptions::new()
            },
        );
        assert_eq!(names(&fill_only), ["fill"]);
        assert!(warnings.is_empty(), "{warnings:?}");

        // Outer loop drawn, island not: the island is what the hatch adds.
        let island = edge_path(&[arc_edge((20.0, 10.0), 3.0, 0.0, 360.0, true)]);
        let entities = lwpolyline("0", &rectangle)
            + &hatch("C3", "0", UP, &[polyline_path(&rectangle), island]);
        let (result, warnings) = hatch_import(&entities);
        assert_eq!(names(&result), ["0-1", "0-2"]);
        assert_eq!(
            only(&result, "0-2"),
            &Polyline::circle(Point::new(20.0, 10.0), 3.0)
        );
        assert_eq!(
            warnings,
            [ImportWarning::DxfHatchBoundaryDuplicate { count: 1 }]
        );
    }

    /// A hatch whose boundary does not close, holds an edge type DXF does
    /// not define, or crosses itself is skipped with a warning naming it;
    /// the rest of the drawing imports.
    #[test]
    fn unreadable_hatch_is_skipped_with_a_warning() {
        let open = edge_path(&[
            line_edge((0.0, 0.0), (10.0, 0.0)),
            line_edge((10.0, 0.0), (10.0, 10.0)),
        ]);
        let unknown = "92\n1\n93\n1\n72\n7\n10\n0.0\n20\n0.0\n97\n0\n".to_owned();
        // Its first and third sides cross at (3.75, 3.75).
        let bowtie = polyline_path(&[
            (0.0, 0.0, 0.0),
            (10.0, 10.0, 0.0),
            (10.0, 0.0, 0.0),
            (0.0, 6.0, 0.0),
        ]);
        let entities = hatch("D1", "a", UP, &[open])
            + &hatch("D2", "b", UP, &[unknown])
            + &hatch("D3", "c", UP, &[bowtie])
            + "0\nCIRCLE\n8\nkept\n10\n0.0\n20\n0.0\n40\n1.0\n";
        let (result, warnings) = hatch_import(&entities);
        assert_eq!(names(&result), ["kept"]);
        let problems: Vec<(&str, &HatchProblem)> = warnings
            .iter()
            .filter_map(|w| match w {
                ImportWarning::DxfHatchUnreadable { hatch, problem, .. } => {
                    Some((hatch.as_str(), problem))
                }
                _ => None,
            })
            .collect();
        assert_eq!(problems.len(), 3, "{warnings:?}");
        assert_eq!(problems[0], ("D1", &HatchProblem::Open { boundary: 1 }));
        assert_eq!(
            problems[1],
            (
                "D2",
                &HatchProblem::UnknownEdge {
                    boundary: 1,
                    edge_type: 7
                }
            )
        );
        assert!(
            matches!(
                problems[2],
                ("D3", HatchProblem::SelfIntersecting { boundary: 1, x_mm, y_mm })
                    if (x_mm - 3.75).abs() < 1e-6 && (y_mm - 3.75).abs() < 1e-6
            ),
            "{problems:?}"
        );
        assert_eq!(warnings.len(), 3, "no dxf_entities_skipped: {warnings:?}");
        let text = warnings[0].to_string();
        assert!(
            text.contains("`D1`") && text.contains("layer `a`"),
            "{text}"
        );
        assert!(text.contains("not closed"), "{text}");
    }

    /// Counts the file declares are capped before anything is read for
    /// them: a hatch claiming two billion boundaries, or more edges than
    /// one hatch may hold (in one path or across several), fails with a
    /// typed error, though the file holds none of them. Within the caps,
    /// every declared edge is charged to the import's vertex limit.
    ///
    /// A declared count is taken from the vertex limit before the loop
    /// over it runs, so what an import had taken when it was refused
    /// bounds the items it read: none for the boundary count, the one
    /// boundary for an edge count past the cap, and no more than the caps
    /// or the limit in any case.
    #[test]
    fn hatch_loop_and_edge_caps_are_enforced() {
        let fails_fast = |entities: &str, options: &DxfImportOptions, most_vertices: usize| {
            refused(entities, options, most_vertices)
        };
        let defaults = DxfImportOptions::new();
        let loops = "0\nHATCH\n5\nE1\n8\n0\n91\n2000000000\n92\n2\n93\n0\n";
        match fails_fast(loops, &defaults, 0) {
            ImportError::DxfHatchTooLarge {
                hatch,
                what,
                declared,
                limit,
            } => {
                assert_eq!(hatch, "E1");
                assert_eq!(what, "boundary paths");
                assert_eq!(declared, 2_000_000_000);
                assert_eq!(limit, MAX_HATCH_BOUNDARIES);
            }
            other => panic!("{other:?}"),
        }
        let edges = format!(
            "0\nHATCH\n5\nE2\n8\n0\n91\n1\n92\n0\n93\n{}\n",
            MAX_HATCH_EDGES + 1
        );
        assert!(matches!(
            fails_fast(&edges, &defaults, 1),
            ImportError::DxfHatchTooLarge { limit, .. } if limit == MAX_HATCH_EDGES
        ));
        // Two paths of 60 000 edges: each within the cap, together past it.
        let half = MAX_HATCH_EDGES * 3 / 5;
        let two = format!(
            "0\nHATCH\n5\nE3\n8\n0\n91\n2\n92\n0\n93\n{half}\n{}97\n0\n92\n0\n93\n{half}\n",
            "72\n1\n10\n0.0\n20\n0.0\n11\n1.0\n21\n0.0\n".repeat(half)
        );
        // The two boundaries and the first path's edges were taken.
        assert!(matches!(
            fails_fast(&two, &defaults, 2 + half),
            ImportError::DxfHatchTooLarge { hatch, .. } if hatch == "E3"
        ));
        // A small vertex limit: the declared edges are charged to it.
        let small = DxfImportOptions {
            max_vertices: 100,
            ..DxfImportOptions::new()
        };
        let charged = "0\nHATCH\n5\nE4\n8\n0\n91\n1\n92\n0\n93\n500\n";
        assert!(matches!(
            fails_fast(charged, &small, 1),
            ImportError::TooManyVertices { limit: 100 }
        ));
    }

    /// The hatch reader stops at the last boundary: the seed point after
    /// it is not read as a vertex, in ASCII and in binary DXF.
    #[test]
    fn hatch_reads_alike_in_binary_dxf() {
        let dxf = dxf_entities(&hatch(
            "F1",
            "fill",
            UP,
            &[polyline_path(&rounded_rectangle())],
        ));
        let expected = import(dxf.as_bytes());
        assert_rect(expected.0.bounds.unwrap(), (0.0, 0.0), (40.0, 20.0), TOL_MM);
        for two_byte_codes in [true, false] {
            assert_eq!(import(&to_binary(dxf.as_bytes(), two_byte_codes)), expected);
        }
    }

    // ── curve caps (#668 security review) ────────────────────────────────

    /// Runs an import that must be refused before it does the work its
    /// file asks for, and returns its error. The work is what it had taken
    /// from the vertex limit by then, at most `most_vertices`: every count
    /// is taken before the items it counts are read or made, and a count
    /// that is refused is not taken.
    fn refused(entities: &str, options: &DxfImportOptions, most_vertices: usize) -> ImportError {
        let mut work = Work::new();
        let err = import_within(dxf_entities(entities).as_bytes(), options, &mut work)
            .expect_err("the import is refused");
        assert!(
            work.vertices <= most_vertices,
            "{} vertices taken before {err:?}, more than {most_vertices}",
            work.vertices
        );
        err
    }

    /// The problem of the one unreadable hatch in `warnings`.
    fn hatch_problem(warnings: &[ImportWarning]) -> &HatchProblem {
        let problems: Vec<&HatchProblem> = warnings
            .iter()
            .filter_map(|w| match w {
                ImportWarning::DxfHatchUnreadable { problem, .. } => Some(problem),
                _ => None,
            })
            .collect();
        assert_eq!(problems.len(), 1, "{warnings:?}");
        problems[0]
    }

    /// A Bézier of `degree`: its knots and a zigzag of `degree + 1` control
    /// points 1 mm apart and 10 mm high.
    fn bezier(degree: usize) -> (Vec<f64>, Vec<(f64, f64)>) {
        let knots = (0..2 * degree + 2)
            .map(|k| if k <= degree { 0.0 } else { 1.0 })
            .collect();
        let control = (0..=degree)
            .map(|k| {
                let x = f64::from(u32::try_from(k).unwrap());
                (x, if k % 2 == 0 { 0.0 } else { 10.0 })
            })
            .collect();
        (knots, control)
    }

    /// A SPLINE entity on `layer` of `degree`, `knots` and `control`.
    fn spline_entity(layer: &str, degree: usize, knots: &[f64], control: &[(f64, f64)]) -> String {
        let mut e = format!(
            "0\nSPLINE\n8\n{layer}\n70\n8\n71\n{degree}\n72\n{}\n73\n{}\n",
            knots.len(),
            control.len()
        );
        for k in knots {
            e.push_str(&format!("40\n{k:?}\n"));
        }
        for (x, y) in control {
            e.push_str(&format!("10\n{x:?}\n20\n{y:?}\n"));
        }
        e
    }

    /// A spline's degree above `MAX_SPLINE_DEGREE` is malformed in a hatch
    /// edge: de Boor's work grows with the square of the degree. A SPLINE
    /// entity of such a degree is read as its control polygon, as one
    /// whose knots do not describe a curve is.
    #[test]
    fn hatch_spline_edge_degree_is_capped() {
        let degree = spline::MAX_SPLINE_DEGREE + 1;
        let (knots, control) = bezier(degree);
        let last = *control.last().unwrap();
        let edges = [
            spline_edge(degree, &knots, &control),
            line_edge(last, (0.0, 0.0)),
        ];
        let (_, warnings) = hatch_import(&hatch("G1", "0", UP, &[edge_path(&edges)]));
        assert_eq!(
            hatch_problem(&warnings),
            &HatchProblem::Malformed {
                boundary: 1,
                code: 94
            }
        );
        let (result, _) = hatch_import(&spline_entity("high", degree, &knots, &control));
        assert_eq!(
            only(&result, "high").vertices().len(),
            degree + 1,
            "the control polygon"
        );
        // At the cap the curve is sampled.
        let (knots, control) = bezier(spline::MAX_SPLINE_DEGREE);
        let (result, _) = hatch_import(&spline_entity(
            "top",
            spline::MAX_SPLINE_DEGREE,
            &knots,
            &control,
        ));
        assert!(only(&result, "top").vertices().len() > control.len());
    }

    /// Sampling a spline stops as soon as it would pass the vertex limit,
    /// for a hatch's spline edge and a SPLINE entity alike: a zigzag of 40
    /// control points 100 mm high samples to far more than 300 points,
    /// though its declared counts are well within them.
    #[test]
    fn hatch_spline_sampling_is_charged_before_it_runs() {
        let control: Vec<(f64, f64)> = (0..40)
            .map(|k| (f64::from(k) * 5.0, if k % 2 == 0 { 0.0 } else { 100.0 }))
            .collect();
        let degree = 3;
        let n = control.len();
        let knots: Vec<f64> = (0..n + degree + 1)
            .map(|k| f64::from(u32::try_from(k.saturating_sub(degree).min(n - degree)).unwrap()))
            .collect();
        let small = DxfImportOptions {
            max_vertices: 300,
            ..DxfImportOptions::new()
        };
        let last = control[n - 1];
        let edges = [
            spline_edge(degree, &knots, &control),
            line_edge(last, (0.0, 0.0)),
        ];
        let err = refused(&hatch("G2", "0", UP, &[edge_path(&edges)]), &small, 300);
        assert!(
            matches!(err, ImportError::TooManyVertices { limit: 300 }),
            "{err:?}"
        );
        let entity = spline_entity("zigzag", degree, &knots, &control);
        let err = refused(&entity, &small, 300);
        assert!(
            matches!(err, ImportError::TooManyVertices { limit: 300 }),
            "{err:?}"
        );
        // Within the default limit the same spline imports.
        let (result, _) = hatch_import(&entity);
        assert!(only(&result, "zigzag").vertices().len() > 300);
    }

    /// An elliptic arc whose centre and axes reach past the coordinate
    /// limit is refused before its curve is built, as a hatch edge and as
    /// an ELLIPSE entity: an axis of 1e300 would otherwise make a path of
    /// unbounded size.
    #[test]
    fn ellipse_axes_past_the_coordinate_limit_are_refused() {
        let defaults = DxfImportOptions::new();
        for (major, centre) in [((1e300, 0.0), (0.0, 0.0)), ((4000.0, 0.0), (3000.0, 0.0))] {
            let edges = [ellipse_edge(centre, major, 0.5, 0.0, 360.0)];
            // Its one boundary and one edge, and nothing of the curve.
            let err = refused(&hatch("H1", "big", UP, &[edge_path(&edges)]), &defaults, 2);
            assert!(
                matches!(&err, ImportError::CoordinateOutOfRange { path, .. } if path == "big"),
                "{err:?}"
            );
            let entity = format!(
                "0\nELLIPSE\n8\nbig\n10\n{:?}\n20\n{:?}\n11\n{:?}\n21\n{:?}\n40\n0.5\n41\n0.0\n42\n6.283185307179586\n",
                centre.0, centre.1, major.0, major.1
            );
            let err = refused(&entity, &defaults, 0);
            assert!(
                matches!(&err, ImportError::CoordinateOutOfRange { path, .. } if path == "big"),
                "{err:?}"
            );
        }
    }

    /// Review 1.8: a layer named with ESC and a newline (as `\U+001B` and
    /// `\U+000A`, which a file before R2007 may write), an undefined
    /// block and an entity type named with a raw ESC, and a hatch whose
    /// handle holds one. No name the import returns, and no warning it
    /// prints, holds a control character: each is U+FFFD instead.
    #[test]
    fn control_characters_never_reach_a_name_or_a_warning() {
        let layer = "a\\U+001B[31m\\U+000Ab";
        let open = edge_path(&[line_edge((0.0, 0.0), (10.0, 0.0))]);
        let entities = format!(
            "0\nCIRCLE\n8\n{layer}\n10\n0.0\n20\n0.0\n40\n1.0\n\
             0\nCIRCLE\n8\n{layer}\n10\n5.0\n20\n0.0\n40\n1.0\n\
             0\nINSERT\n8\n{layer}\n2\ngone\u{1b}[2J\n10\n0.0\n20\n0.0\n\
             0\nTE\u{1b}XT\n8\n{layer}\n\
             {}",
            hatch("D\u{1b}1", layer, UP, &[open])
        );
        let (result, warnings) = hatch_import(&entities);
        let clean = "a\u{fffd}[31m\u{fffd}b";
        assert_eq!(names(&result), [format!("{clean}-1"), format!("{clean}-2")]);
        assert_eq!(
            result
                .layers
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>(),
            [clean]
        );
        assert!(
            warnings.contains(&ImportWarning::DxfBlockMissing {
                block: "gone\u{fffd}[2J".into()
            }),
            "{warnings:?}"
        );
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        let printed: Vec<String> = warnings
            .iter()
            .map(ToString::to_string)
            .chain(result.instances.iter().map(|i| i.name.clone()))
            .chain(result.layers.iter().flat_map(|l| l.skipped.keys().cloned()))
            .collect();
        for text in &printed {
            assert!(!text.contains(char::is_control), "{text:?}");
        }
        assert!(
            printed.iter().any(|t| t.contains("HATCH `D\u{fffd}1`")),
            "{printed:?}"
        );
        assert!(
            printed.iter().any(|t| t.contains("TE\u{fffd}XT: 1")),
            "{printed:?}"
        );
    }

    /// A DXF, in millimetres, of one LINE on layer `0` per pair of ends.
    fn lines_dxf(lines: impl IntoIterator<Item = ((f64, f64), (f64, f64))>) -> String {
        let entities: String = lines
            .into_iter()
            .map(|((x0, y0), (x1, y1))| {
                format!("0\nLINE\n8\n0\n10\n{x0}\n20\n{y0}\n11\n{x1}\n21\n{y1}\n")
            })
            .collect();
        dxf_entities(&entities)
    }

    /// Review 1.5: a file of 100 000 separate 1 mm LINEs that make 100
    /// chains of 1000 imports as those 100 chains, and its dedupe and
    /// stitching take at most 4 comparisons a line (400 000), where
    /// comparing every line with every line took 10¹⁰. Row `c` runs along
    /// y = 10c mm; every third line is drawn backwards; the file's line
    /// `i` is line `7919 i mod n` of the rows, a stride that visits each
    /// once and puts no two neighbours together, so every chain grows
    /// from its middle at both ends.
    #[test]
    fn hundred_thousand_lines_import_within_the_join_budget() {
        let (chains, per_chain) = (100, 1000);
        let n = chains * per_chain;
        let lines = (0..n).map(|i| {
            let k = i * 7919 % n;
            let (c, j) = (k / per_chain, k % per_chain);
            let (a, b) = (
                (j as f64, 10.0 * c as f64),
                ((j + 1) as f64, 10.0 * c as f64),
            );
            if j % 3 == 0 { (b, a) } else { (a, b) }
        });
        let mut work = Work::new();
        let (result, warnings) = import_within(
            lines_dxf(lines).as_bytes(),
            &DxfImportOptions::new(),
            &mut work,
        )
        .expect("import succeeds");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            work.joins.comparisons() <= 4 * n,
            "{} comparisons for {n} lines",
            work.joins.comparisons()
        );
        assert_eq!(result.definitions.len(), chains);
        for definition in &result.definitions {
            let [chain] = definition.profiles.as_slice() else {
                panic!(
                    "{} has {} profiles",
                    definition.name,
                    definition.profiles.len()
                );
            };
            assert!(!chain.is_closed(), "{}", definition.name);
            assert_eq!(chain.vertices().len(), per_chain + 1, "{}", definition.name);
            assert_approx_eq!(chain.length_mm(), per_chain as f64, TOL_MM);
        }
    }

    /// `n` LINEs from the origin to a circle of 100 mm.
    fn star_dxf(n: usize) -> String {
        lines_dxf((0..n).map(|i| {
            let angle = TAU * i as f64 / n as f64;
            ((0.0, 0.0), (100.0 * angle.cos(), 100.0 * angle.sin()))
        }))
    }

    /// Review 1.5: lines that all start on one point cannot be told apart
    /// by where their ends are, so each chain's search looks at every free
    /// end there: a quarter of n² comparisons. Past the budget the import
    /// is refused with the typed error, not left running; here 2000 lines
    /// (a million comparisons) against a budget of 200 000.
    #[test]
    fn lines_crowded_on_one_point_past_the_join_budget_are_refused() {
        let dxf = star_dxf(2000);
        let mut work = Work {
            joins: stitch::JoinBudget::with_limit(200_000),
            ..Work::new()
        };
        let error = import_within(dxf.as_bytes(), &DxfImportOptions::new(), &mut work)
            .expect_err("past the budget");
        assert!(
            matches!(error, ImportError::DxfJoinTooMuchWork { limit: 200_000 }),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "joining the drawing's lines takes more than 200000 comparisons: too many of them \
             end at one point, or too many shapes lie on one another; simplify the drawing in \
             the CAD program, or lower the join tolerance"
        );
        // Within the budget, the same lines join in pairs at the centre.
        let (result, _) = import(dxf.as_bytes());
        assert_eq!(result.definitions.len(), 1000);
    }

    /// The same refusal from `import_dxf` itself, at the limit it is
    /// built with: 21 000 such lines pass [`stitch::MAX_JOIN_COMPARISONS`].
    #[test]
    fn a_star_of_lines_past_the_import_limit_is_refused() {
        let result = import_dxf(star_dxf(21_000).as_bytes(), &DxfImportOptions::new());
        assert!(
            matches!(
                result,
                Err(ImportError::DxfJoinTooMuchWork {
                    limit: stitch::MAX_JOIN_COMPARISONS
                })
            ),
            "{:?}",
            result.map(|(import, _)| import.definitions.len())
        );
    }

    /// The duplicate rule's work is bounded (#668 security review): 300
    /// drawn circles of 2000 vertices and 300 hatch loops that match each
    /// of them in all but one vertex would cost about 700 million vertex
    /// comparisons; the rule stops at its budget, counted, and then treats
    /// the loops as distinct, never failing the import. A real duplicate
    /// is still found while the budget lasts.
    #[test]
    fn duplicate_matching_is_bounded_on_many_large_loops() {
        let n: u32 = 2000;
        let circle = |nudge: f64| {
            let vertices = (0..n)
                .map(|k| {
                    let t = TAU * f64::from(k) / f64::from(n);
                    let r = if k == n - 1 { 100.0 + nudge } else { 100.0 };
                    dc_geometry::Vertex::line(r * t.cos(), r * t.sin())
                })
                .collect();
            Polyline::new(vertices, true)
        };
        let drawn = circle(0.0);
        let near_miss = circle(0.03);
        let mut shapes: Vec<entities::Shape> = (0..300)
            .map(|_| entities::Shape::plain("0".into(), drawn.clone()))
            .collect();
        shapes.extend((0..300).map(|_| entities::Shape {
            layer: "0".into(),
            polyline: near_miss.clone(),
            inner: Vec::new(),
            hatch: true,
        }));
        let mut budget = stitch::MatchBudget::new();
        let (kept, removed) = stitch::drop_hatch_duplicates(shapes, 0.01, true, &mut budget);
        assert!(removed.is_empty(), "no loop matches");
        assert_eq!(kept.len(), 600);
        assert!(
            budget.comparisons() <= stitch::MAX_DUPLICATE_COMPARISONS + 4 * n as usize,
            "{} comparisons",
            budget.comparisons()
        );
        assert!(budget.exhausted(), "the crafted case runs the budget out");

        // With budget left, a true duplicate is found.
        let shapes = vec![
            entities::Shape::plain("0".into(), drawn.clone()),
            entities::Shape {
                layer: "0".into(),
                polyline: drawn.reversed(),
                inner: Vec::new(),
                hatch: true,
            },
        ];
        let mut budget = stitch::MatchBudget::new();
        let (kept, removed) = stitch::drop_hatch_duplicates(shapes, 0.01, true, &mut budget);
        assert_eq!((kept.len(), removed.len()), (1, 1));
        // One candidate, then a scan and a walk each way.
        assert!(
            budget.comparisons() <= 4 * n as usize + 1,
            "{}",
            budget.comparisons()
        );
    }

    /// The minor-to-major ratio (40) is in (0, 1]: a hatch's elliptic edge
    /// outside it is malformed, and an ELLIPSE entity outside it is
    /// skipped and counted.
    #[test]
    fn ellipse_ratio_out_of_range_is_malformed() {
        for ratio in [2.0, 1e300, -0.5] {
            let edges = [ellipse_edge((0.0, 0.0), (10.0, 0.0), ratio, 0.0, 360.0)];
            let (_, warnings) = hatch_import(&hatch("H2", "0", UP, &[edge_path(&edges)]));
            assert_eq!(
                hatch_problem(&warnings),
                &HatchProblem::Malformed {
                    boundary: 1,
                    code: 40
                },
                "ratio {ratio}"
            );
            let entity = format!(
                "0\nELLIPSE\n8\nodd\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n40\n{ratio:?}\n41\n0.0\n42\n6.283185307179586\n"
            );
            let (result, warnings) = hatch_import(&entity);
            assert!(result.definitions.is_empty(), "ratio {ratio}");
            let counts = skipped(&warnings).expect("counted");
            assert_eq!(counts.get("ELLIPSE (malformed)"), Some(&1), "{counts:?}");
        }
    }
}
