// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/components/cam/operationFields.ts

//! The operation editor's table (`docs/specs/phase-4/design.md`,
//! "Architecture → The editors"; functional spec, capabilities 66 and 68):
//! for each operation kind, its rows in order, each a `(group, key path,
//! field kind, unit, tool-derived default, validation key, help key)`. The
//! shell walks it with one renderer per [`FieldKind`]; there is no
//! per-kind panel. Upstream's idea, kept: position is a property of the
//! row, so a field's group and order are decided here and only here, and
//! adding a row means naming its group and having a renderer for its kind
//! (Rust's exhaustive `match` on [`FieldKind`] is the compile-time
//! obligation upstream's `Record<OperationFieldId, …>` was).
//!
//! What changed from upstream: the table is per [`Operation`] variant and
//! names the record's own key paths (`entry.ramp.angle_deg`), so a row
//! applies exactly when its path is in the record ([`get`]) and a choice's
//! sub-rows come and go with the variant chosen; a predicate is kept only
//! for a value the file holds and the generator ignores (a countersink's
//! `depth_mm`). The unit follows from the kind ([`Row::unit`]), and the
//! validation key is the key path: a located finding
//! (`operations[op1].depth_mm`) is the row's whose path is the longest that
//! holds it ([`row_for`]), and a tool-derived row also takes its tool's
//! field while it is `null`. PureCutCNC's kinds, passes, feeds and
//! trochoidal fields do not exist here.
//!
//! This slice (#539) fills every kind's Identity, Targets, Tool, depth and
//! Heights rows, and every Profile row; slices 11–15 (#540–#544) add the
//! other kinds' rows, a table edit each, plus a renderer for a block kind
//! where they need one. Slice 11 (#540) fills the Pocket and the Engrave,
//! and gives the Profile's tab request its own rows (`tabs.width_mm`, the
//! internally tagged `tabs.placement` chosen as a variant is) and its
//! start point a Viewport pick. Slice 12 (#541) fills the Drill and the
//! Bore: the Drill's cycle with each cycle's rows, a peck's retract a
//! variant inside the cycle's, and a countersink's derived depth, a
//! read-only row ([`FieldKind::CountersinkDepth`]) in place of the typed
//! one. Slice 13 (#542) fills the V-Carve, with a switched length for its
//! flat depth and a table of its own for each clearing pass
//! ([`CLEARING_PASS`]), edited at the pass's key path. Slice 14 (#543)
//! fills the Inlay: its values once, a Male board group whose width and
//! height are the stock's while `null` ([`StockDefault`]), a derived line
//! ([`FieldKind::InlayDerived`]), the clearing list, and a Cut-out group
//! whose tabs are the Profile's tab rows at `cut_out.tabs`. Slice 15
//! (#544) fills the Photo V-Carve: its picture in the targets' place
//! ([`Row::picks_picture`]), chosen from the project's, and its grooves.
//! The Inlay's drawn boundary (format 26) has its row since the phase's
//! audit ([`Row::picks_boundary`]), so every setting of every record has
//! one.
//!
//! Slice 26 (#618, the review redesign; capabilities 66, 66a): there is no
//! Identity group, since the name is the editor's header and *enabled* the
//! list's checkbox; the Targets and Tool rows and each kind's required
//! settings are [`Group::Setup`]'s, the first rows of every table, so
//! moving a field to Setup was a table edit and nothing else. A row may
//! name how a closed group's summary words it ([`Row::summary`]).

use dc_project::{Operation, Project, Tool};
use serde_json::{Value, json};

use crate::operations::Kind;
use crate::strings::StrKey;

pub use super::set::{get, record, set};

/// An editor group, a section (capability 66): Setup, always open, then
/// the collapsible ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// The targets, the tool, and the settings every operation of the kind
    /// needs before it can cut (capability 66a). Never collapses.
    Setup,
    /// Depths, step-downs, allowances.
    Depth,
    /// An Inlay's *On the model's surface* (carved-inlay addendum,
    /// capability 213): the models, Raise, Surface margin, Clean-up pass
    /// and Flush up.
    Surface,
    /// An Inlay's male board (capability 68a; slice 14, #543).
    MaleBoard,
    /// How the cut covers its shapes.
    Strategy,
    /// Where a surface operation cuts (phase 7, capability 145).
    Boundary,
    /// How the bit enters and leaves.
    EntryAndLeads,
    /// Corner relief and tabs.
    CornersAndTabs,
    /// An Inlay's cut-out (capability 68; slice 14, #543).
    CutOut,
    /// The machining order.
    Order,
    /// Safe Z and retracts.
    Heights,
}

impl Group {
    /// The groups in capability 66's order, the only order they render in,
    /// with an Inlay's Male board after Depth and its Cut-out before Order
    /// (capability 68's Inlay line, mock-up 06).
    pub const ALL: [Self; 11] = [
        Self::Setup,
        Self::Depth,
        Self::Surface,
        Self::MaleBoard,
        Self::Strategy,
        Self::Boundary,
        Self::EntryAndLeads,
        Self::CornersAndTabs,
        Self::CutOut,
        Self::Order,
        Self::Heights,
    ];

    /// Its heading.
    #[must_use]
    pub const fn title(self) -> StrKey {
        match self {
            Self::Setup => StrKey::EditorGroupSetup,
            Self::Depth => StrKey::EditorGroupDepth,
            Self::Surface => StrKey::EditorGroupSurface,
            Self::MaleBoard => StrKey::EditorGroupMaleBoard,
            Self::Strategy => StrKey::EditorGroupStrategy,
            Self::Boundary => StrKey::EditorGroupBoundary,
            Self::EntryAndLeads => StrKey::EditorGroupEntryAndLeads,
            Self::CornersAndTabs => StrKey::EditorGroupCornersAndTabs,
            Self::CutOut => StrKey::EditorGroupCutOut,
            Self::Order => StrKey::EditorGroupOrder,
            Self::Heights => StrKey::EditorGroupHeights,
        }
    }

    /// Its open state's name in `gui.toml`'s `sections` for an operation
    /// of `kind`, shared by every operation of the kind (capability 66:
    /// "the open state of each group is remembered per kind"):
    /// `operation.pocket.strategy`.
    #[must_use]
    pub fn section(self, kind: Kind) -> String {
        let group = match self {
            Self::Setup => "setup",
            Self::Depth => "depth",
            Self::Surface => "surface",
            Self::MaleBoard => "male_board",
            Self::Strategy => "strategy",
            Self::Boundary => "boundary",
            Self::EntryAndLeads => "entry",
            Self::CornersAndTabs => "corners",
            Self::CutOut => "cut_out",
            Self::Order => "order",
            Self::Heights => "heights",
        };
        let kind = match kind {
            Kind::Profile => "profile",
            Kind::Pocket => "pocket",
            Kind::Drill => "drill",
            Kind::Bore => "bore",
            Kind::Engrave => "engrave",
            Kind::VCarve => "v_carve",
            Kind::Inlay => "inlay",
            Kind::PhotoVCarve => "photo_v_carve",
            Kind::SurfaceRough => "surface_rough",
            Kind::SurfaceFinish => "surface_finish",
        };
        format!("operation.{kind}.{group}")
    }

    /// Whether it collapses: every group but Setup (capability 66a).
    #[must_use]
    pub const fn collapses(self) -> bool {
        !matches!(self, Self::Setup)
    }
}

/// A tool value a `null` field defaults to (capability 66: step-down,
/// stepover, pitch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolDefault {
    /// The tool's `step_down_mm`.
    StepDown,
    /// The tool's `step_over_fraction`.
    StepOver,
}

impl ToolDefault {
    /// The tool's value, when it has one.
    #[must_use]
    pub const fn of(self, tool: &Tool) -> Option<f64> {
        match self {
            Self::StepDown => tool.step_down_mm,
            Self::StepOver => tool.step_over_fraction,
        }
    }

    /// The tool's field, as validation names it (`tools[t1].step_down_mm`).
    #[must_use]
    pub const fn tool_field(self) -> &'static str {
        match self {
            Self::StepDown => "step_down_mm",
            Self::StepOver => "step_over_fraction",
        }
    }
}

/// A stock value a `null` field defaults to: an Inlay's male board's width
/// and height (capability 68a, *same as stock*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockDefault {
    /// The stock's `width_mm`.
    Width,
    /// The stock's `height_mm`.
    Height,
}

impl StockDefault {
    /// The stock's value, mm.
    #[must_use]
    pub const fn of(self, stock: &dc_project::Stock) -> f64 {
        match self {
            Self::Width => stock.width_mm,
            Self::Height => stock.height_mm,
        }
    }
}

/// A value built for the project at hand: a variant's data, a feature's
/// settings when it is switched on.
pub type Template = fn(&Project) -> Value;

/// What choosing an option writes.
#[derive(Debug, Clone, Copy)]
pub enum OptionValue {
    /// The option's tag as a plain string (`"outside"`).
    Tag,
    /// A one-key object, the tag over the template's data (`{ "ramp": {
    /// "angle_deg": 15.0 } }`).
    Variant(Template),
    /// An internally tagged object, the template's data with the tag as
    /// its `kind` (`{ "kind": "count", "count": 4 }`).
    Tagged(Template),
}

/// One option of a choice.
#[derive(Debug, Clone, Copy)]
pub struct ChoiceOption {
    /// Its name.
    pub label: StrKey,
    /// The file's name for it: the string, or the one-key object's key.
    pub tag: &'static str,
    /// What choosing it writes.
    pub value: OptionValue,
}

impl ChoiceOption {
    /// The value choosing this option writes on `project`.
    #[must_use]
    pub fn value(&self, project: &Project) -> Value {
        match self.value {
            OptionValue::Tag => Value::from(self.tag),
            OptionValue::Variant(data) => {
                let mut variant = serde_json::Map::new();
                variant.insert(self.tag.to_owned(), data(project));
                Value::Object(variant)
            }
            OptionValue::Tagged(data) => {
                let mut variant = serde_json::Map::new();
                variant.insert("kind".to_owned(), Value::from(self.tag));
                if let Value::Object(fields) = data(project) {
                    variant.extend(fields);
                }
                Value::Object(variant)
            }
        }
    }
}

