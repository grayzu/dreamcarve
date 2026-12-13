// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The project data model (`docs/specs/phase-1/design.md`, "Data model →
//! dc-project"; `docs/specs/phase-2/design.md`, "Data model → dc-project"
//! for the Pocket, Drill and Engrave operations, entries, leads, corner
//! relief and tool numbers; `docs/specs/phase-3/design.md`, "Data model →
//! dc-project" for the V-Carve, the Inlay, the bitmap and the Photo
//! V-Carve; `docs/specs/phase-5/design.md`, "Data model → dc-project" for
//! a definition's shape, groups, construction geometry and a bitmap's
//! opacity; `docs/specs/phase-7/design.md`, "Data model → dc-project
//! (format 33)" for a definition's model and the two surface operations;
//! the models themselves are in `model_data.rs`). Every type here is persisted in a `.dcv` file, so each one
//! denies unknown fields and serializes `Option` as `null`
//! (`docs/rust-guidelines.md`, "Serialization"). `Option` fields are also
//! required on load (`deserialize_with = "Option::deserialize"` turns off
//! serde's implicit `None` for a missing field), so a schema change can never
//! slip in without a migration.
//!
//! Every length (`*_mm`) and feed rate (`*_mm_min`) reads through
//! [`crate::units_input`], so a file may write it with its unit (`"0.5
//! in"`, `"60 in/min"`; addendum A6). Those helpers keep a field required,
//! as `Option::deserialize` does. The model holds millimetres either way.
//!
//! Geometry is Y-up, Z-up, millimetres (ADR-0001). Stock occupies
//! `[0, width] × [0, height] × [0, thickness]` in project space.

use crate::depth::{Depth, resolve_depth_mm};
use crate::ids::{
    BitmapId, DefinitionId, GroupId, InstanceId, ModelId, OperationId, TabId, ToolId,
};
use crate::model_data::Model;
use crate::post_processor::PostProcessorRef;
use crate::shape::Shape;
use crate::side::{Face, Sides};
use crate::units_input;
use dc_geometry::{EPS_MM, Point, Polyline, Transform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A DreamCarve project: stock, features, tools, operations and machine
/// setup. The root of a `.dcv` file.
///
/// Fields are declared, and so saved, in the order a person edits them: the
/// settings first, the geometry last. Readers accept any order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Schema version of the file this project was read from or will be
    /// written as. [`crate::load`] migrates it to [`crate::CURRENT_VERSION`].
    pub version: u32,
    /// Project name, used as the G-code program name.
    pub name: String,
    /// Units the CLI shows and `init` uses. Internal values are always
    /// millimetres.
    pub display_units: Units,
    /// Maximum deviation, millimetres, when curves are flattened to
    /// polylines. Default [`dc_geometry::FLATTEN_TOLERANCE_DEFAULT_MM`].
    #[serde(deserialize_with = "units_input::mm")]
    pub flatten_tolerance_mm: f64,
    /// Fit arcs to straight runs at export within this deviation,
    /// millimetres (functional spec, capability 24). `None` turns fitting
    /// off. `init` writes 0.01. `dc-gcode`'s arc fitter reads it at
    /// export.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub arc_fit_tolerance_mm: Option<f64>,
    /// The material block.
    pub stock: Stock,
    /// Where the machine's work zero sits relative to the stock.
    pub origin: MachineOrigin,
    /// The clearance, tool-change and park heights (functional spec,
    /// capability 33). Each is optional; unset, the program is as before
    /// format version 12.
    pub heights: Heights,
    /// Tools embedded in the project (ADR-0002).
    pub tools: Vec<Tool>,
    /// Machining operations, in cutting order.
    pub operations: Vec<Operation>,
    /// Holding tabs placed on the outlines of instances (ADR-0005).
    /// Every enabled Profile that cuts a tab's outline rises over it.
    pub tabs: Vec<PlacedTab>,
    /// Tabs on the outlines of models and drawn shapes, in a two-sided
    /// project (two-sided functional spec, capability 163;
    /// twins-and-through, capability 233): bridges both sides leave, a
    /// model's by its surface operations, a drawn shape's by its
    /// Profiles. Absent from the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_tabs: Vec<ModelTab>,
    /// The Design Tree's groups (format 29; phase 5 functional spec,
    /// capability 99). An instance names its group; a group holds no
    /// list of its own. Empty for a migrated project.
    pub groups: Vec<Group>,
    /// Placed copies of definitions, in the Design Tree's order, which
    /// is also the drawing order.
    pub instances: Vec<FeatureInstance>,
    /// Pictures placed on the stock (format 27; functional spec,
    /// capability 46), each carved by the Photo V-Carves that name it.
    /// Empty for a project made from a drawing and for a migrated one.
    pub bitmaps: Vec<Bitmap>,
    /// The models (format 33; phase 7 functional spec, capability 135):
    /// meshes and heightmaps, embedded, each placed by the instances of
    /// the definition that names it. Empty for a migrated project.
    pub models: Vec<Model>,
    /// The bundled post-processor definition version and the user's
    /// settings for it (ADR-0004).
    pub post_processor: PostProcessorRef,
    /// Canonical shapes, keyed by id. Last in the file, since it is the
    /// bulk of it and rarely edited by hand.
    pub definitions: BTreeMap<DefinitionId, FeatureDefinition>,
}

impl Project {
    /// The id of every tab, a Profile's and a model's: one id space
    /// ([`ModelTab::id`]), so a new tab's id is free in both lists.
    pub fn tab_ids(&self) -> impl Iterator<Item = &TabId> {
        self.tabs
            .iter()
            .map(|tab| &tab.id)
            .chain(self.model_tabs.iter().map(|tab| &tab.id))
    }
}

/// Heights the program moves to between parts, at a tool change and at
/// the end (`docs/specs/phase-2/design.md`, "Phase 2 addendum
/// (#73)", A7). After VCarve's Material Setup ("Rapid Z Gaps above
/// Material", "Home / Start Position") and Fusion's clearance and retract
/// heights. Every field is `None` until the user sets it, and a project
/// with all three unset exports what it did before they existed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heights {
    /// Above the stock top, millimetres: the height of links between parts
    /// (feature instances) within an operation, between operations, at a
    /// tool change and at the end. Each operation's `safe_z_mm` stays the
    /// retract between passes of one part. At least every enabled
    /// operation's `safe_z_mm`.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub clearance_mm: Option<f64>,
    /// Machine Z, millimetres (written in the program's units), that
    /// `G53 G0 Z…` lifts to before every tool-change stop and at the end
    /// of every program. Below 0, since grblHAL and GRBL home Z to a
    /// negative machine position, and only on a definition whose
    /// `work_coordinates.machine_command` is set. Needs a homed machine.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub tool_change_machine_z_mm: Option<f64>,
    /// Where the program ends in XY, project coordinates: the bit rises to
    /// the clearance height, rapids here, then makes the machine-Z lift if
    /// set. VCarve's Home position without its Z.
    #[serde(deserialize_with = "Option::deserialize")]
    pub park: Option<ParkXy>,
}

impl Heights {
    /// All three unset, as `init` writes them and the version 12
    /// migration adds them.
    #[must_use]
    pub const fn unset() -> Self {
        Self {
            clearance_mm: None,
            tool_change_machine_z_mm: None,
            park: None,
        }
    }
}

/// A point in project space, millimetres (Y-up): where a program parks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParkXy {
    /// X, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub x_mm: f64,
    /// Y, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub y_mm: f64,
}

/// Display units for the CLI and new projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    /// Millimetres.
    Mm,
    /// Inches.
    Inch,
}

/// The stock block, millimetres. It occupies
/// `[0, width_mm] × [0, height_mm] × [0, thickness_mm]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stock {
    /// Extent along X, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub width_mm: f64,
    /// Extent along Y, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub height_mm: f64,
    /// Extent along Z, millimetres. The material bottom is Z = 0. `None`
    /// until the user measures the material; like a feed, it is never
    /// defaulted, and validation reports it as an error until set.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub thickness_mm: Option<f64>,
    /// How many sides it is cut from, and how it is turned over between
    /// them (two-sided functional spec, capability 155). Absent from the
    /// file when [`Sides::One`].
    #[serde(default, skip_serializing_if = "Sides::is_one")]
    pub sides: Sides,
}

/// Where the machine's work zero sits relative to the stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineOrigin {
    /// XY zero.
    pub xy: OriginXy,
    /// Z zero.
    pub z: OriginZ,
}

/// XY work zero, relative to the stock footprint (Y-up). Saved as a plain
/// string, except `Custom`, which is `{ "custom": { "x_mm": …, "y_mm": … } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OriginXy {
    /// The stock corner at (0, 0).
    BottomLeft,
    /// The stock corner at (width, 0).
    BottomRight,
    /// The stock corner at (0, height).
    TopLeft,
    /// The stock corner at (width, height).
    TopRight,
    /// The centre of the stock footprint. Saved as `"center"`; a file
    /// that says `"centre"` (format 33 and earlier wrote it) reads the
    /// same.
    #[serde(rename = "center", alias = "centre")]
    Centre,
    /// An arbitrary point in project space.
    Custom {
        /// X, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        x_mm: f64,
        /// Y, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        y_mm: f64,
    },
}

impl OriginXy {
    /// Where this work zero is in project space on `stock`, mm (Y-up):
    /// the point a program's X0 Y0 is written from.
    #[must_use]
    pub fn point_mm(&self, stock: &Stock) -> Point {
        match *self {
            Self::BottomLeft => Point::new(0.0, 0.0),
            Self::BottomRight => Point::new(stock.width_mm, 0.0),
            Self::TopLeft => Point::new(0.0, stock.height_mm),
            Self::TopRight => Point::new(stock.width_mm, stock.height_mm),
            Self::Centre => Point::new(stock.width_mm / 2.0, stock.height_mm / 2.0),
            Self::Custom { x_mm, y_mm } => Point::new(x_mm, y_mm),
        }
    }
}

/// Z work zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginZ {
    /// Top face of the stock (Z = thickness in project space).
    StockTop,
    /// Bottom face of the stock (Z = 0 in project space).
    StockBottom,
}

/// A canonical, untransformed shape shared by one or more instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureDefinition {
    /// This definition's id; equals its key in [`Project::definitions`].
    pub id: DefinitionId,
    /// Display name.
    pub name: String,
    /// How the outline was made, for a shape drawn in the app with sizes
    /// or curves to keep (format 29, ADR-0006); `None` for a plain
    /// outline, which is every imported one. The app edits a shape by
    /// this and writes `profiles` from it; nothing that cuts reads it.
    #[serde(deserialize_with = "Option::deserialize")]
    pub shape: Option<Shape>,
    /// Outline polylines in definition space, millimetres, Y-up: what is
    /// cut. A model's are its outline seen from above, largest first,
    /// made when the model is added, turned or updated.
    pub profiles: Vec<Polyline>,
    /// The model this definition places (format 33), by its id (`"m1"`);
    /// `None` for a shape. The one optional field a file leaves out when
    /// it is `None`, so a project with no model saves as it did but for
    /// its empty list of models (phase 7 functional spec, capability
    /// 135).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelId>,
}

