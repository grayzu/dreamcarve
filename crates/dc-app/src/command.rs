// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Every change to the project (`docs/specs/phase-4/design.md`, "Data model
//! → dc-app"; functional spec, capability 52). A [`Command`] is applied to
//! the current snapshot and returns the next one, never touching the
//! caller's; [`App::run`](crate::App::run) pushes the result to the history
//! under the command's [`label`](Command::label), the text the Edit menu
//! shows. A command that cannot be applied returns a [`CommandError`] and
//! changes nothing.
//!
//! Commands that need geometry the Viewport computes (where a drag ends,
//! which outline a tab snaps to) take the finished value: a `Transform`, a
//! point in definition space. `TransformInstances` applies its delta about
//! the selection's joint bounding-box centre, as capability 58 says.

mod bitmaps;
mod copies;
mod groups;
mod holes;
mod instances;
mod linked;
mod models;
mod operations;
mod shapes;

pub(crate) use bitmaps::{
    check_move as check_bitmap_move, check_opacity as check_bitmap_opacity,
    check_place as check_bitmap_place, check_resize as check_bitmap_resize,
};
pub(crate) use copies::{cut_by, model_tabs_of};
pub use instances::Placing;
pub(crate) use instances::{
    about, bounds as selection_bounds, centre, copy_name, find as find_instance, next_free_id,
};
pub(crate) use linked::{copies_of as linked_copies, share as share_linked};
pub(crate) use models::model_among;
pub(crate) use shapes::keeps_sizes;
pub use shapes::{Edit, NewShape, next_name};

use std::sync::Arc;

use dc_geometry::{Polyline, Transform, approx_eq};
use dc_job::Drawing;
use dc_job::model::{ModelEdit, Placed, Update};
use dc_job::picture::PictureSize;
use dc_project::{
    BitmapId, Face, Grayscale, GroupId, Heights, InstanceId, MachineOrigin, ModelId, ModelSource,
    ModelTab, Operation, OperationId, PlacedTab, PostProcessorRef, Project, Shape, Sides, Stock,
    TabId, Tool, ToolId, Units, switch_post,
};

use crate::arrange::Flip;
use crate::error::CommandError;
use crate::library::trimmed;
use crate::strings::{StrKey, Strings};

/// One whole turn, degrees.
const FULL_TURN_DEG: f64 = 360.0;
/// A turn within this many degrees of a whole one turns nothing.
const NO_TURN_DEG: f64 = 1e-9;
/// Decimals an undo label gives a turn's angle.
const ANGLE_DECIMALS: usize = 2;

/// Whether a copy shares its source's feature definition (phase 6,
/// capability 127a): the **Linked Copies** option, which every kind of
/// copy follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CopyLink {
    /// A linked copy (CONTEXT: Linked Copy): it places its source's
    /// definition, so a change to one is a change to both. The default.
    #[default]
    Linked,
    /// A shape of its own: a definition equal to its source's, under a
    /// new id.
    Own,
}

impl CopyLink {
    /// The option as a box: ticked when copies are linked.
    #[must_use]
    pub const fn is_linked(self) -> bool {
        matches!(self, Self::Linked)
    }

    /// The option the box `linked` stands for.
    #[must_use]
    pub const fn from_linked(linked: bool) -> Self {
        if linked { Self::Linked } else { Self::Own }
    }
}