/// The tag of a choice's value: a string itself, an internally tagged
/// object's `kind`, a one-key object's key.
#[must_use]
pub fn tag_of(value: &Value) -> Option<&str> {
    match value {
        Value::String(tag) => Some(tag),
        Value::Object(map) => match map.get("kind") {
            Some(Value::String(kind)) => Some(kind),
            _ if map.len() == 1 => map.keys().next().map(String::as_str),
            _ => None,
        },
        _ => None,
    }
}

/// How a row is edited: one shell renderer each.
#[derive(Debug, Clone, Copy)]
pub enum FieldKind {
    /// A length, mm in the file, display units on screen.
    Length,
    /// A length that is `null` while its switch is off (a V-Carve's flat
    /// depth; an Inlay's outline rounding). Turning the switch on writes
    /// nothing: the field opens empty and the length typed is the value,
    /// so the app never sets a depth of its own (S20). Turning it off
    /// writes `null`.
    SwitchedLength,
    /// A feed rate, mm/min in the file.
    Rate,
    /// An angle in degrees.
    Angle,
    /// A fraction in the file, a percentage on screen.
    Percentage,
    /// A whole number.
    Count,
    /// Seconds.
    Seconds,
    /// Lengths, typed one after another with commas between (a tab
    /// request's distances); empty is none.
    LengthList,
    /// One of a few options: segmented for two to four short ones, a
    /// dropdown otherwise.
    Choice(&'static [ChoiceOption]),
    /// One of a few ways to cut, each drawn with a small diagram of
    /// itself (a Surface Finish's strategy; phase 7 design spec, "Visual
    /// design"): a choice whose options are cards. An option whose
    /// cutting is not built ([`super::surface::unavailable`]) is shown,
    /// says so, and cannot be chosen.
    Strategy(&'static [ChoiceOption]),
    /// Closed shapes of the Design step, by instance id (a surface
    /// operation's `boundary.shapes.within` and `.keep_out`; phase 7,
    /// capability 145): a list ticked from [`super::surface::offered_shapes`]
    /// or taken from the selection, written by
    /// [`super::surface::set_shapes`], which refuses an open shape.
    ShapeList,
    /// A yes or no.
    Checkbox,
    /// A line of text, at most a few words (a stop's note; stop-after
    /// spec, capability 243): written as typed, trimmed; empty is none.
    Note,
    /// A feature that is `null` when off and the template's object when
    /// on; its settings are the rows under its key.
    Toggle(Template),
    /// A project tool, by id (a popover).
    ToolPicker,
    /// One of the project's pictures, by id (a Photo V-Carve's `image`;
    /// capability 67): a dropdown of [`super::offered_pictures`], the one
    /// carved shown as chosen ([`super::picture_text`]), choosing one
    /// written by [`super::set_picture`].
    PicturePicker,
    /// Instances, by id: the Targets group.
    InstanceList,
    /// The models a carve on the model's surface follows, by instance id
    /// (an Inlay's `surface.models`; carved-inlay addendum, capability
    /// 213): a dropdown ticked from [`super::carved::offered_models`],
    /// shown only when the project has more than one model.
    ModelList,
    /// A V-Carve's *On the model's surface* (`surface_models`): a switch,
    /// on while the list names a model; on, it names the models under
    /// the design ([`super::carved::models_under`]), off, none; and the
    /// models' dropdown under it when there is a choice.
    SurfaceSwitch,
    /// The closed shapes that draw an Inlay's male band edge, by instance
    /// id (`boundary`, format 26; capability 68): a dropdown of
    /// [`super::offered_boundaries`] under *None*, which leaves the band
    /// the design grown by the margin; what the file lists shown as
    /// chosen ([`super::boundary_text`]), a choice written by
    /// [`super::set_boundary`].
    BoundaryPicker,
    /// A Pocket's or a Surface Rough's `rest_of`: none, or one of the
    /// earlier enabled operations of its kind ([`super::earlier_pockets`]),
    /// by id.
    EarlierPocket,
    /// A point clicked on the Viewport: the row's value is `{ "x_mm",
    /// "y_mm" }`, typed in the rows under it ([`super::pick_point`]).
    PointPick,
    /// A tab request (functional spec, capability 69): a switch, `null`
    /// when off and `init`'s request when on, beside *Place tabs*; its
    /// settings are the rows under its key.
    TabRequest,
    /// A countersink's depth (S18; slice 12, #541): read-only, derived
    /// from its mouth, its start depth and the V-bit's angle
    /// ([`super::countersink_depth_mm`]), never typed and never stored. The
    /// row's key is the countersink's (`cycle.countersink`), so it shows
    /// exactly while the cycle is one.
    CountersinkDepth,
    /// A carve's clearing passes (capability 70).
    ClearingList,
    /// An Inlay's derived line (capability 68a; slice 14, #543):
    /// read-only, the male's start plane, its band floor and its flank's
    /// engagement against the V-bit's cone ([`super::male_planes`]),
    /// never typed and never stored. Keyed `male_board`, which every Inlay
    /// record holds and no other row edits.
    InlayDerived,
}

impl FieldKind {
    /// Whether the row edits its whole value as one block, so every path
    /// under its key is its own.
    #[must_use]
    pub const fn is_block(self) -> bool {
        matches!(self, Self::ClearingList)
    }

    /// The options of a choice, however it is drawn: a
    /// [`FieldKind::Choice`]'s or a [`FieldKind::Strategy`]'s.
    #[must_use]
    pub const fn options(self) -> Option<&'static [ChoiceOption]> {
        match self {
            Self::Choice(options) | Self::Strategy(options) => Some(options),
            _ => None,
        }
    }

    /// What turning the row's switch on writes, for a switch: a feature
    /// ([`FieldKind::Toggle`]) or a tab request.
    #[must_use]
    pub const fn switch_template(self) -> Option<Template> {
        match self {
            Self::Toggle(template) => Some(template),
            Self::TabRequest => Some(tab_request_template),
            _ => None,
        }
    }
}

/// The unit a row's value shows with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// None.
    None,
    /// The project's length unit.
    Length,
    /// The project's feed-rate unit.
    Rate,
    /// Degrees.
    Degrees,
    /// Per cent.
    Percent,
    /// Seconds.
    Seconds,
}

/// One row of the table.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The section it is in.
    pub group: Group,
    /// Its key path in the operation's record, which is also its
    /// validation key: the `.dcv` field the help names and a located
    /// finding is matched on.
    pub key: &'static str,
    /// How it is edited.
    pub kind: FieldKind,
    /// Its label (the chapters' name).
    pub label: StrKey,
    /// The one-sentence help its label shows on hover.
    pub help: StrKey,
    /// The tool's value a `null` here defaults to.
    pub tool_default: Option<ToolDefault>,
    /// The stock's value a `null` here defaults to.
    pub stock_default: Option<StockDefault>,
    /// A further rule, for a value the file holds and the generator
    /// ignores; the row applies only when it holds of the record.
    pub applies: Option<fn(&Value) -> bool>,
    /// How a closed group's summary words its value, `{value}` in it
    /// (`wall {value}`: `wall last`), where its label or its option alone
    /// would not say ([`super::summary`]).
    pub summary: Option<StrKey>,
}

/// The key of a Photo V-Carve's picture in its record: the bitmap's id.
const IMAGE_KEY: &str = "image";

/// The key of an Inlay's drawn boundary in its record: instance ids.
const BOUNDARY_KEY: &str = "boundary";

impl Row {
    /// Whether it is a Photo V-Carve's Picture row (capability 67: "its
    /// Setup row is a **Picture** dropdown of the project's pictures, not
    /// target editing"; slice 15, #544): a [`FieldKind::PicturePicker`].
    #[must_use]
    pub const fn picks_picture(&self) -> bool {
        matches!(self.kind, FieldKind::PicturePicker)
    }

    /// Whether it is an Inlay's Boundary row (capability 68; phase 3's
    /// capability 49f): a [`FieldKind::BoundaryPicker`].
    #[must_use]
    pub const fn picks_boundary(&self) -> bool {
        matches!(self.kind, FieldKind::BoundaryPicker)
    }

    /// What its value is measured in.
    #[must_use]
    pub const fn unit(&self) -> Unit {
        match self.kind {
            FieldKind::Length
            | FieldKind::SwitchedLength
            | FieldKind::LengthList
            | FieldKind::CountersinkDepth => Unit::Length,
            FieldKind::Rate => Unit::Rate,
            FieldKind::Angle => Unit::Degrees,
            FieldKind::Percentage => Unit::Percent,
            FieldKind::Seconds => Unit::Seconds,
            _ => Unit::None,
        }
    }

    /// Whether its control is indented under the feature or variant its
    /// key is nested in (`entry.ramp.angle_deg`). A derived value stands
    /// where the value it replaces would, and a male board's sizes are
    /// their own group's, so neither is.
    #[must_use]
    pub fn indented(&self) -> bool {
        self.key.contains('.')
            && !matches!(self.kind, FieldKind::CountersinkDepth)
            && !self.key.starts_with("male_board.")
    }

    /// Whether its control is indented among `siblings`, the rows drawn
    /// with it (its group's, or its clearing pass's): [`Row::indented`],
    /// and the feature or variant it is nested in is one of them. A row
    /// whose parent is drawn in another group (a Pocket's raster angle,
    /// whose strategy is chosen in Setup; a tab's width, whose request is
    /// in Setup) stands at its group's own margin: indented under a
    /// neighbour it does not belong to (*Corner relief*), it would read
    /// as that neighbour's.
    #[must_use]
    pub fn indented_among<'r>(&self, siblings: impl IntoIterator<Item = &'r Self>) -> bool {
        self.indented()
            && siblings.into_iter().any(|other| {
                self.key
                    .strip_prefix(other.key)
                    .is_some_and(|rest| rest.starts_with('.'))
            })
    }

    /// The row, its value worded in a summary as `template` says.
    #[must_use]
    pub const fn summarised(self, template: StrKey) -> Self {
        Self {
            summary: Some(template),
            ..self
        }
    }

    /// Whether it applies to `record`: its path is there, and its rule
    /// holds.
    #[must_use]
    pub fn applies_to(&self, record: &Value) -> bool {
        get(record, self.key).is_some() && self.applies.is_none_or(|rule| rule(record))
    }
}