impl FeatureDefinition {
    /// Whether profile `profile` is the edge of a hole: its first point
    /// is inside an odd number of the definition's other closed
    /// profiles. A model's tab stands on its outer edge, where the cut
    /// round the model is (two-sided functional spec, capability 163);
    /// what is cut in a hole is cut inside the part. `false` for a
    /// profile the definition has not.
    #[must_use]
    pub fn is_hole(&self, profile: usize) -> bool {
        let Some(at) = self
            .profiles
            .get(profile)
            .and_then(|p| p.vertices().first())
            .map(|v| v.point())
        else {
            return false;
        };
        let around = self
            .profiles
            .iter()
            .enumerate()
            .filter(|(k, other)| *k != profile && other.is_closed())
            .filter(|(_, other)| {
                dc_geometry::Contour::new((*other).clone())
                    .is_ok_and(|contour| contour.contains_point(at))
            })
            .count();
        around % 2 == 1
    }
}

/// A placed copy of a feature definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureInstance {
    /// This instance's id.
    pub id: InstanceId,
    /// The definition this instance places.
    pub definition: DefinitionId,
    /// Maps definition space to project space.
    pub transform: Transform,
    /// Display name.
    pub name: String,
    /// Shown in previews. Reserved for the GUI (phase 4): saved and
    /// loaded, but nothing reads it yet, and export cuts a hidden instance
    /// like any other.
    pub visible: bool,
    /// Protected from edits. Reserved for the GUI (phase 4), like
    /// `visible`.
    pub locked: bool,
    /// Construction geometry (format 29; phase 5 functional spec,
    /// capability 100): drawn and snapped to, never cut. Validation
    /// refuses a project whose operation names one.
    pub construction: bool,
    /// The group this instance is filed in (format 29), or `None` at
    /// the Design Tree's top level.
    #[serde(deserialize_with = "Option::deserialize")]
    pub group: Option<GroupId>,
    /// Top of the feature, millimetres above the material bottom. `None`
    /// until the user sets it, and never guessed. An instance of a model
    /// (format 33) needs it and `z_bottom_mm`, top above bottom: the
    /// model's own heights, from 0 at its lowest point to its natural
    /// height, map onto `[z_bottom_mm, z_top_mm]`. On a shape nothing
    /// reads it, and validation checks only its range and that it is not
    /// below `z_bottom_mm`.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub z_top_mm: Option<f64>,
    /// Bottom of the feature, millimetres above the material bottom. `None`
    /// until the user sets it, like `z_top_mm`.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub z_bottom_mm: Option<f64>,
}

/// A group of the Design Tree (format 29; phase 5 functional spec,
/// capability 99). Groups do not nest. Its rows are the instances that
/// name it, in the project's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// This group's id, `g<n>`; unique in the project.
    pub id: GroupId,
    /// Display name.
    pub name: String,
    /// Whether a click on one of its shapes on the Viewport selects them
    /// all (CONTEXT: Group); `false` selects them one at a time.
    pub together: bool,
}

/// A grayscale picture placed on the stock (format 27; functional spec,
/// capability 46). The pixels travel with the project (ADR-0002), as an
/// 8-bit grayscale PNG in base64.
///
/// The footprint is the rectangle from (`x_mm`, `y_mm`), its bottom-left
/// corner in project space (Y-up, ADR-0001), `width_mm` wide and
/// `height_mm` tall. The picture's **top** row lies along the footprint's
/// top edge, `y = y_mm + height_mm`: with `w = width_mm / width_px` and
/// `h = height_mm / height_px`, the pixel of column `i`, row `j` covers
/// `x` from `x_mm + i·w` to `x_mm + (i + 1)·w` and `y` from `y_mm +
/// height_mm − (j + 1)·h` to `y_mm + height_mm − j·h`. Every reader of
/// the pixels places them so; [`Bitmap::pixels`] returns them top row
/// first and nothing flips them.
///
/// A `.dcv` file is untrusted input: [`Bitmap::header`] and
/// [`Bitmap::pixels`] (in `bitmap.rs`) hold the picture to
/// [`crate::MAX_BITMAP_SIDE_PX`] and to 8-bit grayscale before anything is
/// allocated for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bitmap {
    /// This bitmap's id, `b<n>`; unique in the project.
    pub id: BitmapId,
    /// Display name; the picture file's stem by default.
    pub name: String,
    /// The picture's width, pixels: the stored PNG's, which validation
    /// checks. At least 1 and at most [`crate::MAX_BITMAP_SIDE_PX`].
    pub width_px: u32,
    /// The picture's height, pixels, as `width_px`.
    pub height_px: u32,
    /// X of the footprint's bottom-left corner, millimetres, project
    /// space.
    #[serde(deserialize_with = "units_input::mm")]
    pub x_mm: f64,
    /// Y of the footprint's bottom-left corner, millimetres (Y-up).
    #[serde(deserialize_with = "units_input::mm")]
    pub y_mm: f64,
    /// The footprint's width, millimetres, above 0.
    #[serde(deserialize_with = "units_input::mm")]
    pub width_mm: f64,
    /// The footprint's height, millimetres, above 0. `height_mm /
    /// width_mm` is `height_px / width_px` within 1e-6 (validation), so
    /// the picture is never stretched.
    #[serde(deserialize_with = "units_input::mm")]
    pub height_mm: f64,
    /// Shown in previews. Reserved for the GUI, as an instance's.
    pub visible: bool,
    /// Protected from edits. Reserved for the GUI, as an instance's.
    pub locked: bool,
    /// How strongly the picture shows on the Viewport (format 29; phase
    /// 5 functional spec, capability 101), from
    /// [`crate::MIN_BITMAP_OPACITY`] to 1. A display value: a Photo
    /// V-Carve carves the same grooves whatever it is.
    pub opacity_fraction: f64,
    /// The picture: an 8-bit grayscale PNG in base64, standard alphabet,
    /// padded, on one line of the file. Written by DreamCarve's own
    /// encoder, so the same pixels give the same text within one build.
    pub png_base64: String,
}

/// A cutting tool embedded in the project. Feeds, plunge and RPM stay `None`
/// until the user supplies them; export fails without them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// This tool's id.
    pub id: ToolId,
    /// Display name.
    pub name: String,
    /// Who makes the tool, such as `IDC Woodcraft` (format 16). `None`
    /// when unknown; Fusion import copies the file's `vendor`. No program
    /// reads it.
    #[serde(deserialize_with = "Option::deserialize")]
    pub vendor: Option<String>,
    /// The vendor's part number, such as `DC-14` (format 16). `None` when
    /// unknown; Fusion import copies the file's `product-id`, and the
    /// library uses it to tell two tools of one name apart.
    #[serde(deserialize_with = "Option::deserialize")]
    pub product_id: Option<String>,
    /// Tool number, the `<n>` of `T<n>` in programs and of `-T<n>` in
    /// file names (functional spec, capability 21a). `None` means the
    /// tool's 1-based position in [`Project::tools`]. Never 0; validation
    /// rejects two used tools that resolve to the same number.
    #[serde(deserialize_with = "Option::deserialize")]
    pub number: Option<u32>,
    /// Cutter geometry. Named `cutter`, not `kind`, so the file does not
    /// read `"kind": {"kind": ...}` (the variant tag is `kind`).
    pub cutter: ToolKind,
    /// Cutting diameter, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub diameter_mm: f64,
    /// Number of flutes.
    pub flutes: u8,
    /// Cutting feed rate, millimetres per minute.
    #[serde(deserialize_with = "units_input::opt_mm_min")]
    pub feed_mm_min: Option<f64>,
    /// Plunge feed rate, millimetres per minute.
    #[serde(deserialize_with = "units_input::opt_mm_min")]
    pub plunge_mm_min: Option<f64>,
    /// Spindle speed, revolutions per minute.
    #[serde(deserialize_with = "Option::deserialize")]
    pub rpm: Option<u32>,
    /// Default depth per pass, millimetres.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub step_down_mm: Option<f64>,
    /// Default step-over as a fraction of the diameter, in (0, 1].
    #[serde(deserialize_with = "Option::deserialize")]
    pub step_over_fraction: Option<f64>,
}

/// Cutter geometry. Saved as a plain string, except `VBit`, which is
/// `{ "v_bit": { "included_angle_deg": … } }`, and `TaperedBallNose`
/// (format 28), which is `{ "tapered_ball_nose": { … } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ToolKind {
    /// Flat end mill.
    EndMill,
    /// Ball-nose end mill.
    BallNose,
    /// V-bit with the given included angle.
    VBit {
        /// Included angle of the V, degrees.
        included_angle_deg: f64,
    },
    /// Engraving bit.
    Engraver,
    /// Twist drill. Phase 2 drills with any cutter; the kind drives
    /// warnings and Fusion import only.
    Drill,
    /// A tapered ball nose (format 28): a cone of half-angle
    /// `taper_angle_deg` capped by a ball of diameter `tip_diameter_mm`,
    /// its width capped by the tool's `diameter_mm`, the cutting diameter.
    /// Saved as `{ "tapered_ball_nose": { "tip_diameter_mm": 0.762,
    /// "taper_angle_deg": 6.7, "flute_length_mm": 19.05 } }`; every field
    /// is written, `null` when unset, as a tool's feeds are. The derived
    /// values are [`Tool::tip_radius_mm`], [`Tool::cutting_height_mm`] and
    /// [`Tool::cut_radius_mm`].
    TaperedBallNose {
        /// The ball's diameter, `2ρ`, mm. Above 0 and below the tool's
        /// `diameter_mm`.
        #[serde(deserialize_with = "units_input::opt_mm")]
        tip_diameter_mm: Option<f64>,
        /// The taper **per side**, degrees from the axis: half the
        /// included angle, as Fusion's `TA` and the catalogues give it.
        /// In (0, 45].
        #[serde(deserialize_with = "Option::deserialize")]
        taper_angle_deg: Option<f64>,
        /// The fluted length from the tip, mm: past it the shank rubs.
        /// Finite and above the height where the ball meets the cone.
        #[serde(deserialize_with = "units_input::opt_mm")]
        flute_length_mm: Option<f64>,
    },
}

impl ToolKind {
    /// Whether the cutter cuts its full diameter at every depth, as a flat
    /// end mill does. Profile and Pocket offset the path by half the
    /// diameter, which is right only for such a cutter. An engraving
    /// bit usually narrows to a point, and its kind carries no shape, so it
    /// is not; nor is a drill, whose tip is a cone.
    #[must_use]
    pub const fn is_flat(&self) -> bool {
        matches!(self, Self::EndMill)
    }

    /// The cutter in words, with its article, as messages name it.
    #[must_use]
    pub const fn describe(&self) -> &'static str {
        match self {
            Self::EndMill => "an end mill",
            Self::BallNose => "a ball-nose bit",
            Self::VBit { .. } => "a V-bit",
            Self::Engraver => "an engraving bit",
            Self::Drill => "a drill",
            Self::TaperedBallNose { .. } => "a tapered ball nose",
        }
    }
}

/// A machining operation: Profile, Pocket, Drill, Bore, Engrave, V-Carve,
/// Inlay, Photo V-Carve, Surface Rough or Surface Finish. Tagged by `kind` in the file, so each one reads
/// as a flat object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Operation {
    /// Cut along closed outlines.
    Profile(ProfileOp),
    /// Clear the inside of closed outlines.
    Pocket(PocketOp),
    /// Plunge at the centre of circular outlines.
    Drill(DrillOp),
    /// Cut circular outlines bigger than the tool to size along a helix
    /// (format 18).
    Bore(BoreOp),
    /// Trace open or closed paths with the tool centre on the line.
    Engrave(EngraveOp),
    /// Carve closed outlines along their medial lines with a V-bit
    /// (format 20).
    VCarve(VCarveOp),
    /// Cut a V-bit inlay of closed outlines: the female pocket on the stock
    /// and the male plug on its own board (format 22; both boards since
    /// format 25).
    Inlay(InlayOp),
    /// Carve a picture as parallel V-bit grooves whose depth follows its
    /// darkness (format 27).
    PhotoVCarve(PhotoVCarveOp),
    /// Clear the stock above models in level steps, leaving a skin for
    /// the finish (format 33).
    SurfaceRough(SurfaceRoughOp),
    /// Follow the surface of models with the tool's own shape (format
    /// 33).
    SurfaceFinish(SurfaceFinishOp),
}