/// Every change to the project. `apply` is pure; `label` is the undo text.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Replace the stock (size and thickness).
    SetStock(Stock),
    /// Replace the machine origin.
    SetOrigin(MachineOrigin),
    /// Replace the clearance, tool-change and park heights.
    SetHeights(Heights),
    /// Set the flattening tolerance and the arc-fitting tolerance (`None`
    /// writes no arcs).
    SetTolerances {
        /// Flattening tolerance, mm.
        flatten_mm: f64,
        /// Arc-fitting tolerance, mm, or `None` for lines only.
        arc_fit_mm: Option<f64>,
    },
    /// Change the display units; the stored values stay millimetres.
    SetDisplayUnits(Units),
    /// Switch to another bundled post-processor at its latest version,
    /// keeping the settings it can use ([`dc_project::switch_post`]).
    SwitchPost {
        /// The bundled definition's id.
        id: String,
    },
    /// Replace the post-processor settings (file extension, spindle
    /// control, tool-change mode, decimals, canned cycles).
    SetPostSettings(PostProcessorRef),
    /// Add tools under ids the project does not have.
    AddTools(Vec<Tool>),
    /// Add a tool and choose it for an operation, as one step: *Add from
    /// library…* in an operation's Tool picker. `operation` is the
    /// operation as it is to be, its tool already the new one's id.
    AddToolForOperation {
        /// The tool, under an id the project does not have.
        tool: Tool,
        /// The operation with the tool chosen.
        operation: Box<Operation>,
    },
    /// *New tool* (capability 63): add a tool made from scratch, under an
    /// id the project does not have; labelled *New tool “tool4”*.
    NewTool(Tool),
    /// Replace the tool with the same id.
    UpdateTool(Tool),
    /// Delete a tool no operation uses.
    DeleteTool(ToolId),
    /// Append a drawing's shapes, placed as drawn (capability 55). `name`
    /// is the file's, for the label.
    ImportDrawing {
        /// The imported drawing.
        drawing: Drawing,
        /// The drawing's file name.
        name: String,
    },
    /// Append a picture as the next bitmap, at the stock's bottom-left
    /// corner, as `dreamcarve image add` adds it (capability 56). The
    /// bitmap is named by the file's stem.
    ImportPicture {
        /// The picture's file name, for the label.
        name: String,
        /// The picture decoded to the grayscale a bitmap stores, shared
        /// with the sheet that decoded it.
        pixels: Arc<Grayscale>,
        /// The footprint's width or height; the other follows the pixels.
        size: PictureSize,
    },
    /// Set the `visible` and `locked` flags given on bitmaps (a Pictures
    /// row's eye and padlock, capability 57).
    SetBitmapFlags {
        /// The bitmaps.
        ids: Vec<BitmapId>,
        /// The new `visible`, when it changes.
        visible: Option<bool>,
        /// The new `locked`, when it changes.
        locked: Option<bool>,
    },
    /// Rename a bitmap.
    RenameBitmap {
        /// The bitmap.
        id: BitmapId,
        /// Its new name.
        name: String,
    },
    /// Remove bitmaps. A Photo V-Carve that carved one stays, and
    /// validation says its picture is gone (capability 56).
    DeleteBitmaps(Vec<BitmapId>),
    /// Move bitmaps by a vector, each footprint's corner with it: a
    /// picture "moves like a shape" (capabilities 56 and 58), typed in
    /// Properties, dragged or nudged. Refused when any is locked.
    MoveBitmaps {
        /// The bitmaps, in selection order.
        ids: Vec<BitmapId>,
        /// How far along X, mm.
        dx_mm: f64,
        /// How far along Y, mm (Y-up).
        dy_mm: f64,
    },
    /// Set a bitmap's footprint to a width or a height, the other side
    /// following the pixels as at import, about the footprint's centre
    /// (capabilities 56 and 58): a picture's W or H typed in Properties.
    /// Refused when it is locked.
    ResizeBitmap {
        /// The bitmap.
        id: BitmapId,
        /// The footprint's new width or height.
        size: PictureSize,
    },
    /// Set how strongly bitmaps show on the Viewport (phase 5,
    /// capability 101): a backdrop faded to be traced over. A display
    /// value, from [`dc_project::MIN_BITMAP_OPACITY`] to 1: nothing that
    /// is carved reads it, so a locked picture takes it too.
    SetBitmapOpacity {
        /// The bitmaps.
        ids: Vec<BitmapId>,
        /// How strongly they show, 0.1 to 1.
        opacity_fraction: f64,
    },
    /// Put a bitmap's footprint at a corner and a width, the height
    /// following the pixels (capability 101): what scaling a picture by
    /// two points comes to ([`crate::pictures::scale_by_two_points`]).
    /// Refused when it is locked.
    PlaceBitmap {
        /// The bitmap.
        id: BitmapId,
        /// The footprint's left edge, mm.
        x_mm: f64,
        /// The footprint's bottom edge, mm (Y-up).
        y_mm: f64,
        /// The footprint's width, mm.
        width_mm: f64,
    },
    /// Apply `delta` to each instance about the selection's joint
    /// bounding-box centre. Refused when any instance is locked. A delta
    /// that scales X and Y differently changes the sizes of a rectangle,
    /// an ellipse, a slot and a circle (which becomes an ellipse) and
    /// leaves their placements unscaled; the other shapes that keep sizes
    /// refuse it (phase 5, capability 84). A scale reaches the linked
    /// copies of the instances, each in its own frame, and is refused
    /// when one of them is locked (phase 6, capability 127a).
    TransformInstances {
        /// The instances, in selection order.
        ids: Vec<InstanceId>,
        /// The change, about the selection's centre.
        delta: Transform,
    },
    /// [`Command::TransformInstances`] with each model's size lock said
    /// (phase 7 functional spec, capability 131): an even scale also
    /// scales the height of each mesh instance in `whole`, from its top,
    /// and of no other. `TransformInstances` itself takes a mesh that is
    /// scaled as a whole (`dc_job::model::Placement::is_even`, where the
    /// lock starts) as locked; the window says the lock as it shows it.
    TransformSized {
        /// The instances, in selection order.
        ids: Vec<InstanceId>,
        /// The change, about the selection's centre.
        delta: Transform,
        /// The instances of a model whose sizes are locked together.
        whole: Vec<InstanceId>,
    },
    /// Turn instances about their joint bounding-box centre (the Arrange
    /// group's Rotate, capability 58a). Refused when any is locked.
    RotateInstances {
        /// The instances, in selection order.
        ids: Vec<InstanceId>,
        /// The turn, degrees, positive anticlockwise (Y-up).
        angle_deg: f64,
    },
    /// Mirror instances about their joint bounding-box centre (the
    /// Arrange group's flips, capability 58a). Refused when any is locked.
    FlipInstances {
        /// The instances, in selection order.
        ids: Vec<InstanceId>,
        /// Which way.
        flip: Flip,
    },
    /// Set the `visible` and `locked` flags given.
    SetInstanceFlags {
        /// The instances.
        ids: Vec<InstanceId>,
        /// The new `visible`, when it changes.
        visible: Option<bool>,
        /// The new `locked`, when it changes.
        locked: Option<bool>,
    },
    /// Rename an instance.
    RenameInstance {
        /// The instance.
        id: InstanceId,
        /// Its new name.
        name: String,
    },
    /// Copies, offset by 10 mm and named `<name> (2)` (capability 59),
    /// each cut by what cuts its original and with its tabs (phase 6,
    /// capability 127a).
    DuplicateInstances {
        /// The instances, in selection order.
        ids: Vec<InstanceId>,
        /// Whether the copies are linked copies.
        link: CopyLink,
    },
    /// Remove instances, their placed tabs, their entries in every
    /// operation's targets, and any definition no instance uses after.
    DeleteInstances(Vec<InstanceId>),
    /// **Cut** (phase 5, capability 98): [`Command::DeleteInstances`]
    /// under its own name. The clipboard is the app's
    /// ([`crate::App::cut_selection`]).
    CutInstances(Vec<InstanceId>),
    /// **Paste**: each clip a new instance, visible and unlocked, at the
    /// clip's transform, joined to the operations the clip names and
    /// with its tabs; a name the project has becomes a copy's. Linked,
    /// a clip whose definition the project has unchanged places it;
    /// else, and always when `link` is [`CopyLink::Own`], it places a
    /// new definition (phase 6, capability 127a). Ids are `apply`'s.
    PasteShapes {
        /// The shapes pasted.
        clips: Vec<crate::clipboard::Clip>,
        /// Whether they are linked copies where they can be.
        link: CopyLink,
    },
    /// **Make Unique**: each instance that shares its definition gets a
    /// copy of it, so an edit of one no longer changes the others.
    /// Refused when none is a linked copy.
    MakeUnique(Vec<InstanceId>),
    /// Mark instances as construction geometry, or as cut geometry again
    /// (capability 100). Construction geometry is never cut: marking a
    /// shape takes it out of every operation's targets and every Inlay's
    /// boundary. Nothing to do when every one is so already.
    SetConstruction {
        /// The instances.
        ids: Vec<InstanceId>,
        /// Whether they are construction geometry.
        construction: bool,
    },
    /// A group of the Design Tree under the next free `g<n>`, holding
    /// `ids`, which are gathered where the first of them is (capability
    /// 99).
    NewGroup {
        /// The group's name.
        name: String,
        /// The instances filed in it; none makes it empty, to be filled.
        ids: Vec<InstanceId>,
        /// Whether its shapes are selected together on the Viewport,
        /// as those of every group made in the app are until its
        /// *Select Together* is turned off.
        together: bool,
    },
    /// Turn a group's *Select Together* on or off: whether a click on
    /// one of its shapes on the Viewport selects them all.
    SetGroupTogether {
        /// The group.
        id: GroupId,
        /// Whether its shapes are selected together.
        together: bool,
    },
    /// Rename a group.
    RenameGroup {
        /// The group.
        id: GroupId,
        /// Its new name.
        name: String,
    },
    /// Remove a group and its shapes, as Delete removes them.
    DeleteGroup(GroupId),
    /// Remove groups; their shapes stay where they are, in no group.
    Ungroup(Vec<GroupId>),
    /// Rows of the Design Tree moved: placed before row `before` (with
    /// none, after the group's last row, or at the end of the file)
    /// and filed in `group`.
    MoveRows {
        /// The instances moved, which keep their order.
        ids: Vec<InstanceId>,
        /// The row they go before.
        before: Option<InstanceId>,
        /// The group they are filed in, if any.
        group: Option<GroupId>,
    },
    /// Each instance moved by its own transform, applied after the one
    /// it has: align and distribute (capability 98a). Refused when one
    /// is locked; nothing to do when no shape moves.
    PlaceInstances {
        /// The instances and how each moves.
        moves: Vec<(InstanceId, Transform)>,
        /// What the step is named for.
        what: Placing,
    },
    /// Copies of `ids`, a set per placement, each placement applied
    /// after the instance's own transform: what an Alt-drag, an array
    /// and a kept mirror leave. Each is cut by what cuts its source and
    /// has its tabs (phase 6, capability 127a).
    CopyInstances {
        /// The instances copied.
        ids: Vec<InstanceId>,
        /// Where each set of copies goes, from where its original is.
        placements: Vec<Transform>,
        /// The name of a new group that the copies and their sources
        /// are filed in: an array's (capability 98).
        group: Option<String>,
        /// Whether the copies are linked copies.
        link: CopyLink,
    },
    /// Append an operation under an id the project does not have.
    AddOperation(Operation),
    /// Replace the operation with the same id.
    UpdateOperation(Operation),
    /// Replace each operation with the same id, one undo step: the
    /// depths *Make it Through* and the Stock step's list set
    /// (twins-and-through functional spec, capability 198;
    /// [`crate::editor::depth::set_depths`]).
    SetDepths(Vec<Operation>),
    /// Move an operation to position `to` in the list.
    ReorderOperation {
        /// The operation.
        id: OperationId,
        /// Its new position, from 0.
        to: usize,
    },
    /// Enable or disable an operation.
    SetOperationEnabled {
        /// The operation.
        id: OperationId,
        /// Whether it runs.
        enabled: bool,
    },
    /// A copy of an operation under a fresh id, after the original.
    DuplicateOperation(OperationId),
    /// *Add rest rough* (rest-rough functional spec, capability 225): a
    /// rest rough of Surface Rough `of`, cut with `tool`, right after it.
    AddRestRough {
        /// The Surface Rough it rests on.
        of: OperationId,
        /// Its bit.
        tool: ToolId,
    },
    /// *Add rest rough* with a bit from the tool library (rest-rough
    /// functional spec, capability 245): `tool` added to the project and
    /// a rest rough of Surface Rough `of` cut with it, as one step.
    AddRestRoughWithTool {
        /// The Surface Rough it rests on.
        of: OperationId,
        /// The library's tool as the project takes it, under an id the
        /// project does not have.
        tool: Box<Tool>,
    },
    /// How many sides the stock is cut from, and how it is turned over
    /// between them (two-sided functional spec, capability 155). Back to
    /// one side is refused, with the reason
    /// ([`crate::KeepsTwoSides`]), while the project has an
    /// operation or a Profile's tab on the bottom side, a tab on a
    /// model, or a *Past the edge line* that is not 0.
    SetSides(Sides),
    /// Move an operation to a side of a two-sided project, its settings
    /// kept (capability 160); a Profile takes the tabs it alone cuts
    /// round with it.
    MoveOperationToSide {
        /// The operation.
        id: OperationId,
        /// The side it is cut from after.
        side: Face,
    },
    /// Pairs of alignment holes in a two-sided project (two-sided
    /// functional spec, capability 159; design, "Alignment holes"):
    /// circles of `diameter_mm` where [`dc_job::sides::alignment_holes`]
    /// puts them, each hole and its mirror image across the flip line,
    /// in a new group named `group`, each named `hole` and a number; and
    /// `drill`, a new Drill as the Add menu makes one, on the top side,
    /// through the stock (its depth the thickness), naming them. One
    /// undo step. Refused with the reason when there is no room, and
    /// with one side.
    AddAlignmentHoles {
        /// The holes' diameter, mm: the user's dowel or screw.
        diameter_mm: f64,
        /// The new group's name: *Alignment holes*.
        group: String,
        /// Each hole's name, before its number: *Alignment hole*.
        hole: String,
        /// The Drill, as the Add menu makes one for this project; its
        /// targets, depth and side are this command's.
        drill: Box<Operation>,
    },
    /// Remove an operation; its targets' placed tabs stay.
    DeleteOperation(OperationId),
    /// *Copy to the other side* (twins-and-through capability 190):
    /// operation `id`'s twin, or with `linked` false a plain copy, at the
    /// end of the other side's list ([`dc_job::twins::copy_to_other_side`]).
    CopyToOtherSide {
        /// The operation copied.
        id: OperationId,
        /// Whether the copy is its twin.
        linked: bool,
    },
    /// *Link to…* (capability 192): `to` takes `from`'s shared settings
    /// and the two become twins ([`dc_job::twins::link`]).
    LinkTwins {
        /// The operation the command is invoked from, whose settings win.
        from: OperationId,
        /// The operation of the other side that takes them.
        to: OperationId,
    },
    /// *Unlink* (capability 192): both keep their settings, neither names
    /// the other; also ends a broken link.
    Unlink(OperationId),
    /// *Delete both* (capability 192): an operation and its twin.
    DeleteBoth(OperationId),
    /// *Add twins* (capability 190): a twin for each top-side surface
    /// operation that has none.
    AddTwins,
    /// *on both sides* in Add (capability 190): the operation, then its
    /// twin on the other side, one undo step.
    AddOnBothSides(Box<Operation>),
    /// **Take the top's** or **Take the bottom's** (capability 194): the
    /// twin of this operation takes its shared settings.
    TakeTwinSettings(OperationId),
    /// Place a Profile's tab request as tabs ([`dc_job::tabs::place_request`]).
    PlaceTabs {
        /// The Profile.
        op: OperationId,
    },
    /// Add a placed tab under an id the project does not have.
    AddTab(PlacedTab),
    /// Move a placed tab to a point of its outline, definition space, mm.
    MoveTab {
        /// The tab.
        id: TabId,
        /// Its new X, definition space, mm.
        x_mm: f64,
        /// Its new Y, definition space, mm.
        y_mm: f64,
    },
    /// Replace the tab with the same id.
    UpdateTab(PlacedTab),
    /// Replace each tab with the same id, one step (the Properties panel's
    /// width, height or shape over several selected tabs).
    UpdateTabs(Vec<PlacedTab>),
    /// Remove tabs of either list: a Profile's placed tabs, a model's
    /// tabs, or both (one id space).
    DeleteTabs(Vec<TabId>),
    /// Add a model's tab (two-sided functional spec, capability 163)
    /// under an id neither list of tabs has: on the outer edge of an
    /// instance of a model, in a two-sided project (the Tab tool on a
    /// model, slice 34).
    AddModelTab(ModelTab),
    /// Replace each model tab with the same id, one step: a tab dragged
    /// along its outline, or the Properties panel's Width or Thickness
    /// over the selected model tabs.
    UpdateModelTabs(Vec<ModelTab>),
    /// Replace every model tab of one instance with `tabs`, one step: a
    /// model's Properties' *Add evenly* (the tabs spaced round it,
    /// [`dc_job::sides::model_tabs_evenly`]) and *Clear tabs* (none).
    SetModelTabs {
        /// The instance of the model.
        instance: InstanceId,
        /// Its tabs after the step, each on it.
        tabs: Vec<ModelTab>,
    },
    /// Move instances so their joint bounding box is centred on the stock
    /// (capability 61). Refused when any is locked.
    CentreOnStock(Vec<InstanceId>),
    /// Size the stock to the visible shapes plus a margin, keeping the
    /// origin preset; the shapes keep their relative positions
    /// (capability 61).
    FitStockToShapes {
        /// The margin between the shapes and each edge, mm.
        margin_mm: f64,
    },
    /// Add drawn shapes, each a new instance of a new definition at the
    /// end of the Design Tree (phase 5, capability 90). Ids are `apply`'s.
    AddShapes(Vec<NewShape>),
    /// Replace the outline of the definition an instance places, for
    /// every linked copy of it: a size typed in Properties, a choice made
    /// there (capability 84). The tabs on the outline are re-seated on the
    /// new one. Refused when an instance of the definition is locked.
    SetOutline {
        /// The instance the change was made through, which the undo step
        /// names.
        instance: InstanceId,
        /// How the outline is made, for a shape that keeps its sizes or
        /// its curves; `None` for a plain path.
        shape: Option<Shape>,
        /// The outline in definition space, mm.
        profiles: Vec<Polyline>,
        /// What changed, for the undo step's name.
        what: Edit,
    },
    /// Make shapes that keep their sizes plain paths with the same
    /// outlines, and so their linked copies (capability 84, **Convert to
    /// Path**). A shape that is a path already is left as it is.
    ConvertToPath(Vec<InstanceId>),
    /// Shapes made from others: a path broken in two, two paths joined
    /// into one (capability 92), an offset (94), a weld, a subtraction, an
    /// intersection (95), and trim and join to come. The new shapes go
    /// where the first of `from` is in the Design Tree. Refused when a
    /// shape to remove is locked.
    ReplaceShapes {
        /// The shapes the new ones are made from, which the undo step
        /// names.
        from: Vec<InstanceId>,
        /// Whether `from` stay (an offset that keeps its original); else
        /// they go.
        keep: bool,
        /// The new shapes; ids are `apply`'s.
        add: Vec<NewShape>,
        /// For a removed shape, the new shape (an index into `add`) that
        /// takes over what cut it, what it bounded and its tabs.
        inherit: Vec<(InstanceId, usize)>,
        /// What was done, for the undo step's name.
        what: Edit,
    },
    /// Add the models of one file (phase 7 functional spec, capabilities
    /// 128 to 132): what `dc_job::model::place_mesh` or
    /// `place_heightmap` made of it for this project, as `dreamcarve
    /// model add` adds it. The new instances become the selection.
    AddModels(Placed),
    /// Change one model (capabilities 131 and 132): its size, its Top,
    /// how it stands, what a heightmap's brightness means, its name.
    /// Refused for a size, a Top or depths on a locked instance.
    SetModel {
        /// The model.
        id: ModelId,
        /// What to change.
        edit: ModelEdit,
    },
    /// Take a model file that has changed (capability 138): what
    /// `dc_job::model::update` worked out for this project, as
    /// `dreamcarve model update` applies it. Every changed model of the
    /// file is replaced in one undo step; placements, operations and
    /// settings stay. Refused when a model has changed since the file
    /// was read.
    UpdateModels(Update),
    /// Point a model at another file, or at none (capability 136,
    /// *Relink…*): what `dc_job::model::relinked` made of the file. The
    /// model itself is not touched.
    RelinkModel {
        /// The model.
        id: ModelId,
        /// What it records from now on; `None` forgets the file.
        source: Option<ModelSource>,
    },
    /// Several commands as one undo step, each applied to what the one
    /// before it made: a change to shapes and pictures selected together
    /// (capability 58b; after the maintainer's testing, 2026-11-29),
    /// made of the commands each kind has of its own
    /// ([`crate::items`], [`crate::arrange::arrange_items`]); corners of
    /// several shapes cut, and a boolean that keeps its tool shapes,
    /// named for every shape (after the maintainer's request,
    /// 2026-11-29; [`crate::edit::cut_corners`],
    /// [`crate::edit::boolean`]). Refused,
    /// with nothing changed, when any step is; with no step at all,
    /// [`CommandError::NothingToDo`].
    Together {
        /// The undo step's verb: a label that takes `{subject}`, such as
        /// [`StrKey::CommandLabelMove`] or [`StrKey::CommandLabelDelete`].
        verb: StrKey,
        /// The shapes it acts on, which the undo step names.
        instances: Vec<InstanceId>,
        /// The pictures it acts on, which the undo step names.
        bitmaps: Vec<BitmapId>,
        /// The commands, in order.
        steps: Vec<Command>,
    },
}