/// A row with no tool default and no rule.
const fn row(group: Group, key: &'static str, kind: FieldKind, label: StrKey, help: StrKey) -> Row {
    Row {
        group,
        key,
        kind,
        label,
        help,
        tool_default: None,
        stock_default: None,
        applies: None,
        summary: None,
    }
}

/// [`row`] defaulting to the stock's `default` while `null`.
const fn stock_row(
    group: Group,
    key: &'static str,
    label: StrKey,
    help: StrKey,
    default: StockDefault,
) -> Row {
    Row {
        stock_default: Some(default),
        ..row(group, key, FieldKind::Length, label, help)
    }
}

/// [`row`] defaulting to the tool's `default` while `null`.
const fn tool_row(
    group: Group,
    key: &'static str,
    kind: FieldKind,
    label: StrKey,
    help: StrKey,
    default: ToolDefault,
) -> Row {
    Row {
        tool_default: Some(default),
        ..row(group, key, kind, label, help)
    }
}

/// [`row`] that applies only where `rule` holds.
const fn ruled(
    group: Group,
    key: &'static str,
    kind: FieldKind,
    label: StrKey,
    help: StrKey,
    rule: fn(&Value) -> bool,
) -> Row {
    Row {
        applies: Some(rule),
        ..row(group, key, kind, label, help)
    }
}

// ── The rows every kind has. ───────────────────────────────────────────

const TARGETS: Row = row(
    Group::Setup,
    "targets",
    FieldKind::InstanceList,
    StrKey::EditorFieldTargets,
    StrKey::EditorFieldTargetsHelp,
);
const TOOL: Row = row(
    Group::Setup,
    "tool",
    FieldKind::ToolPicker,
    StrKey::EditorFieldTool,
    StrKey::EditorFieldToolHelp,
);
/// The depth, a Setup row of every kind that has one (capability 66a).
const DEPTH: Row = row(
    Group::Setup,
    "depth_mm",
    FieldKind::Length,
    StrKey::EditorFieldDepth,
    StrKey::EditorFieldDepthHelp,
);
const SAFE_Z: Row = row(
    Group::Heights,
    "safe_z_mm",
    FieldKind::Length,
    StrKey::EditorFieldSafeZ,
    StrKey::EditorFieldSafeZHelp,
);

// ── Rows several kinds share (slice 11, #540). ─────────────────────────

const STEP_DOWN: Row = tool_row(
    Group::Depth,
    "step_down_mm",
    FieldKind::Length,
    StrKey::EditorFieldStepDown,
    StrKey::EditorFieldStepDownHelp,
    ToolDefault::StepDown,
);
/// How the depth is divided into passes (format 32; the maintainer's
/// request, 2026-11-29), under the step-down.
const DEPTH_PASSES: Row = row(
    Group::Depth,
    "depth_passes",
    FieldKind::Choice(DEPTH_PASS_KINDS),
    StrKey::EditorFieldDepthPasses,
    StrKey::EditorFieldDepthPassesHelp,
);
const THROUGH_CUT_ALLOWANCE: Row = row(
    Group::Depth,
    "through_cut_allowance_mm",
    FieldKind::Length,
    StrKey::EditorFieldThroughCutAllowance,
    StrKey::EditorFieldThroughCutAllowanceHelp,
);
const DIRECTION: Row = row(
    Group::Strategy,
    "direction",
    FieldKind::Choice(DIRECTIONS),
    StrKey::EditorFieldDirection,
    StrKey::EditorFieldDirectionHelp,
);
/// Direction of a Pocket and a Surface Rough, whose raster lines go
/// back and forth whatever it is (both-ways addendum, capability 200).
const RASTER_DIRECTION: Row = row(
    Group::Strategy,
    "direction",
    FieldKind::Choice(DIRECTIONS),
    StrKey::EditorFieldDirection,
    StrKey::EditorFieldRasterDirectionHelp,
);
const ENTRY: Row = row(
    Group::EntryAndLeads,
    "entry",
    FieldKind::Choice(ENTRIES),
    StrKey::EditorFieldEntry,
    StrKey::EditorFieldEntryHelp,
);
const ENTRY_RAMP_ANGLE: Row = row(
    Group::EntryAndLeads,
    "entry.ramp.angle_deg",
    FieldKind::Angle,
    StrKey::EditorFieldRampAngle,
    StrKey::EditorFieldRampAngleHelp,
);
const ENTRY_HELIX_DIAMETER: Row = row(
    Group::EntryAndLeads,
    "entry.helix.diameter_fraction",
    FieldKind::Percentage,
    StrKey::EditorFieldHelixDiameter,
    StrKey::EditorFieldHelixDiameterHelp,
);
const ENTRY_HELIX_ANGLE: Row = row(
    Group::EntryAndLeads,
    "entry.helix.angle_deg",
    FieldKind::Angle,
    StrKey::EditorFieldHelixAngle,
    StrKey::EditorFieldHelixAngleHelp,
);
const CORNER_RELIEF: Row = row(
    Group::CornersAndTabs,
    "corner_relief",
    FieldKind::Choice(CORNER_RELIEFS),
    StrKey::EditorFieldCornerRelief,
    StrKey::EditorFieldCornerReliefHelp,
)
.summarised(StrKey::EditorSummaryRelief);
const MACHINING_ORDER: Row = row(
    Group::Order,
    "machining_order",
    FieldKind::Choice(ORDERS),
    StrKey::EditorFieldMachiningOrder,
    StrKey::EditorFieldMachiningOrderHelp,
);

/// Stop after (stop-after spec, capability 243): the program ends after
/// the operation. A switch, every kind's, at the end of its Order.
const STOP_AFTER: Row = row(
    Group::Order,
    STOP_AFTER_KEY,
    FieldKind::Toggle(stop_template),
    StrKey::EditorFieldStopAfter,
    StrKey::EditorFieldStopAfterHelp,
);
/// The stop's note, under its switch while it is on.
const STOP_NOTE: Row = row(
    Group::Order,
    "stop_after.note",
    FieldKind::Note,
    StrKey::EditorFieldStopNote,
    StrKey::EditorFieldStopNoteHelp,
);

/// The key of every kind's Stop after row.
pub const STOP_AFTER_KEY: &str = "stop_after";

/// What turning Stop after on writes: a stop with no note.
fn stop_template(_: &Project) -> Value {
    json!({ "note": "" })
}

// ── Choices. ───────────────────────────────────────────────────────────

/// `init`'s ramp angle, degrees: the angle a ramp or a helix starts at.
fn init_ramp_angle_deg() -> f64 {
    match dc_job::project_from::default_profile(Vec::new(), dc_project::ToolId::new("")).entry {
        dc_project::Entry::Ramp { angle_deg } | dc_project::Entry::Helix { angle_deg, .. } => {
            angle_deg
        }
        dc_project::Entry::Plunge => 0.0,
    }
}

/// A helix's diameter as a share of the bit's, as the plaque's Panel
/// pocket enters (the phase 2 quick start).
const HELIX_DIAMETER_FRACTION: f64 = 0.8;

/// The lead the plaque's Cut out has (the phase 2 quick start): 3 mm, 90°
/// (`init`'s sweep), out too, 1 mm past the start.
fn lead_template(_: &Project) -> Value {
    json!({ "radius_mm": 3.0, "sweep_deg": 90.0, "lead_out": true, "overcut_mm": 1.0 })
}

/// A last pass with the Profile chapter's 0.5 mm skin and the usual depth
/// passes: no depth of the app's own (S20).
fn last_pass_template(_: &Project) -> Value {
    json!({ "stock_to_leave_mm": 0.5, "thickness_mm": null, "reverse": false })
}

/// A start point at the stock's centre, to be typed or picked.
fn near_template(project: &Project) -> Value {
    json!({ "x_mm": project.stock.width_mm / 2.0, "y_mm": project.stock.height_mm / 2.0 })
}

/// A point at the start of a path, as a share of its length.
fn start_fraction_template(_: &Project) -> Value {
    json!({ "length_fraction": 0.0 })
}

/// A point at the end of a path, as a share of its length.
fn end_fraction_template(_: &Project) -> Value {
    json!({ "length_fraction": 1.0 })
}

/// A distance of 0 from an end of a path: the end itself.
fn zero_distance_template(_: &Project) -> Value {
    json!({ "distance_mm": 0.0 })
}

/// A ramp at `init`'s angle.
fn ramp_template(_: &Project) -> Value {
    json!({ "angle_deg": init_ramp_angle_deg() })
}

/// A helix at `init`'s angle.
fn helix_template(_: &Project) -> Value {
    json!({ "diameter_fraction": HELIX_DIAMETER_FRACTION, "angle_deg": init_ramp_angle_deg() })
}

/// `init`'s tab request (`dc_job::project_from::default_profile`): four
/// 8 × 3 mm rect tabs, not on holes, off the corners.
fn tab_request_template(_: &Project) -> Value {
    dc_job::project_from::default_profile(Vec::new(), dc_project::ToolId::new(""))
        .tabs
        .and_then(|tabs| serde_json::to_value(tabs).ok())
        .unwrap_or(Value::Null)
}

/// `init`'s count of tabs on each outline.
fn tab_count_template(project: &Project) -> Value {
    let request = tab_request_template(project);
    let count = get(&request, "placement.count")
        .cloned()
        .unwrap_or(Value::Null);
    json!({ "count": count })
}

/// No distances yet: the user types them, measured along each path from
/// its start, which the editor cannot know.
fn tab_distances_template(_: &Project) -> Value {
    json!({ "distances_mm": [] })
}

/// A raster at 0°, along X, as the Pocket chapter's settings table and the
/// plaque's Panel write it.
fn raster_template(_: &Project) -> Value {
    json!({ "angle_deg": 0.0 })
}

/// A peck cycle as the Drill chapter's Peck section starts one: the
/// tool's step-down (`null`, no depth of the app's own), a full retract.
fn peck_template(_: &Project) -> Value {
    json!({ "peck_depth_mm": null, "retract": "full" })
}

/// A countersink as the Drill chapter writes one, opening the chapter's
/// 6 mm mouth in the stock top (a start depth of 0), its start plane not
/// vouched for. Its depth follows from the mouth and the bit (S18).
fn countersink_template(_: &Project) -> Value {
    json!({
        "diameter_mm": 6.0,
        "start_depth_mm": 0.0,
        "start_plane_cleared_externally": false,
    })
}