/// A stop after an operation (stop-after spec, capability 238): its
/// side's program ends after the operation, and the operations that
/// follow start a new one, the stock where it is. In the file
/// `"stop_after": { "note": "…" }`, the note left out when empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopAfter {
    /// What to do at the stop ("Pin the stock through the four holes"),
    /// at most [`STOP_NOTE_MAX_CHARS`] characters on one line; may be
    /// empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// The longest stop note, in characters: as long as any name a program
/// writes in a comment.
pub const STOP_NOTE_MAX_CHARS: usize = 64;

/// Whether a length is exactly 0, positive or negative: what a file
/// leaves out of a field that is 0 by default. Any other value, however
/// small, is written, so a file reads back as the project it was.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_zero_mm(value_mm: &f64) -> bool {
    value_mm.classify() == std::num::FpCategory::Zero
}

/// `$value` of the operation inside `$operation`, whatever its kind,
/// bound to `$op`: for a field every kind has. One arm per kind, so a new
/// kind without the field does not compile.
macro_rules! each_kind {
    ($operation:expr, $op:ident => $value:expr) => {
        match $operation {
            Operation::Profile($op) => $value,
            Operation::Pocket($op) => $value,
            Operation::Drill($op) => $value,
            Operation::Bore($op) => $value,
            Operation::Engrave($op) => $value,
            Operation::VCarve($op) => $value,
            Operation::Inlay($op) => $value,
            Operation::PhotoVCarve($op) => $value,
            Operation::SurfaceRough($op) => $value,
            Operation::SurfaceFinish($op) => $value,
        }
    };
}

/// The depth a cut set `depth_mm` deep is made to in stock `thickness_mm`
/// thick, millimetres below the stock top (the maintainer's decision,
/// 2026-11-24; PureCutCNC's vertical overcut). A depth that reaches the
/// stock bottom is a **through cut**: it goes `allowance_mm`, the
/// operation's through-cut allowance, below the bottom, so that the part
/// comes free whatever the stock's real thickness and the Z zero are out
/// by. A depth short of the bottom is the cut's own. So is one already at
/// the allowance, to the last bit, and one past it, which every generator
/// refuses (S1).
///
/// The allowance was a limit and nothing more: a depth equal to the
/// thickness cut to the bottom exactly and left a skin, and going through
/// meant typing the thickness plus the allowance. A file that does so
/// cuts what it cut.
#[must_use]
pub fn through_cut_depth_mm(depth_mm: f64, thickness_mm: f64, allowance_mm: f64) -> f64 {
    let through_mm = thickness_mm + allowance_mm;
    if depth_mm < thickness_mm - EPS_MM || depth_mm >= through_mm - EPS_MM {
        depth_mm
    } else {
        through_mm
    }
}

impl Operation {
    /// This operation's id.
    pub fn id(&self) -> &OperationId {
        each_kind!(self, op => &op.id)
    }

    /// This operation's display name.
    pub fn name(&self) -> &str {
        each_kind!(self, op => &op.name)
    }

    /// Whether the operation is included in export.
    pub fn enabled(&self) -> bool {
        each_kind!(self, op => op.enabled)
    }

    /// The side of a two-sided project the operation cuts from;
    /// [`Face::Top`] in a project with one side.
    #[must_use]
    pub fn face(&self) -> Face {
        each_kind!(self, op => op.face)
    }

    /// The operation on `face`, with every other setting as it was
    /// (two-sided functional spec, acceptance 195).
    #[must_use]
    pub fn with_face(mut self, face: Face) -> Self {
        each_kind!(&mut self, op => op.face = face);
        self
    }

    /// The operation this one is the twin of, if any (capability 188).
    #[must_use]
    pub fn twin(&self) -> Option<&OperationId> {
        each_kind!(self, op => op.twin.as_ref())
    }

    /// The operation naming `twin` as its twin, every other setting as it
    /// was.
    #[must_use]
    pub fn with_twin(mut self, twin: Option<OperationId>) -> Self {
        each_kind!(&mut self, op => op.twin = twin);
        self
    }

    /// The operation under the id `id`, every other setting as it was.
    #[must_use]
    pub fn with_id(mut self, id: OperationId) -> Self {
        each_kind!(&mut self, op => op.id = id);
        self
    }

    /// The operation enabled or not, every other setting as it was.
    #[must_use]
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        each_kind!(&mut self, op => op.enabled = enabled);
        self
    }

    /// The stop after the operation, if it has one (stop-after spec,
    /// capability 238): its program ends after it.
    #[must_use]
    pub fn stop_after(&self) -> Option<&StopAfter> {
        each_kind!(self, op => op.stop_after.as_ref())
    }

    /// The operation with `stop` as its stop after, every other setting
    /// as it was.
    #[must_use]
    pub fn with_stop_after(mut self, stop: Option<StopAfter>) -> Self {
        each_kind!(&mut self, op => op.stop_after = stop);
        self
    }

    /// *Past the edge line* of a surface operation, millimetres
    /// ([`SurfaceRoughOp::past_edge_mm`]); `None` for every other kind,
    /// which has no such setting.
    #[must_use]
    pub fn past_edge_mm(&self) -> Option<f64> {
        match self {
            Self::SurfaceRough(op) => Some(op.past_edge_mm),
            Self::SurfaceFinish(op) => Some(op.past_edge_mm),
            Self::Profile(_)
            | Self::Pocket(_)
            | Self::Drill(_)
            | Self::Bore(_)
            | Self::Engrave(_)
            | Self::VCarve(_)
            | Self::Inlay(_)
            | Self::PhotoVCarve(_) => None,
        }
    }

    /// The tool the operation cuts with.
    pub fn tool(&self) -> &ToolId {
        each_kind!(self, op => &op.tool)
    }

    /// The tools the operation cuts with, in the order it cuts with them
    /// (format 20, capability 40): a V-Carve's or an Inlay's clearing
    /// passes' tools, in list order, then its own; every other operation's
    /// one tool. An Inlay's cut-out tool comes last (format 23); it
    /// cuts on the male board ([`Self::board_run_tools`]).
    pub fn run_tools(&self) -> Vec<&ToolId> {
        let clearing = match self {
            Self::VCarve(op) => op.clearing.as_slice(),
            Self::Inlay(op) => op.clearing.as_slice(),
            Self::Profile(_)
            | Self::Pocket(_)
            | Self::Drill(_)
            | Self::Bore(_)
            | Self::Engrave(_)
            | Self::PhotoVCarve(_)
            | Self::SurfaceRough(_)
            | Self::SurfaceFinish(_) => &[],
        };
        let cut_out = match self {
            Self::Inlay(op) => op.cut_out.as_ref().map(|c| &c.tool),
            _ => None,
        };
        clearing
            .iter()
            .map(|pass| &pass.tool)
            .chain(std::iter::once(self.tool()))
            .chain(cut_out)
            .collect()
    }

    /// The tools the operation cuts with on `board`, in the order it cuts
    /// with them there: on the female board (the stock) every
    /// operation's [`Self::run_tools`] but an Inlay's cut-out; on the male
    /// board an Inlay's clearing passes, its V-bit and its cut-out, when
    /// its male is cut ([`InlayOp::cuts_male`]), and nothing else.
    pub fn board_run_tools(&self, board: Board) -> Vec<&ToolId> {
        match (board, self) {
            (Board::Female, Self::Inlay(op)) => op
                .clearing
                .iter()
                .map(|pass| &pass.tool)
                .chain(std::iter::once(&op.tool))
                .collect(),
            (Board::Female, _) => self.run_tools(),
            (Board::Male, Self::Inlay(op)) if op.cuts_male() => self.run_tools(),
            (Board::Male, _) => Vec::new(),
        }
    }

    /// The instances the operation machines. None for a Photo V-Carve
    /// (format 27): it carves a bitmap, [`PhotoVCarveOp::image`], which is
    /// not an instance.
    pub fn targets(&self) -> &[InstanceId] {
        match self {
            Self::Profile(op) => &op.targets,
            Self::Pocket(op) => &op.targets,
            Self::Drill(op) => &op.targets,
            Self::Bore(op) => &op.targets,
            Self::Engrave(op) => &op.targets,
            Self::VCarve(op) => &op.targets,
            Self::Inlay(op) => &op.targets,
            Self::PhotoVCarve(_) => &[],
            Self::SurfaceRough(op) => &op.targets,
            Self::SurfaceFinish(op) => &op.targets,
        }
    }

    /// Retract height above the stock top, millimetres.
    pub fn safe_z_mm(&self) -> f64 {
        each_kind!(self, op => op.safe_z_mm)
    }

    /// Final depth as set: for a Profile, Pocket, Drill, Bore or Engrave
    /// the choice (a number below the face cut from, Through, Leave or To
    /// the middle; format 34), `None` until set. A V-Carve has no depth
    /// of its own: with a flat depth it is the start depth plus the flat
    /// depth, the deepest it cuts; without one, its depth follows from
    /// the shapes, so `None`, which is not an unset value. A countersink
    /// Drill's depth follows from its tool's angle, so it is `None` too,
    /// whatever its `depth_mm` holds (format 21; see
    /// [`crate::countersink_depth_mm`]). An Inlay's is the deepest it
    /// cuts below the stock top, its female's `depth_mm` (format 22; the
    /// male is cut on its own board, [`InlayOp::engagement_mm`]), `None`
    /// until set. A Photo V-Carve's is its start depth plus its
    /// `max_depth_mm`, where its darkest pixels are carved (format 27),
    /// `None` until that is set. A Surface Rough and a Surface Finish
    /// have none (format 33): they cut to their models, so `None`, which
    /// is not an unset value. The last five are always numbers.
    pub fn depth(&self) -> Option<Depth> {
        match self {
            Self::Profile(op) => op.depth,
            Self::Pocket(op) => op.depth,
            Self::Drill(op) if op.cycle.is_countersink() => None,
            Self::Drill(op) => op.depth,
            Self::Bore(op) => op.depth,
            Self::Engrave(op) => op.depth,
            Self::VCarve(op) => op.flat_depth_mm.map(|f| Depth::Mm(op.start_depth_mm + f)),
            Self::Inlay(op) => op.engagement_mm(Board::Female).map(Depth::Mm),
            Self::PhotoVCarve(op) => op.max_depth_mm.map(|d| Depth::Mm(op.start_depth_mm + d)),
            Self::SurfaceRough(_) | Self::SurfaceFinish(_) => None,
        }
    }

    /// How far below the stock bottom a through cut goes, and the most
    /// any cut may, millimetres (S1). A Surface Rough and a Surface
    /// Finish have no such setting (format 33) and never cut below the
    /// stock bottom: 0.
    pub fn through_cut_allowance_mm(&self) -> f64 {
        match self {
            Self::Profile(op) => op.through_cut_allowance_mm,
            Self::Pocket(op) => op.through_cut_allowance_mm,
            Self::Drill(op) => op.through_cut_allowance_mm,
            Self::Bore(op) => op.through_cut_allowance_mm,
            Self::Engrave(op) => op.through_cut_allowance_mm,
            Self::VCarve(op) => op.through_cut_allowance_mm,
            Self::Inlay(op) => op.through_cut_allowance_mm,
            Self::PhotoVCarve(op) => op.through_cut_allowance_mm,
            Self::SurfaceRough(_) | Self::SurfaceFinish(_) => 0.0,
        }
    }

    /// The depth the operation cuts to in `stock`, millimetres below the
    /// face it is cut from: for a Profile, a Pocket, an Engrave, a Bore
    /// or a plain Drill, its depth resolved from the stock
    /// ([`resolve_depth_mm`], S32: a plain depth that reaches the far
    /// face is the through cut's, [`through_cut_depth_mm`]); for the
    /// others, [`Self::depth`]'s number. `None` where nothing resolves:
    /// unset, a choice with the thickness unset, To the middle with one
    /// side. Every reader of a final depth comes through here.
    #[must_use]
    pub fn cut_depth_mm(&self, stock: &Stock) -> Option<f64> {
        let depth = self.depth()?;
        match self {
            Self::Profile(_)
            | Self::Pocket(_)
            | Self::Drill(_)
            | Self::Bore(_)
            | Self::Engrave(_) => resolve_depth_mm(
                Some(depth),
                stock.thickness_mm,
                stock.sides.is_two(),
                self.through_cut_allowance_mm(),
            )
            .ok(),
            Self::VCarve(_)
            | Self::Inlay(_)
            | Self::PhotoVCarve(_)
            | Self::SurfaceRough(_)
            | Self::SurfaceFinish(_) => depth.mm(),
        }
    }

    /// The operation's kind as the file tags it: `profile`, `pocket`,
    /// `drill`, `bore`, `engrave`, `v_carve`, `inlay`, `photo_v_carve`,
    /// `surface_rough` or `surface_finish`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Profile(_) => "profile",
            Self::Pocket(_) => "pocket",
            Self::Drill(_) => "drill",
            Self::Bore(_) => "bore",
            Self::Engrave(_) => "engrave",
            Self::VCarve(_) => "v_carve",
            Self::Inlay(_) => "inlay",
            Self::PhotoVCarve(_) => "photo_v_carve",
            Self::SurfaceRough(_) => "surface_rough",
            Self::SurfaceFinish(_) => "surface_finish",
        }
    }
}