/// A twin command's refusal, in the window's words.
#[allow(
    clippy::needless_pass_by_value,
    reason = "the map_err form takes the error by value"
)]
fn twin_error(error: dc_job::twins::TwinError) -> CommandError {
    CommandError::Twin(error.to_string())
}

impl Command {
    /// This command with its copies made as `link` says: Duplicate,
    /// Paste and the copies of an Alt-drag, an array or a mirror, in a
    /// [`Command::Together`] too. Any other command is as it was. The
    /// menus' and the keys' Duplicate is made with no preference to
    /// hand ([`crate::tree::menu_command`]); the window passes the
    /// Linked Copies option through this.
    #[must_use]
    pub fn linking(self, link: CopyLink) -> Self {
        match self {
            Self::DuplicateInstances { ids, .. } => Self::DuplicateInstances { ids, link },
            Self::PasteShapes { clips, .. } => Self::PasteShapes { clips, link },
            Self::CopyInstances {
                ids,
                placements,
                group,
                ..
            } => Self::CopyInstances {
                ids,
                placements,
                group,
                link,
            },
            Self::Together {
                verb,
                instances,
                bitmaps,
                steps,
            } => Self::Together {
                verb,
                instances,
                bitmaps,
                steps: steps.into_iter().map(|step| step.linking(link)).collect(),
            },
            other => other,
        }
    }