/// A chip-break retract with the Drill chapter's 0.5 mm gap.
fn chip_break_template(_: &Project) -> Value {
    json!({ "gap_mm": 0.5 })
}

/// An option written as its plain tag.
const fn tag(label: StrKey, tag: &'static str) -> ChoiceOption {
    ChoiceOption {
        label,
        tag,
        value: OptionValue::Tag,
    }
}

/// An option written as a one-key object over `data`.
const fn variant(label: StrKey, tag: &'static str, data: Template) -> ChoiceOption {
    ChoiceOption {
        label,
        tag,
        value: OptionValue::Variant(data),
    }
}

const SIDES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceInside, "inside"),
    tag(StrKey::EditorChoiceOutside, "outside"),
    tag(StrKey::EditorChoiceOnLine, "on_line"),
    tag(StrKey::EditorChoiceLeft, "left"),
    tag(StrKey::EditorChoiceRight, "right"),
];
const DIRECTIONS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceClimb, "climb"),
    tag(StrKey::EditorChoiceConventional, "conventional"),
];
const STARTS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceAuto, "auto"),
    tag(StrKey::EditorChoiceFirstVertex, "first_vertex"),
    variant(StrKey::EditorChoiceNear, "near", near_template),
];
/// Where an Engrave enters each path (format 31). A percentage starts at
/// 0 and a distance at 0, the path's own first point and ends, so that
/// choosing one moves nothing until a value is typed; a point starts at
/// the stock's centre, as a start point does.
const ENTER_POINTS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceAuto, "auto"),
    variant(
        StrKey::EditorChoiceFraction,
        "fraction",
        start_fraction_template,
    ),
    variant(
        StrKey::EditorChoiceFromStart,
        "from_start",
        zero_distance_template,
    ),
    variant(
        StrKey::EditorChoiceFromEnd,
        "from_end",
        zero_distance_template,
    ),
    variant(StrKey::EditorChoiceNear, "near", near_template),
];
/// Where an Engrave leaves each path, as [`ENTER_POINTS`]; a percentage
/// starts at 100, the path's last point.
const LEAVE_POINTS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceAuto, "auto"),
    variant(
        StrKey::EditorChoiceFraction,
        "fraction",
        end_fraction_template,
    ),
    variant(
        StrKey::EditorChoiceFromStart,
        "from_start",
        zero_distance_template,
    ),
    variant(
        StrKey::EditorChoiceFromEnd,
        "from_end",
        zero_distance_template,
    ),
    variant(StrKey::EditorChoiceNear, "near", near_template),
];
const ENTRIES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoicePlunge, "plunge"),
    variant(StrKey::EditorChoiceRamp, "ramp", ramp_template),
    variant(StrKey::EditorChoiceHelix, "helix", helix_template),
];
const CORNER_RELIEFS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceNone, "none"),
    tag(StrKey::EditorChoiceDogbone, "dogbone"),
    tag(StrKey::EditorChoiceTBone, "t_bone"),
];
const DEPTH_PASS_KINDS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceEven, "even"),
    tag(StrKey::EditorChoiceFullStepsFirst, "full_steps_first"),
];
const ORDERS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceFullDepthFirst, "full_depth_first"),
    tag(StrKey::EditorChoicePassFirst, "pass_first"),
];
/// A tab request's placement, internally tagged (`{ "kind": "count",
/// "count": 4 }`).
const TAB_PLACEMENTS: &[ChoiceOption] = &[
    ChoiceOption {
        label: StrKey::EditorChoiceCount,
        tag: "count",
        value: OptionValue::Tagged(tab_count_template),
    },
    ChoiceOption {
        label: StrKey::EditorChoiceAtDistances,
        tag: "at_distances",
        value: OptionValue::Tagged(tab_distances_template),
    },
];
const TAB_SHAPES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceRect, "rect"),
    tag(StrKey::EditorChoiceSmooth, "smooth"),
];
/// A Pocket's clearance strategy; a carve's clearing pass has the same.
const CLEARANCE_STRATEGIES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceOffset, "offset"),
    variant(StrKey::EditorChoiceRaster, "raster", raster_template),
];
const WALL_PASSES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceLast, "last"),
    tag(StrKey::EditorChoiceFirst, "first"),
    tag(StrKey::EditorChoiceNone, "none"),
];
/// A Drill's cycle (slice 12, #541).
const DRILL_CYCLES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceSimple, "simple"),
    variant(StrKey::EditorChoicePeck, "peck", peck_template),
    variant(
        StrKey::EditorChoiceCountersink,
        "countersink",
        countersink_template,
    ),
];
/// How a peck cycle retracts between pecks (slice 12, #541).
const PECK_RETRACTS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceFull, "full"),
    variant(
        StrKey::EditorChoiceChipBreak,
        "chip_break",
        chip_break_template,
    ),
];

/// A V-Carve's offset rings as the V-Carve chapter writes them: 0.5 mm
/// apart, in `init`'s direction.
fn v_carve_offset_template(_: &Project) -> Value {
    let init = dc_job::project_from::default_profile(Vec::new(), dc_project::ToolId::new(""));
    json!({ "step_over_mm": 0.5, "direction": init.direction })
}

/// Whether a carve's record has a clearing pass, so its `depth_passes`
/// divides something (format 32).
fn has_clearing(record: &Value) -> bool {
    get(record, "clearing")
        .and_then(Value::as_array)
        .is_some_and(|passes| !passes.is_empty())
}

/// Whether an Inlay's record has a clearing pass or a cut-out, so its
/// `depth_passes` divides something (format 32).
fn has_clearing_or_cut_out(record: &Value) -> bool {
    has_clearing(record) || get(record, "cut_out").is_some_and(|cut_out| !cut_out.is_null())
}

/// A V-Carve's strategy (slice 13, #542).
const V_CARVE_STRATEGIES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceMedial, "medial"),
    variant(
        StrKey::EditorChoiceOffset,
        "offset",
        v_carve_offset_template,
    ),
];

/// A Photo V-Carve's strategy (slice 15, #544): one set of grooves, or a
/// second across the first.
const PHOTO_STRATEGIES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceRaster, "raster"),
    tag(StrKey::EditorChoiceHatch, "hatch"),
];

// ── The tables. ────────────────────────────────────────────────────────