/// A Surface Rough operation (format 33; `docs/specs/phase-7/
/// functional.md`, capability 143): clears the stock above its models in
/// level steps, each level through the Pocket code, leaving the models
/// standing with a skin for the finish. It has no depth and no
/// through-cut allowance: it cuts to its models and never below the
/// stock bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceRoughOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances of models, cut as one surface.
    pub targets: Vec<InstanceId>,
    /// The tool to cut with: an end mill is usual, a ball nose accepted.
    pub tool: ToolId,
    /// The height of each level, millimetres; overrides
    /// [`Tool::step_down_mm`].
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub step_down_mm: Option<f64>,
    /// Step-over between the passes of a level as a fraction of the tool
    /// diameter, in (0, 1]; overrides [`Tool::step_over_fraction`].
    #[serde(deserialize_with = "Option::deserialize")]
    pub step_over_fraction: Option<f64>,
    /// Offset rings or raster lines, as a Pocket's; a raster's angle is
    /// in it.
    pub clearance: ClearanceStrategy,
    /// Climb or conventional milling.
    pub direction: CutDirection,
    /// One hollow at a time, or one level everywhere.
    pub order: SurfaceOrder,
    /// The skin left on the models' sides, millimetres, 0 or more.
    #[serde(deserialize_with = "units_input::mm")]
    pub leave_radial_mm: f64,
    /// The skin left above the models, millimetres, 0 or more.
    #[serde(deserialize_with = "units_input::mm")]
    pub leave_axial_mm: f64,
    /// How each level is reached, as a Pocket's.
    pub entry: Entry,
    /// Where the operation cuts (capability 145).
    pub boundary: Boundary,
    /// *Past the edge line*: how far below the edge line the cut goes
    /// round the models, millimetres (two-sided functional spec,
    /// capability 162). Negative stops short of it. Read with the
    /// boundary [`Boundary::ToModelEdge`] in a two-sided project only,
    /// and an error anywhere else unless it is 0. Absent from the file
    /// when 0.
    #[serde(
        default,
        deserialize_with = "units_input::mm",
        skip_serializing_if = "is_zero_mm"
    )]
    pub past_edge_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
    /// Rest roughing (rest-rough functional spec, capability 224; format
    /// 34): an earlier enabled Surface Rough with the same targets on the
    /// same side, whose leftover this one cuts with its own smaller
    /// tool. Absent from the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest_of: Option<OperationId>,
}

/// A Surface Finish operation (format 33; phase 7 functional spec,
/// capability 144): follows its models' surface with the tool's own
/// shape, so the cutter touches the surface and never enters it. No
/// depth and no through-cut allowance, as a [`SurfaceRoughOp`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceFinishOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances of models, cut as one surface.
    pub targets: Vec<InstanceId>,
    /// The tool to cut with: a ball nose, a tapered ball nose, an end
    /// mill or a V-bit, each cut with its true shape.
    pub tool: ToolId,
    /// How the passes are laid.
    pub strategy: FinishStrategy,
    /// The height of the ridge a ball-ended tool leaves between passes,
    /// millimetres: above 0 and below the ball's radius. Set, it sets the
    /// spacing; `None` spaces by the stepover.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub scallop_height_mm: Option<f64>,
    /// The spacing of the passes as a fraction of the tool diameter, in
    /// (0, 1], where `scallop_height_mm` does not set it; overrides
    /// [`Tool::step_over_fraction`].
    #[serde(deserialize_with = "Option::deserialize")]
    pub step_over_fraction: Option<f64>,
    /// Waterline: the height between rings, millimetres; overrides
    /// [`Tool::step_down_mm`].
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub step_down_mm: Option<f64>,
    /// Parallel: the direction of the passes, degrees counter-clockwise
    /// from +X (Y-up).
    pub angle_deg: f64,
    /// Conventional, climb, or (Parallel) both ways.
    pub direction: FinishDirection,
    /// Material left on the surface for a second, finer finish,
    /// millimetres, 0 or more.
    #[serde(deserialize_with = "units_input::mm")]
    pub leave_mm: f64,
    /// Cut only where the surface is at least this steep, degrees from 0
    /// (flat) to 90 (vertical); `None` is no lower limit.
    #[serde(deserialize_with = "Option::deserialize")]
    pub slope_min_deg: Option<f64>,
    /// Cut only where the surface is at most this steep, degrees, as
    /// `slope_min_deg`; `None` is no upper limit.
    #[serde(deserialize_with = "Option::deserialize")]
    pub slope_max_deg: Option<f64>,
    /// Waterline: add rings where the surface is shallow.
    pub adaptive: bool,
    /// One pass along the walls and over the floors Surface Rough left
    /// at their final level, before the surface is followed (capability
    /// 146); `None` is off.
    #[serde(deserialize_with = "Option::deserialize")]
    pub cleanup: Option<Cleanup>,
    /// Where the operation cuts (capability 145).
    pub boundary: Boundary,
    /// *Past the edge line*: how far below the edge line the cut goes
    /// round the models, millimetres (two-sided functional spec,
    /// capability 162). Negative stops short of it. Read with the
    /// boundary [`Boundary::ToModelEdge`] in a two-sided project only,
    /// and an error anywhere else unless it is 0. Absent from the file
    /// when 0.
    #[serde(
        default,
        deserialize_with = "units_input::mm",
        skip_serializing_if = "is_zero_mm"
    )]
    pub past_edge_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
}

/// Where a surface operation cuts (format 33; phase 7 functional spec,
/// capability 145). Saved as `"to_model_edge"`, `"around_model"`,
/// `"whole_stock"`, or
/// `{ "shapes": { "within": ["i3"], "keep_out": [] } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Boundary {
    /// *To the model's edge*, the default (the maintainer's decision of
    /// 2026-12-06): over the models' outline and the same margin round
    /// it as [`Boundary::AroundModel`], but outside the outline no lower
    /// than the models' rim. There the surface continues at the height
    /// the models have, seen from above, at the nearest point of their
    /// outline, so a model with upright sides has nothing cut round it,
    /// one with a rounded edge is cut round down to its widest line, and
    /// cutting it out of the stock is left to a Profile.
    ToModelEdge,
    /// *Around the model, down to its base*: over the models' outline
    /// and a margin round it for the tool, the margin cut down to the
    /// operation's floor, the models' own bottom.
    AroundModel,
    /// Over the whole stock.
    WholeStock,
    /// Inside closed shapes of the Design step, and out of others.
    Shapes {
        /// Instances whose closed outlines, united, are where it cuts.
        within: Vec<InstanceId>,
        /// Instances whose closed outlines stay at the stock top.
        keep_out: Vec<InstanceId>,
    },
}

impl Boundary {
    /// True for the two boundaries that follow the models' outline with
    /// a margin for the tool: *To the model's edge* and *Around the
    /// model, down to its base*. They cut the same plan and differ in
    /// how low the margin is cut.
    #[must_use]
    pub fn follows_outline(&self) -> bool {
        matches!(self, Self::ToModelEdge | Self::AroundModel)
    }

    /// The instances the boundary names, with whether each is one to
    /// keep out of: `within` first, then `keep_out`. None for the two
    /// boundaries that name no shape.
    pub fn shapes(&self) -> impl Iterator<Item = (&InstanceId, bool)> {
        let (within, keep_out): (&[InstanceId], &[InstanceId]) = match self {
            Self::ToModelEdge | Self::AroundModel | Self::WholeStock => (&[], &[]),
            Self::Shapes { within, keep_out } => (within, keep_out),
        };
        within
            .iter()
            .map(|id| (id, false))
            .chain(keep_out.iter().map(|id| (id, true)))
    }
}

/// How a Surface Finish lays its passes (capability 144). Saved as
/// `"parallel"`, `"waterline"` or `"constant_scallop"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishStrategy {
    /// Straight passes at an angle, rising and falling over the surface.
    Parallel,
    /// Level rings round the model, best on steep sides.
    Waterline,
    /// Passes spaced so the ridges between them are as high on slopes as
    /// on flats.
    ConstantScallop,
}

/// Which way a Surface Finish's passes run (capability 144).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishDirection {
    /// Conventional milling.
    Conventional,
    /// Climb milling.
    Climb,
    /// Parallel: alternate passes in opposite directions, which halves
    /// the travel.
    BothWays,
}

/// The order a Surface Rough clears in (capability 143).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceOrder {
    /// One hollow to its bottom before the next.
    ByArea,
    /// One level everywhere before the next.
    ByLevel,
}

/// What a Surface Finish's cleanup passes cut (capability 146).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cleanup {
    /// A pass along the walls of the terraces.
    pub walls: bool,
    /// A pass over the floors of the terraces.
    pub floors: bool,
}