    /// The copies an Alt-drag leaves: of `ids`, placed by `placement`
    /// after each one's transform. Always linked copies, whatever the
    /// Linked Copies option says (phase 6, capability 127a, amended
    /// 2026-12-02 after the maintainer's request), and cut as their
    /// sources are.
    #[must_use]
    pub fn drag_copy(ids: Vec<InstanceId>, placement: Transform) -> Self {
        Self::CopyInstances {
            ids,
            placements: vec![placement],
            group: None,
            link: CopyLink::Linked,
        }
    }

    /// The project after this command, `project` untouched.
    ///
    /// # Errors
    ///
    /// [`CommandError`] when the command cannot be applied: an id the
    /// project does not have, a locked instance, a value that cannot be
    /// stored, a tool in use, a `dc-job` step that refused.
    pub fn apply(&self, project: &Project) -> Result<Project, CommandError> {
        let mut next = project.clone();
        match self {
            Self::SetStock(stock) => {
                finite("stock.width_mm", stock.width_mm)?;
                finite("stock.height_mm", stock.height_mm)?;
                finite_opt("stock.thickness_mm", stock.thickness_mm)?;
                next.stock = stock.clone();
                // A model's Top is measured from the stock top, so its
                // instances follow a change of the thickness.
                next = dc_job::model::keep_tops(&next, project.stock.thickness_mm);
            }
            Self::SetOrigin(origin) => {
                if let dc_project::OriginXy::Custom { x_mm, y_mm } = origin.xy {
                    finite("origin.xy.x_mm", x_mm)?;
                    finite("origin.xy.y_mm", y_mm)?;
                }
                next.origin = origin.clone();
            }
            Self::SetHeights(heights) => {
                finite_opt("heights.clearance_mm", heights.clearance_mm)?;
                finite_opt(
                    "heights.tool_change_machine_z_mm",
                    heights.tool_change_machine_z_mm,
                )?;
                if let Some(park) = heights.park {
                    finite("heights.park.x_mm", park.x_mm)?;
                    finite("heights.park.y_mm", park.y_mm)?;
                }
                next.heights = heights.clone();
            }
            Self::SetTolerances {
                flatten_mm,
                arc_fit_mm,
            } => {
                finite("flatten_tolerance_mm", *flatten_mm)?;
                finite_opt("arc_fit_tolerance_mm", *arc_fit_mm)?;
                next.flatten_tolerance_mm = *flatten_mm;
                next.arc_fit_tolerance_mm = *arc_fit_mm;
            }
            Self::SetDisplayUnits(units) => next.display_units = *units,
            Self::SwitchPost { id } => {
                let (post, _resets) = switch_post(&project.post_processor, id)?;
                next.post_processor = post;
            }
            Self::SetPostSettings(post) => {
                finite("post_processor.spindle_on_dwell_s", post.spindle_on_dwell_s)?;
                next.post_processor = post.clone();
            }
            Self::AddTools(tools) => {
                if tools.is_empty() {
                    return Err(CommandError::NothingToDo);
                }
                for tool in tools {
                    add_tool(&mut next, tool)?;
                }
            }
            Self::AddToolForOperation { tool, operation } => {
                add_tool(&mut next, tool)?;
                let at = operations::index_of(project, operation.id())?;
                if let Some(slot) = next.operations.get_mut(at) {
                    *slot = (**operation).clone();
                }
            }
            Self::NewTool(tool) => add_tool(&mut next, tool)?,
            Self::UpdateTool(tool) => {
                check_tool(tool)?;
                let slot = next
                    .tools
                    .iter_mut()
                    .find(|t| t.id == tool.id)
                    .ok_or_else(|| CommandError::UnknownTool {
                        id: tool.id.clone(),
                    })?;
                *slot = tool.clone();
            }
            Self::DeleteTool(id) => operations::delete_tool(&mut next, id)?,
            Self::ImportDrawing { drawing, .. } => {
                next = dc_job::drawing_into(project, drawing.clone()).0;
            }
            Self::ImportPicture { name, pixels, size } => {
                next = bitmaps::import(project, name, pixels, *size)?;
            }
            Self::SetBitmapFlags {
                ids,
                visible,
                locked,
            } => bitmaps::set_flags(&mut next, ids, *visible, *locked)?,
            Self::RenameBitmap { id, name } => {
                bitmaps::find_mut(&mut next, id)?.name.clone_from(name);
            }
            Self::DeleteBitmaps(ids) => bitmaps::delete(&mut next, ids)?,
            Self::MoveBitmaps { ids, dx_mm, dy_mm } => {
                bitmaps::move_by(&mut next, ids, *dx_mm, *dy_mm)?;
            }
            Self::ResizeBitmap { id, size } => bitmaps::resize(&mut next, id, *size)?,
            Self::SetBitmapOpacity {
                ids,
                opacity_fraction,
            } => bitmaps::set_opacity(&mut next, ids, *opacity_fraction)?,
            Self::PlaceBitmap {
                id,
                x_mm,
                y_mm,
                width_mm,
            } => bitmaps::place(&mut next, id, *x_mm, *y_mm, *width_mm)?,
            Self::TransformInstances { ids, delta } => {
                next = instances::transform(project, ids, *delta, None)?;
            }
            Self::TransformSized { ids, delta, whole } => {
                next = instances::transform(project, ids, *delta, Some(whole))?;
            }
            Self::RotateInstances { ids, angle_deg } => {
                finite("rotation", *angle_deg)?;
                if approx_eq(angle_deg.rem_euclid(FULL_TURN_DEG), 0.0, NO_TURN_DEG)
                    || approx_eq(
                        angle_deg.rem_euclid(FULL_TURN_DEG),
                        FULL_TURN_DEG,
                        NO_TURN_DEG,
                    )
                {
                    return Err(CommandError::NothingToDo);
                }
                let delta = Transform::rotate(angle_deg.to_radians());
                next = instances::transform(project, ids, delta, None)?;
            }
            Self::FlipInstances { ids, flip } => {
                let delta = match flip {
                    Flip::Horizontal => Transform::scale(-1.0, 1.0),
                    Flip::Vertical => Transform::scale(1.0, -1.0),
                };
                next = instances::transform(project, ids, delta, None)?;
            }
            Self::SetInstanceFlags {
                ids,
                visible,
                locked,
            } => {
                if ids.is_empty() {
                    return Err(CommandError::NothingSelected);
                }
                if visible.is_none() && locked.is_none() {
                    return Err(CommandError::NothingToDo);
                }
                for id in ids {
                    let instance = instances::find_mut(&mut next, id)?;
                    if let Some(visible) = visible {
                        instance.visible = *visible;
                    }
                    if let Some(locked) = locked {
                        instance.locked = *locked;
                    }
                }
            }
            Self::RenameInstance { id, name } => {
                instances::find_mut(&mut next, id)?.name.clone_from(name);
            }
            Self::DuplicateInstances { ids, link } => {
                next = instances::duplicate(project, ids, *link)?;
            }
            Self::DeleteInstances(ids) | Self::CutInstances(ids) => {
                next = instances::delete(project, ids)?;
            }
            Self::PasteShapes { clips, link } => next = copies::paste(project, clips, *link)?,
            Self::MakeUnique(ids) => next = copies::make_unique(project, ids)?,
            Self::PlaceInstances { moves, .. } => next = instances::place(project, moves)?,
            Self::CopyInstances {
                ids,
                placements,
                group,
                link,
            } => next = copies::copy(project, ids, placements, group.as_deref(), *link)?,
            Self::AddOperation(operation) => {
                if next.operations.iter().any(|o| o.id() == operation.id()) {
                    return Err(CommandError::DuplicateId {
                        kind: "an operation",
                        id: operation.id().as_str().to_owned(),
                    });
                }
                // An operation added, pasted among them, is no twin
                // (capability 192).
                next.operations.push(operation.clone().with_twin(None));
            }
            Self::UpdateOperation(operation) => {
                let at = operations::index_of(project, operation.id())?;
                if let Some(slot) = next.operations.get_mut(at) {
                    *slot = operation.clone();
                }
            }
            Self::SetDepths(changed) => {
                if changed.is_empty() {
                    return Err(CommandError::NothingToDo);
                }
                for operation in changed {
                    let at = operations::index_of(project, operation.id())?;
                    if let Some(slot) = next.operations.get_mut(at) {
                        *slot = operation.clone();
                    }
                }
            }
            Self::ReorderOperation { id, to } => operations::reorder(&mut next, id, *to)?,
            Self::SetOperationEnabled { id, enabled } => {
                let at = operations::index_of(project, id)?;
                if let Some(operation) = next.operations.get_mut(at) {
                    *operations::enabled_mut(operation) = *enabled;
                }
            }
            Self::DuplicateOperation(id) => next = operations::duplicate(project, id)?,
            Self::AddRestRough { of, tool } => {
                next = operations::add_rest_rough(project, of, tool)?
            }
            Self::AddRestRoughWithTool { of, tool } => {
                if project.tools.iter().any(|t| t.id == tool.id) {
                    return Err(CommandError::FieldRefused {
                        field: "tools".to_owned(),
                        reason: format!("the project has a tool `{}` already", tool.id),
                    });
                }
                let mut with = project.clone();
                with.tools.push(tool.as_ref().clone());
                next = operations::add_rest_rough(&with, of, &tool.id)?;
            }
            Self::SetSides(sides) => next = dc_job::sides::set_sides(project, *sides)?,
            Self::MoveOperationToSide { id, side } => {
                next = dc_job::sides::move_to_side(project, id, *side)?;
            }
            Self::AddAlignmentHoles {
                diameter_mm,
                group,
                hole,
                drill,
            } => next = holes::add(project, *diameter_mm, group, hole, drill)?,
            Self::DeleteOperation(id) => {
                operations::index_of(project, id)?;
                // The other of a pair stays, unlinked (capability 192).
                next = dc_job::twins::delete(project, id)
                    .map_err(|e| CommandError::Twin(e.to_string()))?;
            }
            Self::CopyToOtherSide { id, linked } => {
                next = dc_job::twins::copy_to_other_side(project, id, *linked)
                    .map_err(twin_error)?
                    .0;
            }
            Self::LinkTwins { from, to } => {
                next = dc_job::twins::link(project, from, to).map_err(twin_error)?;
            }
            Self::Unlink(id) => next = dc_job::twins::unlink(project, id).map_err(twin_error)?,
            Self::DeleteBoth(id) => {
                next = dc_job::twins::delete_both(project, id).map_err(twin_error)?;
            }
            Self::AddTwins => {
                let (after, made) = dc_job::twins::add_twins(project).map_err(twin_error)?;
                if made.is_empty() {
                    return Err(CommandError::NothingToDo);
                }
                next = after;
            }
            Self::AddOnBothSides(operation) => {
                let added = Self::AddOperation(operation.as_ref().clone()).apply(project)?;
                next = dc_job::twins::copy_to_other_side(&added, operation.id(), true)
                    .map_err(twin_error)?
                    .0;
            }
            Self::TakeTwinSettings(id) => {
                next = dc_job::twins::take(project, id).map_err(twin_error)?;
            }
            Self::PlaceTabs { op } => next = dc_job::tabs::place_request(project, op)?.0,
            Self::AddTab(tab) => {
                if next.tabs.iter().any(|t| t.id == tab.id) {
                    return Err(CommandError::DuplicateId {
                        kind: "a tab",
                        id: tab.id.as_str().to_owned(),
                    });
                }
                instances::find(project, &tab.instance)?;
                check_tab(tab)?;
                next.tabs.push(tab.clone());
            }
            Self::MoveTab { id, x_mm, y_mm } => {
                finite("tabs[].x_mm", *x_mm)?;
                finite("tabs[].y_mm", *y_mm)?;
                let tab = find_tab_mut(&mut next, id)?;
                tab.x_mm = *x_mm;
                tab.y_mm = *y_mm;
            }
            Self::UpdateTab(tab) => {
                check_tab(tab)?;
                instances::find(project, &tab.instance)?;
                *find_tab_mut(&mut next, &tab.id)? = tab.clone();
            }
            Self::UpdateTabs(tabs) => {
                if tabs.is_empty() {
                    return Err(CommandError::NothingSelected);
                }
                for tab in tabs {
                    check_tab(tab)?;
                    instances::find(project, &tab.instance)?;
                    *find_tab_mut(&mut next, &tab.id)? = tab.clone();
                }
            }
            Self::DeleteTabs(ids) => {
                if ids.is_empty() {
                    return Err(CommandError::NothingSelected);
                }
                for id in ids {
                    if !next.tab_ids().any(|t| t == id) {
                        return Err(CommandError::UnknownTab { id: id.clone() });
                    }
                }
                next.tabs.retain(|t| !ids.contains(&t.id));
                next.model_tabs.retain(|t| !ids.contains(&t.id));
            }
            Self::AddModelTab(tab) => next = dc_job::sides::add_model_tab(project, tab)?,
            Self::UpdateModelTabs(tabs) => {
                if tabs.is_empty() {
                    return Err(CommandError::NothingSelected);
                }
                for tab in tabs {
                    dc_job::sides::check_model_tab(project, tab)?;
                    let slot = next
                        .model_tabs
                        .iter_mut()
                        .find(|t| t.id == tab.id)
                        .ok_or_else(|| CommandError::UnknownTab { id: tab.id.clone() })?;
                    *slot = tab.clone();
                }
            }
            Self::SetModelTabs { instance, tabs } => {
                next = dc_job::sides::set_model_tabs(project, instance, tabs)?;
            }
            Self::AddShapes(new) => next = shapes::add(project, new)?,
            Self::SetOutline {
                instance,
                shape,
                profiles,
                what,
            } => {
                models::refuse_shape_command(
                    project,
                    std::slice::from_ref(instance),
                    models::shape_command(*what),
                )?;
                next = shapes::set_outline(project, instance, shape.as_ref(), profiles)?;
            }
            Self::ConvertToPath(ids) => {
                models::refuse_shape_command(project, ids, "be converted to a path")?;
                next = shapes::convert_to_path(project, ids)?;
            }
            Self::ReplaceShapes {
                from,
                keep,
                add,
                inherit,
                what,
            } => {
                models::refuse_shape_command(project, from, models::shape_command(*what))?;
                next = shapes::replace(project, from, *keep, add, inherit)?;
            }
            Self::CentreOnStock(ids) => next = instances::centre_on_stock(project, ids)?,
            Self::FitStockToShapes { margin_mm } => {
                next = instances::fit_stock(project, *margin_mm)?;
            }
            Self::SetConstruction { ids, construction } => {
                next = instances::set_construction(project, ids, *construction)?;
            }
            Self::NewGroup {
                name,
                ids,
                together,
            } => {
                next = groups::new_group(project, name, ids, *together)?;
            }
            Self::SetGroupTogether { id, together } => {
                next = groups::set_together(project, id, *together)?;
            }
            Self::RenameGroup { id, name } => next = groups::rename(project, id, name)?,
            Self::DeleteGroup(id) => next = groups::delete_group(project, id)?,
            Self::Ungroup(ids) => next = groups::ungroup(project, ids)?,
            Self::MoveRows { ids, before, group } => {
                next = groups::move_rows(project, ids, before.as_ref(), group.as_ref())?
            }
            Self::AddModels(placed) => next = models::add_models(project, placed)?,
            Self::SetModel { id, edit } => next = models::set_model(project, id, edit)?,
            Self::UpdateModels(update) => next = models::update_models(project, update)?,
            Self::RelinkModel { id, source } => {
                next = models::relink_model(project, id, source.as_ref())?;
            }
            Self::Together { steps, .. } => {
                if steps.is_empty() {
                    return Err(CommandError::NothingToDo);
                }
                for step in steps {
                    next = step.apply(&next)?;
                }
            }
        }
        // What one linked copy was given, they all are (phase 6,
        // capability 127a).
        linked::share(project, &mut next);
        // What one twin was given, the other is (twins-and-through
        // capability 192, S33), in the same undo step.
        dc_job::twins::follow(project, &mut next);
        // A copy is filed beside its group's other rows, and a group
        // whose shapes are gone goes with them.
        groups::settle(project, &mut next);
        Ok(next)
    }