/// Capability 68's Profile line, every field.
const PROFILE: &[Row] = &[
    TARGETS,
    TOOL,
    row(
        Group::Setup,
        "side",
        FieldKind::Choice(SIDES),
        StrKey::EditorFieldSide,
        StrKey::EditorFieldSideHelp,
    ),
    DEPTH,
    // A tab request: none, a count, or distances; its sizes stay in
    // Corners and tabs (capability 66a).
    row(
        Group::Setup,
        "tabs",
        FieldKind::TabRequest,
        StrKey::EditorFieldTabs,
        StrKey::EditorFieldTabsHelp,
    ),
    row(
        Group::Setup,
        "tabs.placement",
        FieldKind::Choice(TAB_PLACEMENTS),
        StrKey::EditorFieldTabPlacement,
        StrKey::EditorFieldTabPlacementHelp,
    ),
    row(
        Group::Setup,
        "tabs.placement.count",
        FieldKind::Count,
        StrKey::EditorFieldTabCount,
        StrKey::EditorFieldTabCountHelp,
    ),
    row(
        Group::Setup,
        "tabs.placement.distances_mm",
        FieldKind::LengthList,
        StrKey::EditorFieldTabDistances,
        StrKey::EditorFieldTabDistancesHelp,
    ),
    STEP_DOWN,
    DEPTH_PASSES,
    THROUGH_CUT_ALLOWANCE,
    DIRECTION,
    // Both ways on open paths (both-ways addendum, capability 203):
    // offered where the Profile can cut one.
    ruled(
        Group::Strategy,
        "alternate_direction",
        FieldKind::Checkbox,
        StrKey::EditorFieldAlternateDirection,
        StrKey::EditorFieldProfileAlternateDirectionHelp,
        cuts_open_paths,
    ),
    row(
        Group::Strategy,
        "start",
        FieldKind::Choice(STARTS),
        StrKey::EditorFieldStart,
        StrKey::EditorFieldStartHelp,
    )
    .summarised(StrKey::EditorSummaryStart),
    row(
        Group::Strategy,
        "start.near",
        FieldKind::PointPick,
        StrKey::EditorFieldStartPick,
        StrKey::EditorFieldStartPickHelp,
    ),
    row(
        Group::Strategy,
        "start.near.x_mm",
        FieldKind::Length,
        StrKey::EditorFieldStartX,
        StrKey::EditorFieldStartXHelp,
    ),
    row(
        Group::Strategy,
        "start.near.y_mm",
        FieldKind::Length,
        StrKey::EditorFieldStartY,
        StrKey::EditorFieldStartYHelp,
    ),
    row(
        Group::Strategy,
        "last_pass",
        FieldKind::Toggle(last_pass_template),
        StrKey::EditorFieldLastPass,
        StrKey::EditorFieldLastPassHelp,
    ),
    row(
        Group::Strategy,
        "last_pass.stock_to_leave_mm",
        FieldKind::Length,
        StrKey::EditorFieldLastPassStock,
        StrKey::EditorFieldLastPassStockHelp,
    ),
    row(
        Group::Strategy,
        "last_pass.thickness_mm",
        FieldKind::Length,
        StrKey::EditorFieldLastPassThickness,
        StrKey::EditorFieldLastPassThicknessHelp,
    ),
    row(
        Group::Strategy,
        "last_pass.reverse",
        FieldKind::Checkbox,
        StrKey::EditorFieldLastPassReverse,
        StrKey::EditorFieldLastPassReverseHelp,
    ),
    ENTRY,
    ENTRY_RAMP_ANGLE,
    ENTRY_HELIX_DIAMETER,
    ENTRY_HELIX_ANGLE,
    row(
        Group::EntryAndLeads,
        "lead",
        FieldKind::Toggle(lead_template),
        StrKey::EditorFieldLead,
        StrKey::EditorFieldLeadHelp,
    ),
    row(
        Group::EntryAndLeads,
        "lead.radius_mm",
        FieldKind::Length,
        StrKey::EditorFieldLeadRadius,
        StrKey::EditorFieldLeadRadiusHelp,
    ),
    row(
        Group::EntryAndLeads,
        "lead.sweep_deg",
        FieldKind::Angle,
        StrKey::EditorFieldLeadSweep,
        StrKey::EditorFieldLeadSweepHelp,
    ),
    row(
        Group::EntryAndLeads,
        "lead.lead_out",
        FieldKind::Checkbox,
        StrKey::EditorFieldLeadOut,
        StrKey::EditorFieldLeadOutHelp,
    ),
    row(
        Group::EntryAndLeads,
        "lead.overcut_mm",
        FieldKind::Length,
        StrKey::EditorFieldLeadOvercut,
        StrKey::EditorFieldLeadOvercutHelp,
    ),
    CORNER_RELIEF,
    row(
        Group::CornersAndTabs,
        "tabs.width_mm",
        FieldKind::Length,
        StrKey::EditorFieldTabWidth,
        StrKey::EditorFieldTabWidthHelp,
    ),
    row(
        Group::CornersAndTabs,
        "tabs.height_mm",
        FieldKind::Length,
        StrKey::EditorFieldTabHeight,
        StrKey::EditorFieldTabHeightHelp,
    ),
    row(
        Group::CornersAndTabs,
        "tabs.shape",
        FieldKind::Choice(TAB_SHAPES),
        StrKey::EditorFieldTabShape,
        StrKey::EditorFieldTabShapeHelp,
    ),
    row(
        Group::CornersAndTabs,
        "tabs.on_holes",
        FieldKind::Checkbox,
        StrKey::EditorFieldTabOnHoles,
        StrKey::EditorFieldTabOnHolesHelp,
    ),
    row(
        Group::CornersAndTabs,
        "tabs.avoid_corners",
        FieldKind::Checkbox,
        StrKey::EditorFieldTabAvoidCorners,
        StrKey::EditorFieldTabAvoidCornersHelp,
    ),
    MACHINING_ORDER,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Capability 68's Pocket line, every field (slice 11, #540).
const POCKET: &[Row] = &[
    TARGETS,
    TOOL,
    DEPTH,
    row(
        Group::Setup,
        "strategy",
        FieldKind::Choice(CLEARANCE_STRATEGIES),
        StrKey::EditorFieldStrategy,
        StrKey::EditorFieldStrategyHelp,
    ),
    STEP_DOWN,
    DEPTH_PASSES,
    row(
        Group::Depth,
        "stock_to_leave_mm",
        FieldKind::Length,
        StrKey::EditorFieldStockToLeave,
        StrKey::EditorFieldStockToLeaveHelp,
    ),
    THROUGH_CUT_ALLOWANCE,
    // The raster's angle stays with how the cut covers its shapes (mock-up
    // 05), its strategy chosen in Setup; the direction before the wall
    // pass, so a closed Strategy reads `Raster 0°, climb, wall last`.
    row(
        Group::Strategy,
        "strategy.raster.angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldRasterAngle,
        StrKey::EditorFieldRasterAngleHelp,
    )
    .summarised(StrKey::EditorSummaryRaster),
    RASTER_DIRECTION,
    row(
        Group::Strategy,
        "wall_pass",
        FieldKind::Choice(WALL_PASSES),
        StrKey::EditorFieldWallPass,
        StrKey::EditorFieldWallPassHelp,
    )
    .summarised(StrKey::EditorSummaryWallPass),
    tool_row(
        Group::Strategy,
        "step_over_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldStepOver,
        StrKey::EditorFieldStepOverHelp,
        ToolDefault::StepOver,
    ),
    row(
        Group::Strategy,
        "rest_of",
        FieldKind::EarlierPocket,
        StrKey::EditorFieldRestOf,
        StrKey::EditorFieldRestOfHelp,
    ),
    ENTRY,
    ENTRY_RAMP_ANGLE,
    ENTRY_HELIX_DIAMETER,
    ENTRY_HELIX_ANGLE,
    CORNER_RELIEF,
    MACHINING_ORDER,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Capability 68's Engrave line, every field (slice 11, #540).
/// Whether an Engrave runs each path from one end to the other: it says
/// neither where the bit enters nor where it leaves.
/// A Profile cut On line, Left or Right, the sides that cut open paths.
fn cuts_open_paths(record: &Value) -> bool {
    matches!(record["side"].as_str(), Some("on_line" | "left" | "right"))
}

fn runs_end_to_end(record: &Value) -> bool {
    record["enter"] == "auto" && record["leave"] == "auto"
}

const ENGRAVE: &[Row] = &[
    TARGETS,
    TOOL,
    DEPTH,
    STEP_DOWN,
    DEPTH_PASSES,
    THROUGH_CUT_ALLOWANCE,
    // Not while the path is entered or left at a point of its own: every
    // pass then enters and leaves there, and none runs backwards.
    ruled(
        Group::Strategy,
        "alternate_direction",
        FieldKind::Checkbox,
        StrKey::EditorFieldAlternateDirection,
        StrKey::EditorFieldAlternateDirectionHelp,
        runs_end_to_end,
    ),
    // Where the bit enters and leaves each path (format 31): a choice,
    // and the chosen point's value under it.
    row(
        Group::Strategy,
        "enter",
        FieldKind::Choice(ENTER_POINTS),
        StrKey::EditorFieldEnterAt,
        StrKey::EditorFieldEnterAtHelp,
    )
    .summarised(StrKey::EditorSummaryEnter),
    row(
        Group::Strategy,
        "enter.fraction.length_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldAlongPercentage,
        StrKey::EditorFieldAlongPercentageHelp,
    ),
    row(
        Group::Strategy,
        "enter.from_start.distance_mm",
        FieldKind::Length,
        StrKey::EditorFieldAlongDistance,
        StrKey::EditorFieldFromStartHelp,
    ),
    row(
        Group::Strategy,
        "enter.from_end.distance_mm",
        FieldKind::Length,
        StrKey::EditorFieldAlongDistance,
        StrKey::EditorFieldFromEndHelp,
    ),
    row(
        Group::Strategy,
        "enter.near",
        FieldKind::PointPick,
        StrKey::EditorFieldEnterPick,
        StrKey::EditorFieldEnterPickHelp,
    ),
    row(
        Group::Strategy,
        "enter.near.x_mm",
        FieldKind::Length,
        StrKey::EditorFieldEnterX,
        StrKey::EditorFieldEnterXHelp,
    ),
    row(
        Group::Strategy,
        "enter.near.y_mm",
        FieldKind::Length,
        StrKey::EditorFieldEnterY,
        StrKey::EditorFieldEnterYHelp,
    ),
    row(
        Group::Strategy,
        "leave",
        FieldKind::Choice(LEAVE_POINTS),
        StrKey::EditorFieldLeaveAt,
        StrKey::EditorFieldLeaveAtHelp,
    )
    .summarised(StrKey::EditorSummaryLeave),
    row(
        Group::Strategy,
        "leave.fraction.length_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldAlongPercentage,
        StrKey::EditorFieldAlongPercentageHelp,
    ),
    row(
        Group::Strategy,
        "leave.from_start.distance_mm",
        FieldKind::Length,
        StrKey::EditorFieldAlongDistance,
        StrKey::EditorFieldFromStartHelp,
    ),
    row(
        Group::Strategy,
        "leave.from_end.distance_mm",
        FieldKind::Length,
        StrKey::EditorFieldAlongDistance,
        StrKey::EditorFieldFromEndHelp,
    ),
    row(
        Group::Strategy,
        "leave.near",
        FieldKind::PointPick,
        StrKey::EditorFieldLeavePick,
        StrKey::EditorFieldLeavePickHelp,
    ),
    row(
        Group::Strategy,
        "leave.near.x_mm",
        FieldKind::Length,
        StrKey::EditorFieldLeaveX,
        StrKey::EditorFieldLeaveXHelp,
    ),
    row(
        Group::Strategy,
        "leave.near.y_mm",
        FieldKind::Length,
        StrKey::EditorFieldLeaveY,
        StrKey::EditorFieldLeaveYHelp,
    ),
    MACHINING_ORDER,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Whether a Drill's record is not a countersink, whose depth follows
/// from its tool and mouth (format 21), so its `depth_mm` is unused.
fn not_countersink(record: &Value) -> bool {
    get(record, "cycle.countersink").is_none()
}

/// Whether a Drill's `allow_tool_wider_than_hole` is read: by every cycle
/// but a countersink, whose bit is wider than its hole by design. A
/// countersink that sets it anyway shows the row, marked with
/// validation's `countersink_ignores_tool_width`, so it can be cleared.
fn tool_width_read(record: &Value) -> bool {
    not_countersink(record) || get(record, "allow_tool_wider_than_hole") == Some(&Value::Bool(true))
}

/// Capability 68's Drill line, every field (slice 12, #541; mock-up 07):
/// a countersink's depth is derived and shown in place of the typed one
/// (S18), and the cycle's rows follow the cycle.
const DRILL: &[Row] = &[
    TARGETS,
    TOOL,
    row(
        Group::Setup,
        "cycle",
        FieldKind::Choice(DRILL_CYCLES),
        StrKey::EditorFieldCycle,
        StrKey::EditorFieldCycleHelp,
    ),
    ruled(
        Group::Setup,
        "depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldDepth,
        StrKey::EditorFieldDepthHelp,
        not_countersink,
    ),
    // A countersink's mouth and its derived depth in the depth's place
    // (capability 66a; mock-up 07).
    row(
        Group::Setup,
        "cycle.countersink.diameter_mm",
        FieldKind::Length,
        StrKey::EditorFieldMouthDiameter,
        StrKey::EditorFieldMouthDiameterHelp,
    ),
    row(
        Group::Setup,
        "cycle.countersink",
        FieldKind::CountersinkDepth,
        StrKey::EditorFieldCountersinkDepth,
        StrKey::EditorFieldCountersinkDepthHelp,
    ),
    row(
        Group::Depth,
        "retract_mm",
        FieldKind::Length,
        StrKey::EditorFieldRetractHeight,
        StrKey::EditorFieldRetractHeightHelp,
    ),
    THROUGH_CUT_ALLOWANCE,
    tool_row(
        Group::Strategy,
        "cycle.peck.peck_depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldPeckDepth,
        StrKey::EditorFieldPeckDepthHelp,
        ToolDefault::StepDown,
    ),
    row(
        Group::Strategy,
        "cycle.peck.retract",
        FieldKind::Choice(PECK_RETRACTS),
        StrKey::EditorFieldPeckRetract,
        StrKey::EditorFieldPeckRetractHelp,
    )
    .summarised(StrKey::EditorSummaryRetract),
    row(
        Group::Strategy,
        "cycle.peck.retract.chip_break.gap_mm",
        FieldKind::Length,
        StrKey::EditorFieldChipBreakGap,
        StrKey::EditorFieldChipBreakGapHelp,
    ),
    row(
        Group::Strategy,
        "cycle.countersink.start_depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldCountersinkStartDepth,
        StrKey::EditorFieldCountersinkStartDepthHelp,
    ),
    row(
        Group::Strategy,
        "cycle.countersink.start_plane_cleared_externally",
        FieldKind::Checkbox,
        StrKey::EditorFieldCountersinkCleared,
        StrKey::EditorFieldCountersinkClearedHelp,
    ),
    row(
        Group::Strategy,
        "dwell_s",
        FieldKind::Seconds,
        StrKey::EditorFieldDwell,
        StrKey::EditorFieldDwellHelp,
    ),
    ruled(
        Group::Strategy,
        "allow_tool_wider_than_hole",
        FieldKind::Checkbox,
        StrKey::EditorFieldAllowToolWider,
        StrKey::EditorFieldAllowToolWiderHelp,
        tool_width_read,
    ),
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Capability 68's Bore line, every field (slice 12, #541; mock-up 07).
const BORE: &[Row] = &[
    TARGETS,
    TOOL,
    DEPTH,
    tool_row(
        Group::Depth,
        "pitch_mm",
        FieldKind::Length,
        StrKey::EditorFieldPitch,
        StrKey::EditorFieldPitchHelp,
        ToolDefault::StepDown,
    ),
    row(
        Group::Depth,
        "stock_to_leave_mm",
        FieldKind::Length,
        StrKey::EditorFieldBoreStockToLeave,
        StrKey::EditorFieldBoreStockToLeaveHelp,
    ),
    THROUGH_CUT_ALLOWANCE,
    DIRECTION,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Capability 68's V-Carve line, every field (slice 13, #542; mock-up
/// 06, left). A V-Carve has no `depth_mm`: its depth follows its shapes,
/// clamped by the flat depth, which is off at `null` and never set by the
/// app (S20). The clearing passes are one block ([`CLEARING_PASS`] are
/// each pass's rows).
const V_CARVE: &[Row] = &[
    TARGETS,
    TOOL,
    row(
        Group::Setup,
        "flat_depth_mm",
        FieldKind::SwitchedLength,
        StrKey::EditorFieldFlatDepth,
        StrKey::EditorFieldFlatDepthHelp,
    ),
    row(
        Group::Setup,
        "clearing",
        FieldKind::ClearingList,
        StrKey::EditorFieldClearing,
        StrKey::EditorFieldClearingHelp,
    ),
    row(
        Group::Depth,
        "start_depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldStartDepth,
        StrKey::EditorFieldStartDepthHelp,
    ),
    row(
        Group::Depth,
        "start_plane_cleared_externally",
        FieldKind::Checkbox,
        StrKey::EditorFieldStartPlaneCleared,
        StrKey::EditorFieldStartPlaneClearedHelp,
    ),
    // On the model's surface (carved-inlay addendum, capability 213):
    // the switch, and the models under it when there is a choice.
    row(
        Group::Surface,
        "surface_models",
        FieldKind::SurfaceSwitch,
        StrKey::EditorFieldOnSurface,
        StrKey::EditorFieldVcarveOnSurfaceHelp,
    ),
    THROUGH_CUT_ALLOWANCE,
    // Its clearing passes' depth passes: a carve without one has none.
    Row {
        applies: Some(has_clearing),
        ..DEPTH_PASSES
    },
    row(
        Group::Strategy,
        "strategy",
        FieldKind::Choice(V_CARVE_STRATEGIES),
        StrKey::EditorFieldVCarveStrategy,
        StrKey::EditorFieldVCarveStrategyHelp,
    ),
    row(
        Group::Strategy,
        "strategy.offset.step_over_mm",
        FieldKind::Length,
        StrKey::EditorFieldRingStepOver,
        StrKey::EditorFieldRingStepOverHelp,
    ),
    row(
        Group::Strategy,
        "strategy.offset.direction",
        FieldKind::Choice(DIRECTIONS),
        StrKey::EditorFieldDirection,
        StrKey::EditorFieldDirectionHelp,
    ),
    tool_row(
        Group::Strategy,
        "step_over_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldFloorStepOver,
        StrKey::EditorFieldFloorStepOverHelp,
        ToolDefault::StepOver,
    ),
    MACHINING_ORDER,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// One clearing pass's rows (capability 70; slice 13, #542), their key
/// paths under the pass (`entry.ramp.angle_deg`): a V-Carve's and an
/// Inlay's `clearing` items. The list's block walks them for each pass at
/// its own key path ([`super::clearing::rows`], `clearing[1].tool`), with
/// the renderers every row has. The tool is an end mill's; the strategy,
/// direction and entry are a Pocket's.
pub const CLEARING_PASS: &[Row] = &[
    row(
        Group::Strategy,
        "tool",
        FieldKind::ToolPicker,
        StrKey::EditorFieldPassTool,
        StrKey::EditorFieldPassToolHelp,
    ),
    row(
        Group::Strategy,
        "strategy",
        FieldKind::Choice(CLEARANCE_STRATEGIES),
        StrKey::EditorFieldClearance,
        StrKey::EditorFieldClearanceHelp,
    ),
    row(
        Group::Strategy,
        "strategy.raster.angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldRasterAngle,
        StrKey::EditorFieldRasterAngleHelp,
    ),
    row(
        Group::Strategy,
        "direction",
        FieldKind::Choice(DIRECTIONS),
        StrKey::EditorFieldDirection,
        StrKey::EditorFieldDirectionHelp,
    ),
    row(
        Group::Strategy,
        "entry",
        FieldKind::Choice(ENTRIES),
        StrKey::EditorFieldEntry,
        StrKey::EditorFieldEntryHelp,
    ),
    row(
        Group::Strategy,
        "entry.ramp.angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldRampAngle,
        StrKey::EditorFieldRampAngleHelp,
    ),
    row(
        Group::Strategy,
        "entry.helix.diameter_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldHelixDiameter,
        StrKey::EditorFieldHelixDiameterHelp,
    ),
    row(
        Group::Strategy,
        "entry.helix.angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldHelixAngle,
        StrKey::EditorFieldHelixAngleHelp,
    ),
];

/// What turning on an Inlay's *On the model's surface* writes
/// (capability 205): Raise 6 mm, the margin and the clean-up unset, Flush
/// up on, and the models under the design, which the switch fills in
/// from the operation ([`super::carved::models_under`]).
fn surface_template(_project: &Project) -> Value {
    json!({
        "models": [],
        "raise_mm": dc_project::InlaySurface::RAISE_MM,
        "margin_mm": null,
        "clean_up_mm": null,
        "flush_up": true,
    })
}

/// An Inlay's cut-out as it is switched on (the Inlay chapter's "Cutting
/// the plug free"): the project's smallest flat end mill (the first
/// listed of equals; `""` with none, which validation names), no tabs,
/// and no allowance below the male board until the user types one.
fn cut_out_template(project: &Project) -> Value {
    let tool = super::clearing::tools(project)
        .into_iter()
        .filter(|t| t.diameter_mm.is_finite())
        .fold(None::<&Tool>, |best, t| match best {
            Some(b) if b.diameter_mm <= t.diameter_mm => Some(b),
            _ => Some(t),
        })
        .map_or("", |t| t.id.as_str());
    json!({ "tool": tool, "tabs": null, "through_cut_allowance_mm": 0.0 })
}

/// Capability 68's Inlay line and 68a, every field (slice 14, #543; mock-up
/// 06, right): the values once, for both boards; the male's drawn
/// boundary ([`Row::picks_boundary`]) before the margin and the rounding
/// it replaces; the male board's sizes,
/// the stock's while `null`, and its thickness, required for the male;
/// the derived line under Depth; the clearing list (slice 13's block);
/// the cut-out, off at `null`, with the Profile's tab rows at
/// `cut_out.tabs`. No depth or thickness is ever written by the app
/// (S20).
const INLAY: &[Row] = &[
    TARGETS,
    TOOL,
    row(
        Group::Setup,
        "depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldInlayDepth,
        StrKey::EditorFieldInlayDepthHelp,
    ),
    row(
        Group::Setup,
        "glue_gap_mm",
        FieldKind::Length,
        StrKey::EditorFieldGlueGap,
        StrKey::EditorFieldGlueGapHelp,
    ),
    row(
        Group::Setup,
        "plug_depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldPlugDepth,
        StrKey::EditorFieldPlugDepthHelp,
    ),
    // The drawn edge stands before the margin and the rounding it
    // replaces (phase 3's capability 49f).
    row(
        Group::Depth,
        BOUNDARY_KEY,
        FieldKind::BoundaryPicker,
        StrKey::EditorFieldBoundary,
        StrKey::EditorFieldBoundaryHelp,
    ),
    row(
        Group::Depth,
        "margin_mm",
        FieldKind::Length,
        StrKey::EditorFieldMargin,
        StrKey::EditorFieldMarginHelp,
    ),
    row(
        Group::Depth,
        "outline_rounding_mm",
        FieldKind::SwitchedLength,
        StrKey::EditorFieldOutlineRounding,
        StrKey::EditorFieldOutlineRoundingHelp,
    ),
    THROUGH_CUT_ALLOWANCE,
    // Its clearing passes' and cut-out's depth passes: an Inlay with
    // neither has none.
    Row {
        applies: Some(has_clearing_or_cut_out),
        ..DEPTH_PASSES
    },
    // On the model's surface (carved-inlay addendum, capability 213):
    // off at `null`; on, the pocket follows the carved relief and the
    // male its surface turned over.
    row(
        Group::Surface,
        "surface",
        FieldKind::Toggle(surface_template),
        StrKey::EditorFieldOnSurface,
        StrKey::EditorFieldOnSurfaceHelp,
    ),
    // Shown only when there is a choice ([`super::carved::picks_models`]).
    row(
        Group::Surface,
        "surface.models",
        FieldKind::ModelList,
        StrKey::EditorFieldSurfaceModels,
        StrKey::EditorFieldSurfaceModelsHelp,
    ),
    row(
        Group::Surface,
        "surface.raise_mm",
        FieldKind::Length,
        StrKey::EditorFieldRaise,
        StrKey::EditorFieldRaiseHelp,
    ),
    row(
        Group::Surface,
        "surface.margin_mm",
        FieldKind::SwitchedLength,
        StrKey::EditorFieldSurfaceMargin,
        StrKey::EditorFieldSurfaceMarginHelp,
    ),
    row(
        Group::Surface,
        "surface.clean_up_mm",
        FieldKind::SwitchedLength,
        StrKey::EditorFieldCleanUp,
        StrKey::EditorFieldCleanUpHelp,
    ),
    row(
        Group::Surface,
        "surface.flush_up",
        FieldKind::Checkbox,
        StrKey::EditorFieldFlushUp,
        StrKey::EditorFieldFlushUpHelp,
    ),
    row(
        Group::Depth,
        "male_board",
        FieldKind::InlayDerived,
        StrKey::EditorFieldInlayDerived,
        StrKey::EditorFieldInlayDerivedHelp,
    ),
    // The board's own thickness, first in its group: required for the
    // male to export (capability 66b), so while it is unset the group
    // opens by itself and its closed header carries the warning
    // (capability 66). It stood in Setup until the maintainer's smoke
    // test, where it read as the stock's.
    row(
        Group::MaleBoard,
        "male_board.thickness_mm",
        FieldKind::Length,
        StrKey::EditorFieldMaleThickness,
        StrKey::EditorFieldMaleThicknessHelp,
    ),
    stock_row(
        Group::MaleBoard,
        "male_board.width_mm",
        StrKey::EditorFieldMaleWidth,
        StrKey::EditorFieldMaleWidthHelp,
        StockDefault::Width,
    ),
    stock_row(
        Group::MaleBoard,
        "male_board.height_mm",
        StrKey::EditorFieldMaleHeight,
        StrKey::EditorFieldMaleHeightHelp,
        StockDefault::Height,
    ),
    tool_row(
        Group::Strategy,
        "step_over_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldFloorStepOver,
        StrKey::EditorFieldFloorStepOverHelp,
        ToolDefault::StepOver,
    ),
    row(
        Group::Strategy,
        "clearing",
        FieldKind::ClearingList,
        StrKey::EditorFieldClearing,
        StrKey::EditorFieldInlayClearingHelp,
    ),
    row(
        Group::CutOut,
        "cut_out",
        FieldKind::Toggle(cut_out_template),
        StrKey::EditorFieldCutOut,
        StrKey::EditorFieldCutOutHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tool",
        FieldKind::ToolPicker,
        StrKey::EditorFieldCutOutTool,
        StrKey::EditorFieldCutOutToolHelp,
    )
    // The closed group names the tool by its name alone.
    .summarised(StrKey::EditorSummaryNamed),
    row(
        Group::CutOut,
        "cut_out.tabs",
        FieldKind::Toggle(tab_request_template),
        StrKey::EditorFieldCutOutTabs,
        StrKey::EditorFieldCutOutTabsHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.placement",
        FieldKind::Choice(TAB_PLACEMENTS),
        StrKey::EditorFieldTabPlacement,
        StrKey::EditorFieldTabPlacementHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.placement.count",
        FieldKind::Count,
        StrKey::EditorFieldTabCount,
        StrKey::EditorFieldTabCountHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.placement.distances_mm",
        FieldKind::LengthList,
        StrKey::EditorFieldTabDistances,
        StrKey::EditorFieldTabDistancesHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.width_mm",
        FieldKind::Length,
        StrKey::EditorFieldTabWidth,
        StrKey::EditorFieldTabWidthHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.height_mm",
        FieldKind::Length,
        StrKey::EditorFieldTabHeight,
        StrKey::EditorFieldCutOutTabHeightHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.shape",
        FieldKind::Choice(TAB_SHAPES),
        StrKey::EditorFieldTabShape,
        StrKey::EditorFieldTabShapeHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.on_holes",
        FieldKind::Checkbox,
        StrKey::EditorFieldTabOnHoles,
        StrKey::EditorFieldTabOnHolesHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.tabs.avoid_corners",
        FieldKind::Checkbox,
        StrKey::EditorFieldTabAvoidCorners,
        StrKey::EditorFieldTabAvoidCornersHelp,
    ),
    row(
        Group::CutOut,
        "cut_out.through_cut_allowance_mm",
        FieldKind::Length,
        StrKey::EditorFieldCutOutAllowance,
        StrKey::EditorFieldCutOutAllowanceHelp,
    ),
    MACHINING_ORDER,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Capability 68's Photo V-Carve line, every field (slice 15, #544;
/// mock-up 07, right). It has no targets: Setup opens with its Picture
/// ([`Row::picks_picture`]), then the V-bit and the maximum depth, which
/// is `null` until typed and never set by the app (S20). Its start plane
/// is a V-Carve's; *invert* is with the depths, since it says which
/// pixels are deep. Strategy holds the grooves: how many sets, their
/// direction, their spacing as a percentage of a groove's width at the
/// full depth, and how often the picture is read along one. Heights adds
/// the lift between grooves to safe Z.
const PHOTO_V_CARVE: &[Row] = &[
    row(
        Group::Setup,
        IMAGE_KEY,
        FieldKind::PicturePicker,
        StrKey::EditorFieldPicture,
        StrKey::EditorFieldPictureHelp,
    ),
    TOOL,
    row(
        Group::Setup,
        "max_depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldMaxDepth,
        StrKey::EditorFieldMaxDepthHelp,
    ),
    row(
        Group::Depth,
        "start_depth_mm",
        FieldKind::Length,
        StrKey::EditorFieldStartDepth,
        StrKey::EditorFieldStartDepthHelp,
    ),
    row(
        Group::Depth,
        "start_plane_cleared_externally",
        FieldKind::Checkbox,
        StrKey::EditorFieldStartPlaneCleared,
        StrKey::EditorFieldStartPlaneClearedHelp,
    ),
    row(
        Group::Depth,
        "invert",
        FieldKind::Checkbox,
        StrKey::EditorFieldInvert,
        StrKey::EditorFieldInvertHelp,
    ),
    THROUGH_CUT_ALLOWANCE,
    row(
        Group::Strategy,
        "strategy",
        FieldKind::Choice(PHOTO_STRATEGIES),
        StrKey::EditorFieldPhotoStrategy,
        StrKey::EditorFieldPhotoStrategyHelp,
    ),
    row(
        Group::Strategy,
        "line_angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldLineAngle,
        StrKey::EditorFieldLineAngleHelp,
    )
    .summarised(StrKey::EditorSummaryLineAngle),
    row(
        Group::Strategy,
        "line_spacing_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldLineSpacing,
        StrKey::EditorFieldLineSpacingHelp,
    )
    .summarised(StrKey::EditorSummaryLineSpacing),
    row(
        Group::Strategy,
        "sample_mm",
        FieldKind::Length,
        StrKey::EditorFieldSample,
        StrKey::EditorFieldSampleHelp,
    ),
    SAFE_Z,
    row(
        Group::Heights,
        "stepover_retract_mm",
        FieldKind::Length,
        StrKey::EditorFieldStepoverRetract,
        StrKey::EditorFieldStepoverRetractHelp,
    )
    .summarised(StrKey::EditorSummaryRetract),
    STOP_AFTER,
    STOP_NOTE,
];

// ── The surface operations (phase 7, slice 12). ────────────────────────

/// No shape yet: *Inside shapes* is chosen first, and its shapes then.
fn boundary_shapes_template(_: &Project) -> Value {
    json!({ "within": [], "keep_out": [] })
}

/// Both passes of a cleanup after roughing (capability 146).
fn cleanup_template(_: &Project) -> Value {
    json!({ "walls": true, "floors": true })
}

/// Where a surface operation cuts (capability 145).
const BOUNDARIES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceToModelEdge, "to_model_edge"),
    tag(StrKey::EditorChoiceAroundModel, "around_model"),
    tag(StrKey::EditorChoiceWholeStock, "whole_stock"),
    variant(
        StrKey::EditorChoiceInsideShapes,
        "shapes",
        boundary_shapes_template,
    ),
];
/// The order a Surface Rough clears in (capability 143).
const SURFACE_ORDERS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceByArea, "by_area"),
    tag(StrKey::EditorChoiceByLevel, "by_level"),
];
/// How a Surface Finish lays its passes (capability 144), in
/// [`super::surface::STRATEGIES`]' order.
pub const FINISH_STRATEGIES: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceParallel, "parallel"),
    tag(StrKey::EditorChoiceWaterline, "waterline"),
    tag(StrKey::EditorChoiceConstantScallop, "constant_scallop"),
];
/// Which way a Surface Finish's passes run (capability 144).
const FINISH_DIRECTIONS: &[ChoiceOption] = &[
    tag(StrKey::EditorChoiceConventional, "conventional"),
    tag(StrKey::EditorChoiceClimb, "climb"),
    tag(StrKey::EditorChoiceBothWays, "both_ways"),
];

/// The three Boundary rows both surface kinds have.
const BOUNDARY: Row = row(
    Group::Boundary,
    "boundary",
    FieldKind::Choice(BOUNDARIES),
    StrKey::EditorFieldSurfaceBoundary,
    StrKey::EditorFieldSurfaceBoundaryHelp,
);
/// *Past the edge line* (two-sided functional spec, capability 162;
/// slice 34): how far below the edge line the cut round the models goes.
/// Shown in a two-sided project with the boundary *To the model's
/// edge*, and wherever it is not 0 so its problem can be cleared
/// ([`super::surface::absent`]).
const PAST_EDGE: Row = row(
    Group::Boundary,
    "past_edge_mm",
    FieldKind::Length,
    StrKey::EditorFieldPastEdge,
    StrKey::EditorFieldPastEdgeHelp,
);
const BOUNDARY_WITHIN: Row = row(
    Group::Boundary,
    "boundary.shapes.within",
    FieldKind::ShapeList,
    StrKey::EditorFieldBoundaryWithin,
    StrKey::EditorFieldBoundaryWithinHelp,
)
.summarised(StrKey::EditorSummaryWithin);
const BOUNDARY_KEEP_OUT: Row = row(
    Group::Boundary,
    "boundary.shapes.keep_out",
    FieldKind::ShapeList,
    StrKey::EditorFieldBoundaryKeepOut,
    StrKey::EditorFieldBoundaryKeepOutHelp,
)
.summarised(StrKey::EditorSummaryKeepOut);

/// Whether a Surface Finish's record is a Parallel's.
fn is_parallel(record: &Value) -> bool {
    record["strategy"] == "parallel"
}

/// Whether a Surface Finish's record is a Waterline's, once Waterline
/// is built ([`super::surface::BUILT`]).
pub(super) fn is_built_waterline(record: &Value) -> bool {
    super::surface::BUILT.waterline && record["strategy"] == "waterline"
}

/// Whether the slope range is built ([`super::surface::BUILT`]).
fn slope_range_built(_: &Value) -> bool {
    super::surface::BUILT.slope_range
}

/// Whether the cleanup after roughing is built
/// ([`super::surface::BUILT`]).
fn cleanup_built(_: &Value) -> bool {
    super::surface::BUILT.cleanup
}

/// Capability 143's table, every setting (phase 7, slice 12).
const SURFACE_ROUGH: &[Row] = &[
    TARGETS,
    TOOL,
    STEP_DOWN,
    row(
        Group::Depth,
        "leave_radial_mm",
        FieldKind::Length,
        StrKey::EditorFieldLeaveRadial,
        StrKey::EditorFieldLeaveRadialHelp,
    ),
    row(
        Group::Depth,
        "leave_axial_mm",
        FieldKind::Length,
        StrKey::EditorFieldLeaveAxial,
        StrKey::EditorFieldLeaveAxialHelp,
    ),
    row(
        Group::Strategy,
        "clearance",
        FieldKind::Choice(CLEARANCE_STRATEGIES),
        StrKey::EditorFieldSurfaceClearance,
        StrKey::EditorFieldSurfaceClearanceHelp,
    ),
    row(
        Group::Strategy,
        "clearance.raster.angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldRasterAngle,
        StrKey::EditorFieldRasterAngleHelp,
    ),
    RASTER_DIRECTION,
    tool_row(
        Group::Strategy,
        "step_over_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldStepOver,
        StrKey::EditorFieldSurfaceRoughStepOverHelp,
        ToolDefault::StepOver,
    ),
    // Rest roughing (rest-rough functional spec, capability 225): None,
    // or an earlier enabled Surface Rough on the same side, as a
    // Pocket's Rest of; *Add rest rough* on the row's menu makes one.
    row(
        Group::Strategy,
        "rest_of",
        FieldKind::EarlierPocket,
        StrKey::EditorFieldRestOf,
        StrKey::EditorFieldRestRoughOfHelp,
    ),
    BOUNDARY,
    PAST_EDGE,
    BOUNDARY_WITHIN,
    BOUNDARY_KEEP_OUT,
    ENTRY,
    ENTRY_RAMP_ANGLE,
    ENTRY_HELIX_DIAMETER,
    ENTRY_HELIX_ANGLE,
    row(
        Group::Order,
        "order",
        FieldKind::Choice(SURFACE_ORDERS),
        StrKey::EditorFieldSurfaceOrder,
        StrKey::EditorFieldSurfaceOrderHelp,
    ),
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Capability 144's table (phase 7, slice 12). The rows of what is not
/// built yet are here, behind [`super::surface::BUILT`]: Waterline's
/// Step-down and Adaptive, the slope range, and the cleanup after
/// roughing. Each shows when its flag is set, with nothing else to do
/// here.
const SURFACE_FINISH: &[Row] = &[
    TARGETS,
    TOOL,
    row(
        Group::Setup,
        "strategy",
        FieldKind::Strategy(FINISH_STRATEGIES),
        StrKey::EditorFieldStrategy,
        StrKey::EditorFieldFinishStrategyHelp,
    ),
    Row {
        applies: Some(is_built_waterline),
        ..tool_row(
            Group::Depth,
            "step_down_mm",
            FieldKind::Length,
            StrKey::EditorFieldStepDown,
            StrKey::EditorFieldWaterlineStepDownHelp,
            ToolDefault::StepDown,
        )
    },
    row(
        Group::Depth,
        "leave_mm",
        FieldKind::Length,
        StrKey::EditorFieldStockToLeave,
        StrKey::EditorFieldFinishLeaveHelp,
    ),
    row(
        Group::Strategy,
        "scallop_height_mm",
        FieldKind::Length,
        StrKey::EditorFieldScallopHeight,
        StrKey::EditorFieldScallopHeightHelp,
    )
    .summarised(StrKey::EditorSummaryScallop),
    tool_row(
        Group::Strategy,
        "step_over_fraction",
        FieldKind::Percentage,
        StrKey::EditorFieldStepOver,
        StrKey::EditorFieldFinishStepOverHelp,
        ToolDefault::StepOver,
    ),
    ruled(
        Group::Strategy,
        "angle_deg",
        FieldKind::Angle,
        StrKey::EditorFieldFinishAngle,
        StrKey::EditorFieldFinishAngleHelp,
        is_parallel,
    ),
    row(
        Group::Strategy,
        "direction",
        FieldKind::Choice(FINISH_DIRECTIONS),
        StrKey::EditorFieldDirection,
        StrKey::EditorFieldFinishDirectionHelp,
    ),
    ruled(
        Group::Strategy,
        "adaptive",
        FieldKind::Checkbox,
        StrKey::EditorFieldAdaptive,
        StrKey::EditorFieldAdaptiveHelp,
        is_built_waterline,
    ),
    ruled(
        Group::Strategy,
        "slope_min_deg",
        FieldKind::Angle,
        StrKey::EditorFieldSlopeFrom,
        StrKey::EditorFieldSlopeFromHelp,
        slope_range_built,
    ),
    ruled(
        Group::Strategy,
        "slope_max_deg",
        FieldKind::Angle,
        StrKey::EditorFieldSlopeTo,
        StrKey::EditorFieldSlopeToHelp,
        slope_range_built,
    ),
    ruled(
        Group::Strategy,
        "cleanup",
        FieldKind::Toggle(cleanup_template),
        StrKey::EditorFieldCleanup,
        StrKey::EditorFieldCleanupHelp,
        cleanup_built,
    ),
    ruled(
        Group::Strategy,
        "cleanup.walls",
        FieldKind::Checkbox,
        StrKey::EditorFieldCleanupWalls,
        StrKey::EditorFieldCleanupWallsHelp,
        cleanup_built,
    ),
    ruled(
        Group::Strategy,
        "cleanup.floors",
        FieldKind::Checkbox,
        StrKey::EditorFieldCleanupFloors,
        StrKey::EditorFieldCleanupFloorsHelp,
        cleanup_built,
    ),
    BOUNDARY,
    PAST_EDGE,
    BOUNDARY_WITHIN,
    BOUNDARY_KEEP_OUT,
    SAFE_Z,
    STOP_AFTER,
    STOP_NOTE,
];

/// Every row of `kind`, in render order (capability 68).
#[must_use]
pub const fn table(kind: Kind) -> &'static [Row] {
    match kind {
        Kind::Profile => PROFILE,
        Kind::Pocket => POCKET,
        Kind::Drill => DRILL,
        Kind::Bore => BORE,
        Kind::Engrave => ENGRAVE,
        Kind::VCarve => V_CARVE,
        Kind::Inlay => INLAY,
        Kind::PhotoVCarve => PHOTO_V_CARVE,
        Kind::SurfaceRough => SURFACE_ROUGH,
        Kind::SurfaceFinish => SURFACE_FINISH,
    }
}

/// The rows that apply to `op`, in render order: its kind's whose key
/// path is in its record and whose rule holds.
#[must_use]
pub fn rows(op: &Operation) -> Vec<&'static Row> {
    let Ok(record) = record(op) else {
        return Vec::new();
    };
    table(Kind::of(op))
        .iter()
        .filter(|r| r.applies_to(&record))
        .collect()
}