/// A Photo V-Carve operation (format 27; `docs/specs/phase-3/
/// functional.md`, capability 47, after VCarve's Photo V-Carve toolpath
/// and RasterCarve's documented behaviour): carves one bitmap as parallel
/// V-bit grooves, each as deep as the picture is dark under it, up to
/// `max_depth_mm`. It has no targets: `image` names the bitmap, whose
/// footprint is where it cuts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhotoVCarveOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// The bitmap to carve, by its id (`"b1"`).
    pub image: BitmapId,
    /// The tool to carve with: a V-bit.
    pub tool: ToolId,
    /// How deep the darkest pixels are carved, millimetres below the
    /// start plane (VCarve "Max Carving Depth"). `None` until set; never
    /// defaulted.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub max_depth_mm: Option<f64>,
    /// The start plane, millimetres below the stock top, 0 or more, as a
    /// V-Carve's (capability 41).
    #[serde(deserialize_with = "units_input::mm")]
    pub start_depth_mm: f64,
    /// The user's statement that another program has cleared the start
    /// plane over the picture's footprint, as a V-Carve's.
    pub start_plane_cleared_externally: bool,
    /// The grooves' direction, degrees from the X axis, in [0, 180).
    pub line_angle_deg: f64,
    /// The distance between grooves as a fraction of a groove's width at
    /// `max_depth_mm`, above 0. Below 1 the grooves overlap, a warning.
    pub line_spacing_fraction: f64,
    /// One set of grooves, or a second across the first.
    pub strategy: PhotoStrategy,
    /// Carve the light pixels deep instead of the dark ones, for a dark
    /// wood.
    pub invert: bool,
    /// How far apart along a groove the picture is sampled, millimetres,
    /// above 0. `init` writes 0.25.
    #[serde(deserialize_with = "units_input::mm")]
    pub sample_mm: f64,
    /// How high above the start plane the bit lifts to step over to the
    /// next groove, millimetres, above 0. `init` writes 1.
    #[serde(deserialize_with = "units_input::mm")]
    pub stepover_retract_mm: f64,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
}

/// How a Photo V-Carve lays its grooves (capability 47; VCarve "Raster"
/// and "Hatch"). Saved as the plain string `"raster"` or `"hatch"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoStrategy {
    /// One set of parallel grooves at `line_angle_deg`. `init` writes
    /// this.
    Raster,
    /// A second set across the first.
    Hatch,
}

/// The order an operation visits its shapes and passes (functional spec,
/// capability 11). Changes the order of cuts, never which cuts are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachiningOrder {
    /// Each shape is cut to its full depth before the next.
    FullDepthFirst,
    /// Each pass is cut across every shape before the next, deeper pass.
    PassFirst,
}

/// How an operation divides its depth into passes (format 32; the
/// maintainer's request, 2026-11-29: "Even steps for depths"; phase 1
/// design spec, "Algorithms → Profile contour", step 5). Saved as
/// `"even"` or `"full_steps_first"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepthPasses {
    /// The fewest passes no deeper than the step-down, all the same
    /// depth: 12 mm at 4.5 mm per pass is three passes of 4 mm. A new
    /// operation's (`init`, the app's *Add*).
    Even,
    /// Full step-downs, and what is left over last: 12 mm at 4.5 mm per
    /// pass is 4.5, 9 and 12, the last pass 3 mm. Every operation before
    /// format 32 cut so, and migration keeps it.
    FullStepsFirst,
}

/// How the tool reaches each pass depth (functional spec, capability 16).
/// Saved as `"plunge"`, or as a one-key object for the variants with
/// values: `{ "ramp": { "angle_deg": 15.0 } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Entry {
    /// Straight down at the plunge rate.
    Plunge,
    /// A zigzag ramp in removed material (Pocket, Inside and Outside
    /// Profile) or along the cut path (On line Profile).
    Ramp {
        /// Descent angle from the horizontal, degrees, in (0, 45].
        angle_deg: f64,
    },
    /// A helix in removed material. Pocket and Inside or Outside Profile
    /// only: an On line Profile removes nothing but its kerf.
    Helix {
        /// Helix diameter as a fraction of the tool diameter, in (0, 1].
        diameter_fraction: f64,
        /// Descent angle from the horizontal, degrees, in (0, 45].
        angle_deg: f64,
    },
}

/// A lead-in arc tangent to the cut, and optionally the matching lead-out
/// (functional spec, capability 17).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lead {
    /// Arc radius, millimetres, greater than 0.
    #[serde(deserialize_with = "units_input::mm")]
    pub radius_mm: f64,
    /// Arc sweep, degrees, in (0, 180]. `init` writes 90.
    pub sweep_deg: f64,
    /// Add the matching exit arc.
    pub lead_out: bool,
    /// Distance to continue past the start point before leading out,
    /// millimetres, 0 or more.
    #[serde(deserialize_with = "units_input::mm")]
    pub overcut_mm: f64,
}

/// Corner relief for internal corners a round tool cannot reach
/// (functional spec, capability 18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CornerRelief {
    /// No relief.
    None,
    /// A notch along the corner's bisector.
    Dogbone,
    /// A notch along the corner's longer edge.
    TBone,
}

/// A profile operation: cuts inside, outside or on closed outlines, along
/// open paths, or to the left or right of open paths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances whose outlines are cut.
    pub targets: Vec<InstanceId>,
    /// The tool to cut with.
    pub tool: ToolId,
    /// Which side of the outline the cutter runs on.
    pub side: Side,
    /// Final depth: millimetres below the face cut from, or Through, Leave
    /// or To the middle, resolved from the stock ([`resolve_depth_mm`];
    /// format 34). `None` until the user sets it; never defaulted, and an
    /// error in validation until set.
    #[serde(rename = "depth_mm", deserialize_with = "crate::depth::opt_depth")]
    pub depth: Option<Depth>,
    /// Depth per pass, millimetres; overrides [`Tool::step_down_mm`].
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub step_down_mm: Option<f64>,
    /// How the depth is divided into passes (format 32). `init` and the
    /// app's *Add*: [`DepthPasses::Even`]; migration:
    /// [`DepthPasses::FullStepsFirst`], as before.
    pub depth_passes: DepthPasses,
    /// Climb or conventional milling.
    pub direction: CutDirection,
    /// Cut an open path's passes back and forth, each starting where the
    /// one before ended, the last in [`Self::direction`] (format 34;
    /// both-ways addendum, capability 203). Closed outlines ignore it.
    /// `init`, *Add* and migration: false, as before.
    pub alternate_direction: bool,
    /// How far below the stock bottom the cut may go, millimetres. 0 forbids
    /// cutting below the material bottom.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
    /// A tab request: tabs still to be placed on this operation's
    /// targets, as a format 10 file set them (ADR-0005). Placed
    /// tabs are [`Project::tabs`]; a request is not cut data. Generation
    /// places a request before it cuts, as `dreamcarve tabs place` does,
    /// so an older file cuts the same; every `tabs` command that saves the
    /// project places the requests of its enabled Profiles and sets them
    /// to `null`. Kept for format 11, so older files cut the same.
    #[serde(deserialize_with = "Option::deserialize")]
    pub tabs: Option<TabSpec>,
    /// The order shapes and passes are visited. Migration: full depth
    /// first, as phase 1 cut.
    pub machining_order: MachiningOrder,
    /// How each pass depth is reached. Migration: plunge, as phase 1 cut.
    pub entry: Entry,
    /// Lead-in and lead-out arcs, if any. Migration: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub lead: Option<Lead>,
    /// Relief of the corners the tool cannot reach: the hole's corners on
    /// an Inside cut, the part's concave corners on an Outside cut.
    /// Migration: none.
    pub corner_relief: CornerRelief,
    /// A finishing pass: every pass but the last leaves
    /// [`LastPass::stock_to_leave_mm`] on the wall and the last cuts it to
    /// size. Inside and Outside only. `init` and migration: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_pass: Option<LastPass>,
    /// Where each closed outline's cut starts (functional spec capability
    /// 36). `init` and migration: [`StartAt::Auto`], as before.
    pub start: StartAt,
}

/// Where a Profile's cut starts on each closed outline (VCarve's 2D Profile
/// "Use vector start point" and "Start At", Fusion's "Entry Positions").
/// Saved as `"auto"`, `"first_vertex"`, or `{ "near": { "x_mm": 0.0,
/// "y_mm": 0.0 } }`. With an explicit start the tabs a request places are
/// measured from it, a lead arrives there or is dropped, and an entry with
/// no room there falls back instead of moving. Open paths ignore it: their
/// start is the end the cut direction sets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StartAt {
    /// As before: the start follows from the drawing's first vertex, and
    /// a lead, or an entry with no room beside a tab, may move it.
    Auto,
    /// At the point of the bit's path nearest the outline's first vertex
    /// as drawn, as VCarve's "Use vector start point" plunges at the
    /// shape's first point.
    FirstVertex,
    /// At the point of the bit's path nearest this project point, Y-up.
    Near {
        /// X, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        x_mm: f64,
        /// Y, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        y_mm: f64,
    },
}

/// A Profile's last pass stock to leave (functional spec capability 34;
/// VCarve's 2D Profile "Last Pass Allowance", Fusion's 2D Contour stock to
/// leave and finishing pass): every pass but the last runs
/// `stock_to_leave_mm` farther from the part, and the last pass cuts on the
/// part's path, so it takes an even skin off the whole wall and leaves no
/// step marks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastPass {
    /// Material every pass but the last leaves on the wall, millimetres:
    /// more than 0 and at most a third of the bit's diameter.
    #[serde(deserialize_with = "units_input::mm")]
    pub stock_to_leave_mm: f64,
    /// How deep the last pass cuts, millimetres, more than 0 and at most
    /// `depth_mm` (VCarve's "Set Last Pass Thickness"): the other passes
    /// step down to `depth_mm − thickness_mm`. `None`: the last pass is the
    /// last of the usual depth passes.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub thickness_mm: Option<f64>,
    /// Cut the last pass the other way round (VCarve's "Reverse
    /// direction"): conventional after climbing passes, and the reverse.
    pub reverse: bool,
}

/// How a Pocket clears its region (functional spec, capability 12). Saved
/// as `"offset"`, or `{ "raster": { "angle_deg": 45.0 } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ClearanceStrategy {
    /// Concentric passes stepping inward from the wall.
    Offset,
    /// Parallel straight passes.
    Raster {
        /// Angle of the passes from the X axis, degrees, in [0, 180).
        angle_deg: f64,
    },
}

/// Whether and when a Pocket runs a pass along its wall and islands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallPass {
    /// After the clearing passes. `init` writes this.
    Last,
    /// Before the clearing passes.
    First,
    /// No wall pass: the wall keeps the clearing passes' scallops.
    None,
}

/// A pocket operation: clears the inside of closed outlines, leaving
/// shapes nested inside them as islands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PocketOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances whose insides are cleared.
    pub targets: Vec<InstanceId>,
    /// The tool to cut with. Offsets by half its diameter, so it must be
    /// a flat end mill.
    pub tool: ToolId,
    /// Offset rings or raster lines.
    pub strategy: ClearanceStrategy,
    /// Whether and when the wall pass runs.
    pub wall_pass: WallPass,
    /// Final depth: millimetres below the face cut from, or Through,
    /// Leave or To the middle ([`resolve_depth_mm`]; format 34). `None`
    /// until set.
    #[serde(rename = "depth_mm", deserialize_with = "crate::depth::opt_depth")]
    pub depth: Option<Depth>,
    /// Depth per pass, millimetres; overrides [`Tool::step_down_mm`].
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub step_down_mm: Option<f64>,
    /// How the depth is divided into passes (format 32). `init` and the
    /// app's *Add*: [`DepthPasses::Even`]; migration:
    /// [`DepthPasses::FullStepsFirst`], as before.
    pub depth_passes: DepthPasses,
    /// Step-over as a fraction of the tool diameter, in (0, 1]; overrides
    /// [`Tool::step_over_fraction`].
    #[serde(deserialize_with = "Option::deserialize")]
    pub step_over_fraction: Option<f64>,
    /// Climb or conventional milling, on every ring and the wall pass.
    pub direction: CutDirection,
    /// Material to leave on the walls, millimetres, 0 or more.
    #[serde(deserialize_with = "units_input::mm")]
    pub stock_to_leave_mm: f64,
    /// An earlier enabled Pocket with the same targets whose tool could
    /// not reach everything: this one clears only what it left
    /// (functional spec, capability 13).
    #[serde(deserialize_with = "Option::deserialize")]
    pub rest_of: Option<OperationId>,
    /// How each pass depth is reached.
    pub entry: Entry,
    /// Relief of the pocket's corners and the islands' concave corners.
    pub corner_relief: CornerRelief,
    /// The order shapes and passes are visited.
    pub machining_order: MachiningOrder,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
}