    /// The undo step's name, from `strings` (functional spec, capability
    /// 52): *Move “Oval”*, *Set depth of “Outside cut”*, *Reorder
    /// operations*, *Import plaque.dxf*, *Place 4 tabs*. `before` is the
    /// snapshot the command was applied to and `after` its result: a
    /// deletion names what `before` had, a placement counts what `after`
    /// gained.
    #[must_use]
    pub fn label(&self, strings: &Strings, before: &Project, after: &Project) -> String {
        let subject_of = |ids: &[InstanceId]| instances::subject(strings, before, ids);
        let op_subject = |id: &OperationId| operations::subject(strings, before, id);
        let plain = |key: StrKey| strings.get(key).to_owned();
        let with_subject = |key: StrKey, subject: &str| strings.fmt(key, &[("subject", subject)]);
        let group_subject = |id: &GroupId| {
            let name = groups::find(before, id).map_or(id.as_str(), |group| group.name.as_str());
            one(strings, name)
        };
        match self {
            Self::SetStock(_) => plain(StrKey::CommandLabelSetStock),
            Self::SetOrigin(_) => plain(StrKey::CommandLabelSetOrigin),
            Self::SetHeights(_) => plain(StrKey::CommandLabelSetHeights),
            Self::SetTolerances { .. } => plain(StrKey::CommandLabelSetTolerances),
            Self::SetDisplayUnits(_) => plain(StrKey::CommandLabelSetDisplayUnits),
            Self::SwitchPost { id } => strings.fmt(StrKey::CommandLabelSwitchPost, &[("name", id)]),
            Self::SetPostSettings(_) => plain(StrKey::CommandLabelSetPostSettings),
            Self::AddTools(tools) => match tools.as_slice() {
                [tool] => with_subject(StrKey::CommandLabelAddTool, &one(strings, &tool.name)),
                _ => strings.fmt(
                    StrKey::CommandLabelAddTools,
                    &[("count", &tools.len().to_string())],
                ),
            },
            Self::AddToolForOperation { tool, operation } => strings.fmt(
                StrKey::CommandLabelAddToolFor,
                &[
                    ("subject", &one(strings, &tool.name)),
                    ("operation", operation.name()),
                ],
            ),
            Self::NewTool(tool) => {
                with_subject(StrKey::CommandLabelNewTool, &one(strings, &tool.name))
            }
            Self::UpdateTool(tool) => {
                with_subject(StrKey::CommandLabelUpdateTool, &one(strings, &tool.name))
            }
            Self::DeleteTool(id) => {
                let name = before
                    .tools
                    .iter()
                    .find(|t| t.id == *id)
                    .map_or_else(|| id.as_str().to_owned(), |t| t.name.clone());
                with_subject(StrKey::CommandLabelDeleteTool, &one(strings, &name))
            }
            Self::ImportDrawing { name, .. } | Self::ImportPicture { name, .. } => {
                strings.fmt(StrKey::CommandLabelImport, &[("name", name)])
            }
            Self::SetBitmapFlags {
                ids,
                visible,
                locked,
            } => with_subject(
                flags_key(*visible, *locked),
                &bitmaps::subject(strings, before, ids),
            ),
            Self::RenameBitmap { id, .. } => with_subject(
                StrKey::CommandLabelRename,
                &bitmaps::subject(strings, before, std::slice::from_ref(id)),
            ),
            Self::DeleteBitmaps(ids) => with_subject(
                StrKey::CommandLabelDelete,
                &bitmaps::subject(strings, before, ids),
            ),
            Self::MoveBitmaps { ids, .. } => with_subject(
                StrKey::CommandLabelMove,
                &bitmaps::subject(strings, before, ids),
            ),
            Self::ResizeBitmap { id, .. } => with_subject(
                StrKey::CommandLabelResize,
                &bitmaps::subject(strings, before, std::slice::from_ref(id)),
            ),
            Self::SetBitmapOpacity { ids, .. } => with_subject(
                StrKey::CommandLabelOpacity,
                &bitmaps::subject(strings, before, ids),
            ),
            Self::PlaceBitmap { id, .. } => with_subject(
                StrKey::CommandLabelScale,
                &bitmaps::subject(strings, before, std::slice::from_ref(id)),
            ),
            Self::TransformInstances { ids, delta } | Self::TransformSized { ids, delta, .. } => {
                let key = match instances::classify(*delta) {
                    instances::TransformKind::Move => StrKey::CommandLabelMove,
                    instances::TransformKind::Rotate => StrKey::CommandLabelRotate,
                    instances::TransformKind::Scale => StrKey::CommandLabelScale,
                    instances::TransformKind::Mirror => StrKey::CommandLabelMirror,
                    instances::TransformKind::Other => StrKey::CommandLabelTransform,
                };
                with_subject(key, &subject_of(ids))
            }
            Self::RotateInstances { ids, angle_deg } => {
                let key = if *angle_deg < 0.0 {
                    StrKey::CommandLabelRotateClockwise
                } else {
                    StrKey::CommandLabelRotateAnticlockwise
                };
                strings.fmt(
                    key,
                    &[
                        ("subject", &subject_of(ids)),
                        ("angle", &trimmed(angle_deg.abs(), ANGLE_DECIMALS)),
                    ],
                )
            }
            Self::FlipInstances { ids, flip } => {
                let key = match flip {
                    Flip::Horizontal => StrKey::CommandLabelFlipHorizontal,
                    Flip::Vertical => StrKey::CommandLabelFlipVertical,
                };
                with_subject(key, &subject_of(ids))
            }
            Self::SetInstanceFlags {
                ids,
                visible,
                locked,
            } => with_subject(flags_key(*visible, *locked), &subject_of(ids)),
            Self::RenameInstance { id, .. } => with_subject(
                StrKey::CommandLabelRename,
                &subject_of(std::slice::from_ref(id)),
            ),
            Self::DuplicateInstances { ids, .. } => {
                with_subject(StrKey::CommandLabelDuplicate, &subject_of(ids))
            }
            Self::DeleteInstances(ids) => {
                with_subject(StrKey::CommandLabelDelete, &subject_of(ids))
            }
            Self::CutInstances(ids) => with_subject(StrKey::CommandLabelCut, &subject_of(ids)),
            Self::PasteShapes { clips, .. } => {
                let subject = match clips.as_slice() {
                    [clip] => one(strings, &clip.instance.name),
                    _ => strings.fmt(
                        StrKey::CommandSubjectMany,
                        &[("count", &clips.len().to_string())],
                    ),
                };
                with_subject(StrKey::CommandLabelPaste, &subject)
            }
            Self::MakeUnique(ids) => with_subject(StrKey::CommandLabelMakeUnique, &subject_of(ids)),
            Self::CopyInstances { ids, group, .. } => {
                let key = if group.is_some() {
                    StrKey::CommandLabelArray
                } else {
                    StrKey::CommandLabelCopy
                };
                with_subject(key, &subject_of(ids))
            }
            Self::PlaceInstances { moves, what } => {
                let ids: Vec<InstanceId> = moves.iter().map(|(id, _)| id.clone()).collect();
                let key = match what {
                    Placing::Align => StrKey::CommandLabelAlign,
                    Placing::Distribute => StrKey::CommandLabelDistribute,
                };
                with_subject(key, &subject_of(&ids))
            }
            Self::AddOperation(operation) => with_subject(
                StrKey::CommandLabelAddOperation,
                &one(strings, operation.name()),
            ),
            Self::SetDepths(changed) => {
                let names: Vec<&str> = changed.iter().map(Operation::name).collect();
                with_subject(
                    StrKey::CommandLabelSetDepths,
                    &one(strings, &names.join(", ")),
                )
            }
            Self::UpdateOperation(operation) => {
                let subject = op_subject(operation.id());
                match operations::changed_field(before, operation) {
                    // The editor header's inline rename (#618), worded as
                    // the Design Tree's is.
                    Some(field) if field == "name" => {
                        with_subject(StrKey::CommandLabelRename, &subject)
                    }
                    Some(field) => strings.fmt(
                        StrKey::CommandLabelSetField,
                        &[("field", &field), ("subject", &subject)],
                    ),
                    None => with_subject(StrKey::CommandLabelEditOperation, &subject),
                }
            }
            Self::ReorderOperation { .. } => plain(StrKey::CommandLabelReorderOperations),
            Self::SetOperationEnabled { id, enabled } => {
                let key = if *enabled {
                    StrKey::CommandLabelEnable
                } else {
                    StrKey::CommandLabelDisable
                };
                with_subject(key, &op_subject(id))
            }
            Self::DuplicateOperation(id) => {
                with_subject(StrKey::CommandLabelDuplicate, &op_subject(id))
            }
            Self::AddRestRough { of, .. } | Self::AddRestRoughWithTool { of, .. } => {
                with_subject(StrKey::CommandLabelAddRestRough, &op_subject(of))
            }
            Self::SetSides(sides) => match (before.stock.sides, sides) {
                (_, Sides::One) => plain(StrKey::CommandLabelSetSidesOne),
                (Sides::One, Sides::Two { .. }) => plain(StrKey::CommandLabelSetSidesTwo),
                (Sides::Two { .. }, Sides::Two { flip }) => strings.fmt(
                    StrKey::CommandLabelSetFlip,
                    &[("flip", crate::sides::flip_text(strings, *flip))],
                ),
            },
            Self::MoveOperationToSide { id, side } => {
                let key = match side {
                    Face::Top => StrKey::CommandLabelMoveToTop,
                    Face::Bottom => StrKey::CommandLabelMoveToBottom,
                };
                with_subject(key, &op_subject(id))
            }
            Self::AddAlignmentHoles { .. } => plain(StrKey::CommandLabelAddAlignmentHoles),
            Self::DeleteOperation(id) => with_subject(StrKey::CommandLabelDelete, &op_subject(id)),
            Self::CopyToOtherSide { id, .. } => {
                with_subject(StrKey::CommandLabelCopyToOtherSide, &op_subject(id))
            }
            Self::LinkTwins { from, to } => strings.fmt(
                StrKey::CommandLabelLinkTwins,
                &[("subject", &op_subject(to)), ("from", &op_subject(from))],
            ),
            Self::Unlink(id) => with_subject(StrKey::CommandLabelUnlink, &op_subject(id)),
            Self::DeleteBoth(id) => with_subject(StrKey::CommandLabelDeleteBoth, &op_subject(id)),
            Self::AddTwins => plain(StrKey::CommandLabelAddTwins),
            Self::AddOnBothSides(operation) => with_subject(
                StrKey::CommandLabelAddOnBothSides,
                &one(strings, operation.name()),
            ),
            Self::TakeTwinSettings(id) => {
                with_subject(StrKey::CommandLabelTakeTwinSettings, &op_subject(id))
            }
            Self::PlaceTabs { .. } => {
                let placed = after.tabs.len().saturating_sub(before.tabs.len());
                if placed == 1 {
                    plain(StrKey::CommandLabelPlaceTab)
                } else {
                    strings.fmt(
                        StrKey::CommandLabelPlaceTabs,
                        &[("count", &placed.to_string())],
                    )
                }
            }
            Self::AddTab(_) => plain(StrKey::CommandLabelAddTab),
            Self::MoveTab { .. } => plain(StrKey::CommandLabelMoveTab),
            Self::UpdateTab(_) => plain(StrKey::CommandLabelUpdateTab),
            Self::UpdateTabs(tabs) => {
                if tabs.len() == 1 {
                    plain(StrKey::CommandLabelUpdateTab)
                } else {
                    strings.fmt(
                        StrKey::CommandLabelUpdateTabs,
                        &[("count", &tabs.len().to_string())],
                    )
                }
            }
            Self::AddModelTab(_) => plain(StrKey::CommandLabelAddTab),
            Self::UpdateModelTabs(tabs) => {
                if tabs.len() == 1 {
                    plain(StrKey::CommandLabelUpdateTab)
                } else {
                    strings.fmt(
                        StrKey::CommandLabelUpdateTabs,
                        &[("count", &tabs.len().to_string())],
                    )
                }
            }
            Self::SetModelTabs { instance, tabs } => {
                let subject = subject_of(std::slice::from_ref(instance));
                if tabs.is_empty() {
                    with_subject(StrKey::CommandLabelClearModelTabs, &subject)
                } else {
                    strings.fmt(
                        StrKey::CommandLabelAddTabsEvenly,
                        &[("count", &tabs.len().to_string()), ("subject", &subject)],
                    )
                }
            }
            Self::DeleteTabs(ids) => {
                if ids.len() == 1 {
                    plain(StrKey::CommandLabelDeleteTab)
                } else {
                    strings.fmt(
                        StrKey::CommandLabelDeleteTabs,
                        &[("count", &ids.len().to_string())],
                    )
                }
            }
            Self::CentreOnStock(ids) => {
                with_subject(StrKey::CommandLabelCentreOnStock, &subject_of(ids))
            }
            Self::FitStockToShapes { .. } => plain(StrKey::CommandLabelFitStock),
            Self::AddShapes(new) => match new.as_slice() {
                [shape] => with_subject(StrKey::CommandLabelDraw, &one(strings, &shape.name)),
                _ => strings.fmt(
                    StrKey::CommandLabelAddShapes,
                    &[("count", &new.len().to_string())],
                ),
            },
            Self::SetOutline { instance, what, .. } => {
                let shape = instances::find(before, instance)
                    .ok()
                    .and_then(|i| before.definitions.get(&i.definition))
                    .and_then(|definition| definition.shape.as_ref());
                shapes::edit_label(
                    strings,
                    *what,
                    shape,
                    &subject_of(std::slice::from_ref(instance)),
                )
            }
            Self::ReplaceShapes {
                from,
                inherit,
                what,
                ..
            } => {
                // A path carried on by one drawn from its end is named
                // for the path that stays, however many it met.
                let kept = match what {
                    Edit::Extend | Edit::CloseEnds => inherit.first().map(|(id, _)| id.clone()),
                    _ => None,
                };
                let subject = match &kept {
                    Some(id) => subject_of(std::slice::from_ref(id)),
                    None => subject_of(from),
                };
                shapes::edit_label(strings, *what, None, &subject)
            }
            Self::SetConstruction { ids, construction } => {
                let key = if *construction {
                    StrKey::CommandLabelMarkConstruction
                } else {
                    StrKey::CommandLabelUnmarkConstruction
                };
                with_subject(key, &subject_of(ids))
            }
            // An empty group is named for itself; one that holds shapes,
            // for them.
            Self::NewGroup { name, ids, .. } if ids.is_empty() => {
                with_subject(StrKey::CommandLabelNewGroup, &one(strings, name))
            }
            Self::NewGroup { ids, .. } => with_subject(StrKey::CommandLabelGroup, &subject_of(ids)),
            Self::SetGroupTogether { id, together } => {
                let key = if *together {
                    StrKey::CommandLabelSelectTogether
                } else {
                    StrKey::CommandLabelSelectApart
                };
                with_subject(key, &group_subject(id))
            }
            Self::RenameGroup { id, .. } => {
                with_subject(StrKey::CommandLabelRenameGroup, &group_subject(id))
            }
            Self::DeleteGroup(id) => {
                with_subject(StrKey::CommandLabelDeleteGroup, &group_subject(id))
            }
            Self::Ungroup(ids) => match ids.as_slice() {
                [id] => with_subject(StrKey::CommandLabelUngroup, &group_subject(id)),
                many => strings.fmt(
                    StrKey::CommandLabelUngroupMany,
                    &[("count", &many.len().to_string())],
                ),
            },
            Self::MoveRows { ids, group, .. } => {
                // Named for the group when a row enters it.
                let entered = group.as_ref().filter(|group| {
                    ids.iter().any(|id| {
                        instances::find(before, id)
                            .is_ok_and(|instance| instance.group.as_ref() != Some(*group))
                    })
                });
                match entered {
                    Some(group) => strings.fmt(
                        StrKey::CommandLabelMoveToGroup,
                        &[
                            ("subject", &subject_of(ids)),
                            ("group", &group_subject(group)),
                        ],
                    ),
                    None => with_subject(StrKey::CommandLabelReorderRows, &subject_of(ids)),
                }
            }
            Self::AddModels(placed) => models::add_label(strings, placed),
            Self::SetModel { id, edit } => models::set_label(strings, before, id, edit),
            Self::UpdateModels(update) => models::update_label(strings, update),
            Self::RelinkModel { id, source } => {
                models::relink_label(strings, before, id, source.as_ref())
            }
            Self::Together {
                verb,
                instances,
                bitmaps,
                ..
            } => with_subject(*verb, &items_subject(strings, before, instances, bitmaps)),
            Self::ConvertToPath(ids) => match shapes::sized(before, ids).as_slice() {
                [id] => with_subject(
                    StrKey::CommandLabelConvertToPath,
                    &subject_of(std::slice::from_ref(*id)),
                ),
                sized => strings.fmt(
                    StrKey::CommandLabelConvertToPaths,
                    &[("count", &sized.len().to_string())],
                ),
            },
        }
    }
}