/// The groups `op` shows, in [`Group::ALL`]'s order, each with its rows;
/// a group with no row for it is left out (capability 66).
#[must_use]
pub fn groups(op: &Operation) -> Vec<(Group, Vec<&'static Row>)> {
    let rows = rows(op);
    Group::ALL
        .into_iter()
        .map(|group| {
            let of: Vec<&'static Row> = rows.iter().copied().filter(|r| r.group == group).collect();
            (group, of)
        })
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
}

/// The row of `op` a finding located at `field` belongs under: of the
/// rows that apply, the one whose key path is the longest that holds the
/// finding's path under `operations[<id>].`; or, for a tool-derived row
/// whose value is `null`, its tool's field (`tools[<tool>].step_down_mm`).
/// `None` for another operation's or the project's fields.
#[must_use]
pub fn row_for(op: &Operation, field: &str) -> Option<&'static Row> {
    let record = record(op).ok()?;
    row_among(&rows(op), &record, op, field)
}

/// [`row_for`] among `applicable`, the rows that apply to `op`, whose
/// record is `record`.
pub(crate) fn row_among(
    applicable: &[&'static Row],
    record: &Value,
    op: &Operation,
    field: &str,
) -> Option<&'static Row> {
    let own = format!("operations[{}].", op.id());
    if let Some(path) = field.strip_prefix(&own) {
        return applicable
            .iter()
            .copied()
            .filter(|r| {
                path.strip_prefix(r.key)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
            })
            .max_by_key(|r| r.key.len());
    }
    let tool = format!("tools[{}].", op.tool());
    let path = field.strip_prefix(&tool)?;
    applicable.iter().copied().find(|r| {
        r.tool_default.is_some_and(|d| d.tool_field() == path)
            && get(record, r.key).is_some_and(Value::is_null)
    })
}