/// How a peck drill retracts between pecks. Saved as `"full"`, or
/// `{ "chip_break": { "gap_mm": 0.5 } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PeckRetract {
    /// To the retract height above the hole top.
    Full,
    /// By a short gap, enough to break the chip.
    ChipBreak {
        /// How far to lift, millimetres, greater than 0.
        #[serde(deserialize_with = "units_input::mm")]
        gap_mm: f64,
    },
}

/// A drill cycle (functional spec, capability 14). Saved as `"simple"`,
/// or `{ "peck": { "peck_depth_mm": 2.0, "retract": "full" } }`, or
/// (format 21) `{ "countersink": { "diameter_mm": 6.0, "start_depth_mm":
/// 0.0, "start_plane_cleared_externally": false } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DrillCycle {
    /// One plunge at the plunge rate, then a retract.
    Simple,
    /// Plunges of a peck depth, retracting between them.
    Peck {
        /// Depth of each peck, millimetres, greater than 0. `None` takes
        /// the tool's step-down, which must then be set.
        #[serde(deserialize_with = "units_input::opt_mm")]
        peck_depth_mm: Option<f64>,
        /// How far to retract between pecks.
        retract: PeckRetract,
    },
    /// A V-bit opens a mouth of `diameter_mm` at the start plane, one
    /// plunge at each circle's centre (format 21; functional spec,
    /// capability 44). The depth is derived, `diameter_mm / (2 ·
    /// tan(α/2))` below the start plane, so the Drill's `depth_mm` is not
    /// used, nor is `allow_tool_wider_than_hole`: the bit is wider than
    /// the hole by design.
    Countersink {
        /// The mouth's diameter at the start plane, millimetres, above 0
        /// and at most the V-bit's diameter.
        #[serde(deserialize_with = "units_input::mm")]
        diameter_mm: f64,
        /// How far below the stock top the hole's top (the start plane)
        /// is, millimetres, 0 or more: a Pocket's depth for a hole in its
        /// floor (capability 41).
        #[serde(deserialize_with = "units_input::mm")]
        start_depth_mm: f64,
        /// The user's word that another program cleared the start plane
        /// (capability 41), as a V-Carve's.
        start_plane_cleared_externally: bool,
    },
}

impl DrillCycle {
    /// True for a countersink (format 21).
    #[must_use]
    pub const fn is_countersink(&self) -> bool {
        matches!(self, Self::Countersink { .. })
    }
}

/// A drill operation: plunges at the centre of each circular target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrillOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances to drill at the centre of. A target that is not a circle
    /// is skipped with a warning at export.
    pub targets: Vec<InstanceId>,
    /// The tool to drill with. Any cutter; a drill or end mill is usual,
    /// and a countersink needs a V-bit.
    pub tool: ToolId,
    /// Simple, peck or countersink.
    pub cycle: DrillCycle,
    /// Seconds to wait at the bottom of every plunge, 0 or more; 0 is no
    /// dwell. Combinable with any cycle.
    pub dwell_s: f64,
    /// Final depth: millimetres below the face cut from, or Through,
    /// Leave or To the middle ([`resolve_depth_mm`]; format 34). `None`
    /// until set. Not used by a countersink, whose depth is derived.
    #[serde(rename = "depth_mm", deserialize_with = "crate::depth::opt_depth")]
    pub depth: Option<Depth>,
    /// Height above the hole top to return to between pecks and between
    /// holes, millimetres, 0 or more. `init` writes 1. A countersink
    /// measures it from the stock top, not from its start plane, so the
    /// rapid down to it never ends in the stock.
    #[serde(deserialize_with = "units_input::mm")]
    pub retract_mm: f64,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
    /// Drill a hole narrower than the tool anyway, at the tool's diameter
    /// (format 16). `false`, the default,
    /// skips such a hole with a warning: a Drill never moves sideways, so
    /// it would come out larger than drawn. `true` suits a clearance hole
    /// drawn at the screw's size.
    pub allow_tool_wider_than_hole: bool,
}

/// A bore operation (format 18; functional spec, capability 14a): cuts each
/// circular target bigger than the tool to its drawn size, spiralling down
/// a helix inside the hole to the depth and cutting one full circle there,
/// as Fusion's "2D Bore".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoreOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances to bore. A target that is not a circle is skipped with a
    /// warning at export.
    pub targets: Vec<InstanceId>,
    /// The tool to bore with: an end mill.
    pub tool: ToolId,
    /// Final depth: millimetres below the face cut from, or Through,
    /// Leave or To the middle ([`resolve_depth_mm`]; format 34). `None`
    /// until set.
    #[serde(rename = "depth_mm", deserialize_with = "crate::depth::opt_depth")]
    pub depth: Option<Depth>,
    /// How far the helix falls per turn, millimetres, more than 0 and at
    /// most the tool's step-down; `None` is the tool's step-down.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub pitch_mm: Option<f64>,
    /// Climb (counter-clockwise from above) or conventional, on the helix
    /// and the circle.
    pub direction: CutDirection,
    /// Material left on the wall, millimetres, 0 or more: the hole comes
    /// out this much smaller all round.
    #[serde(deserialize_with = "units_input::mm")]
    pub stock_to_leave_mm: f64,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
}

/// A V-Carve operation (format 20; `docs/specs/phase-3/functional.md`,
/// capabilities 38–43): drives a V-bit along the medial lines of each
/// closed target, as deep as the bit's flanks touch both walls, in one
/// pass. Nested targets are islands, even-odd, as for a Pocket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VCarveOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances whose closed outlines are carved. An open path is skipped
    /// with a warning at export.
    pub targets: Vec<InstanceId>,
    /// The tool to carve with: a V-bit.
    pub tool: ToolId,
    /// Along the medial lines, or in offset rings.
    pub strategy: VCarveStrategy,
    /// Clearing passes in cut order, largest tool first (capability 40).
    /// Empty by default: the V-bit clears its floor itself.
    pub clearing: Vec<ClearingPass>,
    /// How each clearing pass divides its depth into passes at its
    /// tool's step-down (format 32), as a Pocket's
    /// [`PocketOp::depth_passes`]. `init` and the app's *Add*:
    /// [`DepthPasses::Even`]; migration: [`DepthPasses::FullStepsFirst`].
    pub depth_passes: DepthPasses,
    /// Flat depth, millimetres below the start plane; `None` carves to
    /// full depth (capability 39; VCarve "Flat Depth").
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub flat_depth_mm: Option<f64>,
    /// The start plane, millimetres below the stock top, 0 or more
    /// (capability 41). Every depth of the carve counts from it.
    #[serde(deserialize_with = "units_input::mm")]
    pub start_depth_mm: f64,
    /// The user's statement that another program has cleared the start
    /// plane over the targets (capability 41). With `start_depth_mm` above
    /// 0 and no enabled earlier Pocket containing the targets, `false` is
    /// the error `start_depth_uncleared`; `true` exports, with the bit's
    /// flank engagement counted from the stock top.
    pub start_plane_cleared_externally: bool,
    /// *On the model's surface* (format 34; carved-inlay addendum,
    /// capability 205): the models whose carved surface every depth of
    /// the carve is measured from. Empty (`init` and migration): a flat
    /// carve from the start plane, as before.
    pub surface_models: Vec<InstanceId>,
    /// Step-over of the V-bit's floor passes as a fraction of the cut
    /// width at the flat depth, in (0, 1]; overrides
    /// [`Tool::step_over_fraction`].
    #[serde(deserialize_with = "Option::deserialize")]
    pub step_over_fraction: Option<f64>,
    /// The order shapes are visited.
    pub machining_order: MachiningOrder,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
}

/// How a V-Carve cuts (capability 43). Saved as `"medial"`, or
/// `{ "offset": { "step_over_mm": 0.5, "direction": "climb" } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum VCarveStrategy {
    /// Along the medial lines, the default.
    Medial,
    /// Concentric rings stepping in from the outline.
    Offset {
        /// How far each ring steps in, millimetres, greater than 0.
        #[serde(deserialize_with = "units_input::mm")]
        step_over_mm: f64,
        /// Climb or conventional, on every ring.
        direction: CutDirection,
    },
}

/// One clearing pass of a carve (capability 40): a flat end mill that
/// clears the carve's floor before the V-bit, as a Pocket of its own tool
/// would. Step-down and step-over come from the tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClearingPass {
    /// The tool: a flat end mill.
    pub tool: ToolId,
    /// Offset rings or raster lines, as a Pocket's.
    pub strategy: ClearanceStrategy,
    /// Climb or conventional milling.
    pub direction: CutDirection,
    /// How each pass depth is reached, as a Pocket's.
    pub entry: Entry,
}

/// A V-bit inlay, both its boards (format 22; `docs/specs/phase-3/
/// functional.md`, capability 45, after Corbin's Workshop's method; one
/// operation for both boards since format 25). The **female** V-carves the
/// design into the project's stock to `depth_mm` with a flat floor; the
/// **male** carves the band round the mirrored design out of the Inlay's
/// [`MaleBoard`], leaving a plug whose V-sloped walls seat in the female's.
/// The same values describe both boards, so they cannot drift apart. An
/// Inlay has no start depth: the female starts at the stock top, and the
/// male at `depth_mm − glue_gap_mm` below its board's top, with the plug
/// above kept on purpose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlayOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances whose closed outlines are the design, nested even-odd as
    /// a V-Carve's.
    pub targets: Vec<InstanceId>,
    /// The tool to carve with: a V-bit.
    pub tool: ToolId,
    /// The board the male is cut from (format 25). Until its
    /// thickness is set the male is not cut.
    pub male_board: MaleBoard,
    /// How deep the female pocket is, millimetres below the stock top
    /// (Corbin "Inlay Depth"; VCarve's female flat depth). `None` until
    /// set.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub depth_mm: Option<f64>,
    /// The gap left under the seated plug, millimetres, 0 or more and
    /// below `depth_mm` (Corbin "Inlay Fit Adjustment"). The male's start
    /// plane is `depth_mm − glue_gap_mm` below the stock top. `None` until
    /// set.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub glue_gap_mm: Option<f64>,
    /// How far below the male's start plane its surround is cut flat,
    /// millimetres (Corbin `plug_depth`; VCarve's male flat depth). `None`
    /// until set.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub plug_depth_mm: Option<f64>,
    /// How far beyond the design's outer outlines the male's surround is
    /// carved, millimetres, above 0 (Corbin "Plug Stock Offset"). Used by
    /// the male; required once the male is cut.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub margin_mm: Option<f64>,
    /// How far the male's band is rounded, millimetres, above 0 (format
    /// 24): the band's outer edge is the design grown by `margin_mm` and
    /// closed by this radius, so its inward curves are no tighter and
    /// notches and gaps narrower than about twice it fill; the cut-out
    /// follows it. `None` (`init` and migration) rounds by nothing but the
    /// edge pass's radius when the edge is open. Used by the male.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub outline_rounding_mm: Option<f64>,
    /// A drawn edge for the male's band (format 26): instances whose
    /// closed outlines, united, are the band's outer edge, in place of
    /// `margin_mm` and `outline_rounding_mm`. Saved as `"boundary": []` or
    /// `["i3"]`; empty (`init` and migration) leaves the band the design
    /// grown by `margin_mm`. With one or more, `margin_mm` and
    /// `outline_rounding_mm` are ignored (a warning), the design must lie
    /// strictly inside the union of the boundary, and the narrowest band
    /// between them takes the margin's place in the edge, cut-out and
    /// board rules (`docs/specs/phase-3/design.md`, "Drawn boundary").
    /// The instances are not targets. The female ignores the list.
    pub boundary: Vec<InstanceId>,
    /// Clearing passes in cut order, largest tool first (capability 40),
    /// on both boards. Empty by default: the V-bit clears its floor
    /// itself.
    pub clearing: Vec<ClearingPass>,
    /// How each clearing pass and the cut-out divide their depth into
    /// passes at their tool's step-down (format 32), as a Pocket's
    /// [`PocketOp::depth_passes`] and a Profile's. `init` and the app's
    /// *Add*: [`DepthPasses::Even`]; migration:
    /// [`DepthPasses::FullStepsFirst`].
    pub depth_passes: DepthPasses,
    /// Step-over of the V-bit's floor passes as a fraction of the cut
    /// width at the flat depth, in (0, 1]; overrides
    /// [`Tool::step_over_fraction`].
    #[serde(deserialize_with = "Option::deserialize")]
    pub step_over_fraction: Option<f64>,
    /// The order shapes are visited.
    pub machining_order: MachiningOrder,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
    /// *On the model's surface* (format 34; carved-inlay addendum,
    /// capabilities 205–213): the female follows the carved surface of
    /// its models and the male's face is that surface turned over.
    /// `None` (`init` and migration): the flat Inlay, as before.
    #[serde(deserialize_with = "Option::deserialize")]
    pub surface: Option<InlaySurface>,
    /// The male's (format 23): an end-mill pass that frees the plug
    /// from its board, run last, in the band's flat floor. `None` (`init`
    /// and migration) leaves the plug to be sawn free.
    #[serde(deserialize_with = "Option::deserialize")]
    pub cut_out: Option<InlayCutOut>,
}