/// The label of a change of the `visible` and `locked` flags: *Show*,
/// *Hide*, *Lock* or *Unlock* for one flag, else *Set flags of*.
const fn flags_key(visible: Option<bool>, locked: Option<bool>) -> StrKey {
    match (visible, locked) {
        (Some(true), None) => StrKey::CommandLabelShow,
        (Some(false), None) => StrKey::CommandLabelHide,
        (None, Some(true)) => StrKey::CommandLabelLock,
        (None, Some(false)) => StrKey::CommandLabelUnlock,
        _ => StrKey::CommandLabelSetFlags,
    }
}

/// The subject of a step on the shapes `instances` and the pictures
/// `bitmaps`: each kind's own (`“Oval”`, `3 shapes`, `2 pictures`), and
/// both joined, `“Oval” and “gradient”`, when there are some of each.
fn items_subject(
    strings: &Strings,
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
) -> String {
    let shapes = || instances::subject(strings, project, instances);
    let pictures = || bitmaps::subject(strings, project, bitmaps);
    match (instances.is_empty(), bitmaps.is_empty()) {
        (_, true) => shapes(),
        (true, false) => pictures(),
        (false, false) => strings.fmt(
            StrKey::CommandSubjectItems,
            &[("shapes", &shapes()), ("pictures", &pictures())],
        ),
    }
}