/// A male Inlay's cut-out (format 23; Corbin's "Plug Cutout"): a closed On
/// line pass of a flat end mill round the plug, along the outer edge of the
/// band's flat floor (the band's edge inset by
/// [`crate::MaleBand::cut_out_inset_mm`]: the tool's radius with an open
/// edge, the V wall's foot plus the radius otherwise), from the floor down
/// through the board, with tabs as a Profile's. The freed piece is the plug
/// on a rim at floor height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlayCutOut {
    /// The tool: a flat end mill. Its step-down sets the passes.
    pub tool: ToolId,
    /// Holding tabs, as a Profile's tab request, their heights above the
    /// stock bottom; `None` cuts the piece free on the last pass.
    #[serde(deserialize_with = "Option::deserialize")]
    pub tabs: Option<TabSpec>,
    /// How far below the stock bottom the cut-out may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
}

/// An Inlay on the model's surface (format 34; carved-inlay addendum,
/// capabilities 205–213). Saved as `{ "models": ["i2"], "raise_mm": 6.0,
/// "margin_mm": null, "clean_up_mm": null, "flush_up": true }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlaySurface {
    /// The models whose carved surface the female follows; not empty.
    pub models: Vec<InstanceId>,
    /// The male board left under its deepest floor, millimetres, 0 or
    /// more (default 6, the phase 3 plug base).
    #[serde(deserialize_with = "units_input::mm")]
    pub raise_mm: f64,
    /// How far past the male's band its face is finished, millimetres,
    /// above 0; `None` is the male finish cutter's diameter.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub margin_mm: Option<f64>,
    /// The male's clean-up pass, millimetres below its floor, above 0;
    /// `None` cuts none.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub clean_up_mm: Option<f64>,
    /// Cut the flush-up after the glue-up.
    pub flush_up: bool,
}

impl InlaySurface {
    /// The default Raise, millimetres: the phase 3 plug base.
    pub const RAISE_MM: f64 = 6.0;
}

impl InlayOp {
    /// How deep the V-bit's flank engages on `board`, millimetres below
    /// that board's top, which is also the deepest the carve cuts there
    /// (design spec, "Algorithms → Inlay", step 1):
    /// `depth_mm` on the female, and `(depth_mm − glue_gap_mm) +
    /// plug_depth_mm` on the male, whose board above its start plane is
    /// the plug and is never cleared. `None` until the values it needs are
    /// set.
    #[must_use]
    pub fn engagement_mm(&self, board: Board) -> Option<f64> {
        match board {
            Board::Female => self.depth_mm,
            Board::Male => Some(self.male_start_plane_mm()? + self.plug_depth_mm?),
        }
    }

    /// How far below the male board's top its start plane is, millimetres:
    /// `depth_mm − glue_gap_mm`, where the male's walls pass exactly
    /// through the design's outline, so the plug is this tall. `None`
    /// until both are set.
    #[must_use]
    pub fn male_start_plane_mm(&self) -> Option<f64> {
        Some(self.depth_mm? - self.glue_gap_mm?)
    }

    /// Whether the male is cut: its board's thickness is set.
    /// Until then only the female is, and the male's own rules (its
    /// margin, its cone, its cut-out, its plug base) wait too.
    #[must_use]
    pub const fn cuts_male(&self) -> bool {
        self.male_board.thickness_mm.is_some()
    }

    /// Whether the male's band edge is drawn (format 26):
    /// `boundary` is not empty.
    #[must_use]
    pub const fn has_boundary(&self) -> bool {
        !self.boundary.is_empty()
    }
}

/// The board an Inlay's male is cut from (format 25; capability 45): a
/// second board beside the stock, sharing its bottom-left corner, so the
/// male's design is mirrored in place on it as it was on a male project's
/// stock. The project's origin preset applies to it as to the stock. Saved
/// as `{ "width_mm", "height_mm", "thickness_mm" }`, each a length or
/// `null`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaleBoard {
    /// Extent along X, millimetres, above 0; `None` is the stock's.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub width_mm: Option<f64>,
    /// Extent along Y, millimetres, above 0; `None` is the stock's.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub height_mm: Option<f64>,
    /// Extent along Z, millimetres, above 0: the male board's own, never
    /// the stock's. `None` until the user measures the board, and the
    /// male is not cut until then.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub thickness_mm: Option<f64>,
}

impl MaleBoard {
    /// The male board as stock, millimetres: its width and height, or the
    /// stock's where they are unset, and its own thickness (`None` while
    /// unset). It has one side whatever the stock has: a male board is
    /// never turned over (two-sided design addendum, "Programs per
    /// side").
    #[must_use]
    pub fn stock(&self, stock: &Stock) -> Stock {
        Stock {
            width_mm: self.width_mm.unwrap_or(stock.width_mm),
            height_mm: self.height_mm.unwrap_or(stock.height_mm),
            thickness_mm: self.thickness_mm,
            sides: Sides::One,
        }
    }
}

/// The board a program cuts: the project's stock, which is the
/// female board of an Inlay and the board of every other operation, or
/// an Inlay's male board. Not saved: each tool run carries it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Board {
    /// The project's stock: every operation's board, an Inlay's female.
    #[default]
    Female,
    /// An Inlay's [`MaleBoard`].
    Male,
}

impl Board {
    /// `female` or `male`, as program names and `--board` spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Female => "female",
            Self::Male => "male",
        }
    }
}

/// An engrave operation: follows each target path, open or closed, with
/// the tool centre on the line (functional spec, capability 15).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngraveOp {
    /// This operation's id.
    pub id: OperationId,
    /// Display name.
    pub name: String,
    /// Whether the operation is included in export.
    pub enabled: bool,
    /// The side of a two-sided project it cuts from (two-sided functional
    /// spec, capability 160). Absent from the file when
    /// [`Face::Top`], as it is for every operation of a project with one
    /// side.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
    /// The operation on the other side whose shared settings are this
    /// one's (twins-and-through functional spec, capability 188; format
    /// 34). Absent from the file when there is none, as [`Self::face`]
    /// is on the top side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<OperationId>,
    /// Whether the program ends after this operation, and the note that
    /// goes with the stop (stop-after spec, capability 238; format 34).
    /// Absent from the file when unset. Each twin's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after: Option<StopAfter>,
    /// Instances whose paths are traced.
    pub targets: Vec<InstanceId>,
    /// The tool to cut with. Any cutter.
    pub tool: ToolId,
    /// Final depth: millimetres below the face cut from, or Through,
    /// Leave or To the middle ([`resolve_depth_mm`]; format 34). `None`
    /// until set.
    #[serde(rename = "depth_mm", deserialize_with = "crate::depth::opt_depth")]
    pub depth: Option<Depth>,
    /// Depth per pass, millimetres; overrides [`Tool::step_down_mm`].
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub step_down_mm: Option<f64>,
    /// How the depth is divided into passes (format 32). `init` and the
    /// app's *Add*: [`DepthPasses::Even`]; migration:
    /// [`DepthPasses::FullStepsFirst`], as before.
    pub depth_passes: DepthPasses,
    /// Cut successive passes of an open path in opposite directions,
    /// saving a retract per pass. Not while [`Self::enter`] or
    /// [`Self::leave`] is other than [`PathPoint::Auto`]: every pass then
    /// enters and leaves where they say.
    pub alternate_direction: bool,
    /// Where the bit enters each path (format 30 as a fraction, format 31
    /// as any [`PathPoint`]; the maintainer's requests, 2026-11-25).
    /// [`PathPoint::Auto`] is an end of the path, as before. The whole
    /// path is still cut: from a point inside it the bit runs out to one
    /// end and back along it to the other.
    pub enter: PathPoint,
    /// Where the bit leaves each path, as [`Self::enter`].
    /// [`PathPoint::Auto`] is where the cut ends of itself.
    pub leave: PathPoint,
    /// The order shapes and passes are visited.
    pub machining_order: MachiningOrder,
    /// How far below the stock bottom the cut may go, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub through_cut_allowance_mm: f64,
    /// Retract height above the stock top, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub safe_z_mm: f64,
}

/// A point along each path an Engrave cuts, where its bit enters or leaves
/// it (functional spec, capability 15, "Where the bit enters and leaves";
/// format 31). Saved as `"auto"`, `{ "fraction": { "length_fraction":
/// 0.25 } }`, `{ "from_start": { "distance_mm": 10.0 } }`, `{ "from_end":
/// { "distance_mm": 10.0 } }` or `{ "near": { "x_mm": 0.0, "y_mm": 0.0 }
/// }`. Every variant but `Near` measures along the path, arcs followed,
/// from its first point as drawn; a closed path's first point is also its
/// last.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PathPoint {
    /// An end of the path: the one the cut starts from, or finishes at.
    Auto,
    /// A fraction of the path's length from its first point, 0 to 1.
    Fraction {
        /// How far along, as a fraction of the path's length.
        length_fraction: f64,
    },
    /// A distance along the path from its first point, millimetres, 0 or
    /// more. Past the path's end it is the end, with a warning.
    FromStart {
        /// How far along, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        distance_mm: f64,
    },
    /// A distance back along the path from its last point, millimetres, 0
    /// or more. Past the path's start it is the start, with a warning.
    FromEnd {
        /// How far back, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        distance_mm: f64,
    },
    /// The point of each path nearest this project point, Y-up: each
    /// target path takes its own.
    Near {
        /// X, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        x_mm: f64,
        /// Y, millimetres.
        #[serde(deserialize_with = "units_input::mm")]
        y_mm: f64,
    },
}

impl PathPoint {
    /// Whether it is [`PathPoint::Auto`], an end of the path.
    #[must_use]
    pub const fn is_auto(&self) -> bool {
        matches!(self, Self::Auto)
    }
}