/// `“{name}”`, one named thing as a label's subject.
fn one(strings: &Strings, name: &str) -> String {
    strings.fmt(StrKey::CommandSubjectOne, &[("name", name)])
}

/// Rejects a value `dc_project::load` would reject at its boundary.
fn finite(field: &'static str, value: f64) -> Result<(), CommandError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(CommandError::InvalidValue { field, value })
    }
}

/// [`finite`] for an optional value.
fn finite_opt(field: &'static str, value: Option<f64>) -> Result<(), CommandError> {
    value.map_or(Ok(()), |v| finite(field, v))
}

/// Appends `tool` to `project`, refused when its id is taken or a number
/// cannot be stored.
fn add_tool(project: &mut Project, tool: &Tool) -> Result<(), CommandError> {
    if project.tools.iter().any(|t| t.id == tool.id) {
        return Err(CommandError::DuplicateId {
            kind: "a tool",
            id: tool.id.as_str().to_owned(),
        });
    }
    check_tool(tool)?;
    project.tools.push(tool.clone());
    Ok(())
}

/// A tool's numbers can be stored.
fn check_tool(tool: &Tool) -> Result<(), CommandError> {
    finite("tools[].diameter_mm", tool.diameter_mm)?;
    finite_opt("tools[].feed_mm_min", tool.feed_mm_min)?;
    finite_opt("tools[].plunge_mm_min", tool.plunge_mm_min)?;
    finite_opt("tools[].step_down_mm", tool.step_down_mm)?;
    finite_opt("tools[].step_over_fraction", tool.step_over_fraction)
}

/// A tab's numbers can be stored.
fn check_tab(tab: &PlacedTab) -> Result<(), CommandError> {
    finite("tabs[].x_mm", tab.x_mm)?;
    finite("tabs[].y_mm", tab.y_mm)?;
    finite("tabs[].width_mm", tab.width_mm)?;
    finite("tabs[].height_mm", tab.height_mm)
}

/// The placed tab `id` of `project`, to change.
fn find_tab_mut<'a>(
    project: &'a mut Project,
    id: &TabId,
) -> Result<&'a mut PlacedTab, CommandError> {
    project
        .tabs
        .iter_mut()
        .find(|t| t.id == *id)
        .ok_or_else(|| CommandError::UnknownTab { id: id.clone() })
}