/// Which side of an outline a profile cuts on. Inside, Outside and On line
/// cut closed outlines; On line also cuts open paths along them, and Left
/// and Right cut open paths beside them (as VCarve's Profile of an open
/// vector), skipping closed outlines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Tool centre inside the outline.
    Inside,
    /// Tool centre outside the outline.
    Outside,
    /// Tool centre on the outline.
    OnLine,
    /// Tool centre one tool radius to the left of an open path, looking
    /// along it from its first vertex to its last (in Y-up, the normal
    /// `(−dy, dx)` of a segment's direction `(dx, dy)`). Saved as
    /// `"left"`; from format version 10.
    Left,
    /// Tool centre one tool radius to the right of an open path: Left
    /// mirrored. Saved as `"right"`; from format version 10.
    Right,
}

impl Side {
    /// True for Left and Right, the sides of an open path: they cut open
    /// paths only and skip closed outlines.
    #[must_use]
    pub const fn is_open_path_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// True for the sides that cut open paths: On line, Left and Right.
    #[must_use]
    pub const fn cuts_open_paths(self) -> bool {
        matches!(self, Self::OnLine | Self::Left | Self::Right)
    }

    /// True for Inside and Outside, the sides whose cut has a waste area
    /// beside it for a helix entry, a lead or a relief notch. On line,
    /// Left and Right remove only their kerf.
    #[must_use]
    pub const fn has_waste_area(self) -> bool {
        matches!(self, Self::Inside | Self::Outside)
    }

    /// True for the sides that cut one flank of the bit against the part,
    /// leaving a wall a last pass can take a stock to leave off:
    /// Inside, Outside, Left and Right. On line cuts with both flanks.
    #[must_use]
    pub const fn has_wall(self) -> bool {
        !matches!(self, Self::OnLine)
    }
}

/// Milling direction relative to the clockwise spindle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutDirection {
    /// Climb milling.
    Climb,
    /// Conventional milling.
    Conventional,
}

/// A holding tab placed on one outline of one instance (ADR-0005):
/// material a Profile that cuts the outline leaves standing, up to
/// `height_mm`. Its place is a point in definition space, so it follows
/// the instance when the instance moves, rotates, mirrors or scales; a
/// Profile centres the tab at its tool path's point nearest it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedTab {
    /// This tab's id.
    pub id: TabId,
    /// The instance whose outline holds the tab.
    pub instance: InstanceId,
    /// The outline: an index into the instance's definition's
    /// [`FeatureDefinition::profiles`].
    pub profile: usize,
    /// The tab's centre, X in definition space, millimetres: on the
    /// profile, or on the tool path of the Profile it was placed for.
    pub x_mm: f64,
    /// The tab's centre, Y in definition space, millimetres (Y-up).
    pub y_mm: f64,
    /// Tab length along the outline, millimetres. A pass below the tab top
    /// rises over `width_mm` plus the tool diameter of its tool path.
    pub width_mm: f64,
    /// Tab top above the stock bottom, millimetres: above the bed as the
    /// stock lies with the tab's own `face` up, so a tab of the bottom
    /// side is measured from the face that is then down
    /// ([`Project::on_side`]).
    pub height_mm: f64,
    /// Tab cross-section.
    pub shape: TabShape,
    /// Whether the tab is meant to hold the slug of the hole it is on. It
    /// changes no cut, only whether `check` and `export` warn `tab_on_hole`
    /// for it. `Some(true)`: the user asked for it, so they do not; `tabs
    /// place --on-holes` and a request with `on_holes` write it for each
    /// tab they put on a hole. `Some(false)`: they do; every other placing
    /// writes it. `None`: not recorded, as the version 15 migration writes
    /// it for every tab: they warn as format 14 did, except for a tab on
    /// the tool path round the hole of the Profile that cuts it, where only
    /// placing with `on_holes` puts one.
    #[serde(deserialize_with = "Option::deserialize")]
    pub holds_slug: Option<bool>,
    /// The side of a two-sided project its Profiles cut from (two-sided
    /// functional spec, capability 155): a Profile of the other side does
    /// not rise over it. Absent from the file when [`Face::Top`].
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
}

/// A tab on an outline in a two-sided project: a model's (two-sided
/// functional spec, capability 163) or a drawn shape's (twins-and-through
/// functional spec, capability 233). A bridge of stock `thickness_mm`
/// thick, from the part to the stock standing round it. It belongs to
/// the part, not to a side, and it is cut off by hand.
///
/// - **On a model** it is centred on the edge line, and the surface
///   operations of both sides leave it.
/// - **On a drawn shape** it is centred in the stock's thickness, and
///   every Profile of either side that cuts the outline leaves it, each
///   up to the tab's top face as seen from its own side
///   ([`ModelTab::as_placed`], which each side's view holds it as).
///
/// Its place is a point in definition space, as a [`PlacedTab`]'s is
/// (ADR-0005), so it follows the instance when the instance moves. It is
/// its own type because what reads it differs: a [`PlacedTab`] has a
/// height above one side's bed and belongs to its Profile's side; a model
/// tab has a thickness about a middle and no side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelTab {
    /// This tab's id, in one id space with the [`PlacedTab`]s: no two
    /// tabs of either list share one.
    pub id: TabId,
    /// The instance of a model whose outline holds the tab.
    pub instance: InstanceId,
    /// The outline: an index into the instance's definition's
    /// [`FeatureDefinition::profiles`].
    pub profile: usize,
    /// The tab's centre, X in definition space, millimetres. The tab
    /// stands at the point of the outline nearest it.
    pub x_mm: f64,
    /// The tab's centre, Y in definition space, millimetres (Y-up).
    pub y_mm: f64,
    /// The tab's width along the outline, millimetres, above 0.
    #[serde(deserialize_with = "units_input::mm")]
    pub width_mm: f64,
    /// The tab's thickness, millimetres, above 0 and at most the
    /// stock's: half of it above the edge line (a drawn shape's: the
    /// middle of the stock's thickness) and half below.
    #[serde(deserialize_with = "units_input::mm")]
    pub thickness_mm: f64,
    /// The tab's cross-section on a drawn shape, as a Profile's tab has
    /// one; a model's tab is not read for it. Absent from the file when
    /// [`TabShape::Rect`], so a file written before it reads the same.
    #[serde(default = "TabShape::rect", skip_serializing_if = "TabShape::is_rect")]
    pub shape: TabShape,
}

impl ModelTab {
    /// `tab`, a Profile's tab on a drawn shape, as that shape's
    /// two-sided tab (twins-and-through functional spec, capability 236):
    /// the same id, place, width and shape, `thickness_mm` thick.
    #[must_use]
    pub fn from_placed(tab: &PlacedTab, thickness_mm: f64) -> Self {
        Self {
            id: tab.id.clone(),
            instance: tab.instance.clone(),
            profile: tab.profile,
            x_mm: tab.x_mm,
            y_mm: tab.y_mm,
            width_mm: tab.width_mm,
            thickness_mm,
            shape: tab.shape,
        }
    }

    /// This tab, on a drawn shape in stock `stock_thickness_mm` thick, as
    /// a Profile of either side leaves it (capability 234): a Profile tab
    /// of the view's top side whose top is the tab's top face seen from
    /// that side, `T/2 + t/2` above its bed. The same from either face,
    /// since the tab is centred in the thickness. It holds a slug when it
    /// is on a hole's edge, as the user put it there.
    #[must_use]
    pub fn as_placed(&self, stock_thickness_mm: f64) -> PlacedTab {
        PlacedTab {
            id: self.id.clone(),
            instance: self.instance.clone(),
            profile: self.profile,
            x_mm: self.x_mm,
            y_mm: self.y_mm,
            width_mm: self.width_mm,
            height_mm: stock_thickness_mm / 2.0 + self.thickness_mm / 2.0,
            shape: self.shape,
            holds_slug: Some(true),
            face: Face::Top,
        }
    }
}

/// The width of a new model tab, millimetres (two-sided functional spec,
/// open question 6).
pub const MODEL_TAB_WIDTH_MM: f64 = 10.0;

/// The thickness of a new model tab, millimetres (two-sided functional
/// spec, capability 163 and open question 6).
pub const MODEL_TAB_THICKNESS_MM: f64 = 6.0;

/// The width of a new tab on a drawn shape in a two-sided project when
/// none is given, millimetres: a Profile tab's, `init`'s
/// (twins-and-through functional spec, capability 233).
pub const SHAPE_TAB_WIDTH_MM: f64 = 8.0;

/// The most a new tab on a drawn shape in a two-sided project is thick,
/// millimetres: a Profile tab's default height (capability 233).
pub const SHAPE_TAB_THICKNESS_MM: f64 = 3.0;

/// How thick a new tab on a drawn shape of a two-sided project is,
/// millimetres (capability 233): [`SHAPE_TAB_THICKNESS_MM`], or a third of
/// a thinner stock, so each side has as much to cut as the tab keeps;
/// [`SHAPE_TAB_THICKNESS_MM`] while the thickness is not set.
#[must_use]
pub fn shape_tab_thickness_mm(stock: &Stock) -> f64 {
    stock
        .thickness_mm
        .filter(|t| t.is_finite() && *t > 0.0)
        .map_or(SHAPE_TAB_THICKNESS_MM, |t| {
            SHAPE_TAB_THICKNESS_MM.min(t / 3.0)
        })
}

/// Holding tabs to place on every outline a Profile cuts (ADR-0005):
/// a generator of [`PlacedTab`]s with the phase 2 layout rules, as
/// `dreamcarve tabs place` and `init` use it, and the format 10 tab
/// setting a format 11 file may still hold as [`ProfileOp::tabs`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabSpec {
    /// Where the tabs go along the outline.
    pub placement: TabPlacement,
    /// Tab length along the outline, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub width_mm: f64,
    /// Tab top above the stock bottom, millimetres.
    #[serde(deserialize_with = "units_input::mm")]
    pub height_mm: f64,
    /// Tab cross-section.
    pub shape: TabShape,
    /// Whether holes get tabs too: the outlines nested in another of the
    /// operation's outlines as holes. Without, a hole is cut free, since
    /// its slug is waste. `init` writes `false`; the version 9
    /// migration writes `true`, as every outline had tabs before.
    pub on_holes: bool,
    /// Tabs slide off corners (functional spec capability 35): a
    /// tab whose stretch would lie where the bit's path turns 30° or more
    /// within one bit diameter moves along the path to the nearest place
    /// where it does not. `init` writes `true`; the version 14 migration
    /// writes `false`, so older projects cut as before.
    pub avoid_corners: bool,
}

/// Where a [`TabSpec`] puts tabs along each tool-centre path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TabPlacement {
    /// `count` tabs evenly spaced.
    Count {
        /// Number of tabs.
        count: u8,
    },
    /// Tabs centred at the given distances along the contour.
    AtDistances {
        /// Distances along the contour, millimetres, taken modulo its length.
        #[serde(deserialize_with = "units_input::vec_mm")]
        distances_mm: Vec<f64>,
    },
}

/// Tab cross-section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabShape {
    /// Square-shouldered tab.
    Rect,
    /// Triangular bridge: straight ramps up to the tab top and back down.
    Smooth,
}

impl TabShape {
    /// [`TabShape::Rect`], for serde's `default`.
    #[must_use]
    pub const fn rect() -> Self {
        Self::Rect
    }

    /// Whether this is [`TabShape::Rect`], which a model tab leaves out of
    /// the file. Takes a reference because serde's `skip_serializing_if`
    /// calls it so.
    #[must_use]
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    pub const fn is_rect(&self) -> bool {
        matches!(self, Self::Rect)
    }
}
