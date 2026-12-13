// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Operations list (`docs/specs/phase-4/functional.md`, capability 65;
//! mock-up `01-workspace.svg`; `experience.md`, section 7, "List row"):
//! the eight kinds, the *Add* menu partitioned by what the selection can
//! take, a new operation of a kind, and the rows the list draws.
//!
//! The Add menu's partition is PureCutCNC's (`OperationAddMenu.tsx`,
//! behaviour only): the kinds every selected shape can take first, the
//! rest below a divider with the reason each cannot; with nothing selected
//! one sentence says to select shapes. A shape takes a Pocket, a V-Carve or
//! an Inlay when it has a closed outline, a Drill or a Bore when it has a
//! circle (`dc_geometry::as_circle` on the placed outline, as the Drill
//! generator decides), and a Profile or an Engrave always.
//!
//! A Photo V-Carve carves a picture, not shapes (slice 15, #544), so the
//! shapes selected do not decide it ([`photo_target`]): it needs the
//! project to have a picture, and carves the selected one, or the only
//! one. With several pictures and not exactly one selected, its reason
//! says to select the one to carve.
//!
//! A new operation targets the selection, takes the project's first tool
//! that fits ([`fitting_tool`]: for V-Carve, Inlay and Photo V-Carve the
//! first their Tool row's picker offers, a V-bit or, for the first two, a
//! tapered ball nose (#685); an end mill or a drill for Drill; an end mill
//! otherwise), or none, is named
//! `<Kind> <n>` with the first `n` no operation has, and gets the CLI's
//! defaults: `init`'s Profile ([`dc_job::project_from::default_profile`]);
//! for the other kinds the settings the chapters' JSON blocks give, with
//! `init`'s safe Z, direction, entry, order and allowance. Every depth the
//! CLI leaves unset stays `null` (S20): the app never fills one in. The
//! model's `tool` is required, so "none" is the empty id, which validation
//! reports (`dangling_tool`) under the Tool row until one is picked.
//!
//! A Surface Rough and a Surface Finish cut models, not shapes (phase 7,
//! capabilities 143 and 144; slice 12): they are offered when the project
//! has a model, whatever is selected, and listed with that reason when it
//! has none. A new one targets the selected models, or the project's
//! only one ([`surface_targets`]), takes the settings of the capabilities'
//! tables, and **no tool**: its tool decides its feeds and how it is
//! spaced, so the user chooses it, and until then the Tool row says it is
//! required.

use dc_geometry::as_circle;
use dc_project::{
    BitmapId, BoreOp, Boundary, ClearanceStrategy, CutDirection, EngraveOp, Entry, Face,
    FinishDirection, FinishStrategy, InlayOp, InstanceId, MaleBoard, Operation, OperationId,
    PocketOp, Project, SurfaceFinishOp, SurfaceOrder, SurfaceRoughOp, Tool, ToolId, ToolKind,
    VCarveOp, VCarveStrategy, WallPass,
};

use crate::app::App;
use crate::command::Command;
use crate::strings::{StrKey, Strings};

/// An operation kind, as the Add menu lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Cut along outlines.
    Profile,
    /// Clear the inside of closed outlines.
    Pocket,
    /// Plunge at circles' centres.
    Drill,
    /// Cut circles to size on a helix.
    Bore,
    /// Trace paths on the line.
    Engrave,
    /// Carve along medial lines with a V-bit.
    VCarve,
    /// A V-bit inlay, both boards.
    Inlay,
    /// Carve a picture in grooves.
    PhotoVCarve,
    /// Clear the stock above models (format 33).
    SurfaceRough,
    /// Follow the surface of models (format 33).
    SurfaceFinish,
}

impl Kind {
    /// The kinds the Add menu offers and the editor has rows for, in the
    /// menu's order.
    pub const ALL: [Self; 10] = [
        Self::Profile,
        Self::Pocket,
        Self::Drill,
        Self::Bore,
        Self::Engrave,
        Self::VCarve,
        Self::Inlay,
        Self::PhotoVCarve,
        Self::SurfaceRough,
        Self::SurfaceFinish,
    ];

    /// The kind of `operation`.
    #[must_use]
    pub const fn of(operation: &Operation) -> Self {
        match operation {
            Operation::Profile(_) => Self::Profile,
            Operation::Pocket(_) => Self::Pocket,
            Operation::Drill(_) => Self::Drill,
            Operation::Bore(_) => Self::Bore,
            Operation::Engrave(_) => Self::Engrave,
            Operation::VCarve(_) => Self::VCarve,
            Operation::Inlay(_) => Self::Inlay,
            Operation::PhotoVCarve(_) => Self::PhotoVCarve,
            Operation::SurfaceRough(_) => Self::SurfaceRough,
            Operation::SurfaceFinish(_) => Self::SurfaceFinish,
        }
    }

    /// Its name, as the chapters give it.
    #[must_use]
    pub const fn label(self) -> StrKey {
        match self {
            Self::Profile => StrKey::OperationsKindProfile,
            Self::Pocket => StrKey::OperationsKindPocket,
            Self::Drill => StrKey::OperationsKindDrill,
            Self::Bore => StrKey::OperationsKindBore,
            Self::Engrave => StrKey::OperationsKindEngrave,
            Self::VCarve => StrKey::OperationsKindVCarve,
            Self::Inlay => StrKey::OperationsKindInlay,
            Self::PhotoVCarve => StrKey::OperationsKindPhotoVCarve,
            Self::SurfaceRough => StrKey::OperationsKindSurfaceRough,
            Self::SurfaceFinish => StrKey::OperationsKindSurfaceFinish,
        }
    }

    /// Whether `tool`'s type fits the kind, for a new operation's tool. A
    /// carve's is not decided by its type here: [`fitting_tool`] asks its
    /// picker, and so validation.
    fn fits(self, tool: &Tool) -> bool {
        match self {
            // A surface operation takes no tool until the user picks
            // one (the module's last paragraph).
            Self::SurfaceRough | Self::SurfaceFinish => false,
            Self::VCarve | Self::Inlay | Self::PhotoVCarve => false,
            Self::Drill => matches!(tool.cutter, ToolKind::EndMill | ToolKind::Drill),
            Self::Profile | Self::Pocket | Self::Bore | Self::Engrave => {
                matches!(tool.cutter, ToolKind::EndMill)
            }
        }
    }
}

/// The Add menu for a selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddMenu {
    /// The one sentence shown above the list while no shape is selected:
    /// why the kinds that cut shapes are not offered.
    pub prompt: Option<String>,
    /// The kinds the selection can take, in [`Kind::ALL`]'s order.
    pub available: Vec<Kind>,
    /// The rest, below the divider, each with why it cannot (`None` when
    /// the prompt says it for all).
    pub unavailable: Vec<(Kind, Option<String>)>,
}

/// What one instance's outlines are, for the menu's rules.
#[derive(Debug, Clone, Copy, Default)]
struct Outlines {
    closed: bool,
    circle: bool,
}

/// Instance `id`'s outlines placed as the generators place them.
fn outlines(project: &Project, id: &InstanceId) -> Outlines {
    let Some(instance) = project.instances.iter().find(|i| i.id == *id) else {
        return Outlines::default();
    };
    let Some(definition) = project.definitions.get(&instance.definition) else {
        return Outlines::default();
    };
    let mut found = Outlines::default();
    for profile in &definition.profiles {
        if !profile.is_closed() {
            continue;
        }
        found.closed = true;
        if !found.circle
            && let Ok(placed) = instance.transform.apply_polyline(profile)
        {
            found.circle = as_circle(&placed, project.flatten_tolerance_mm).is_some();
        }
    }
    found
}

/// The picture a new Photo V-Carve carves (capability 65; slice 15, #544),
/// given the pictures `selected`: the selected one, or with none selected
/// the project's only one.
///
/// # Errors
///
/// The reason the Add menu shows instead: the project has no picture, or
/// it has several and not exactly one of them is selected. A selected id
/// the project does not have is not a picture.
pub fn photo_target(project: &Project, selected: &[BitmapId]) -> Result<BitmapId, StrKey> {
    let has = |id: &BitmapId| project.bitmaps.iter().any(|b| b.id == *id);
    let selected: Vec<&BitmapId> = selected.iter().filter(|id| has(id)).collect();
    match (project.bitmaps.as_slice(), selected.as_slice()) {
        ([], _) => Err(StrKey::OperationsReasonPicture),
        (_, [one]) => Ok((*one).clone()),
        ([only], []) => Ok(only.id.clone()),
        _ => Err(StrKey::OperationsReasonOnePicture),
    }
}

/// Why `kind` cannot take the shapes `of`, or `None` when it can. A Photo
/// V-Carve takes no shapes: [`photo_target`] decides it.
fn refusal(kind: Kind, of: &[Outlines]) -> Option<StrKey> {
    match kind {
        Kind::Profile | Kind::Engrave => None,
        Kind::Pocket => {
            (!of.iter().all(|o| o.closed)).then_some(StrKey::OperationsReasonOpenPocket)
        }
        Kind::VCarve => {
            (!of.iter().all(|o| o.closed)).then_some(StrKey::OperationsReasonOpenVCarve)
        }
        Kind::Inlay => (!of.iter().all(|o| o.closed)).then_some(StrKey::OperationsReasonOpenInlay),
        Kind::Drill => {
            (!of.iter().all(|o| o.circle)).then_some(StrKey::OperationsReasonCircleDrill)
        }
        Kind::Bore => (!of.iter().all(|o| o.circle)).then_some(StrKey::OperationsReasonCircleBore),
        // Decided by the project's pictures and models, not its shapes.
        Kind::PhotoVCarve | Kind::SurfaceRough | Kind::SurfaceFinish => None,
    }
}

/// Why a surface operation of `kind` cannot be added to `project`, or
/// `None` when it can: it needs a model to cut.
fn surface_refusal(project: &Project, kind: Kind) -> Option<StrKey> {
    let has_model = project
        .instances
        .iter()
        .any(|instance| crate::editor::surface::is_model(project, &instance.id));
    match kind {
        Kind::SurfaceRough if !has_model => Some(StrKey::OperationsReasonModelRough),
        Kind::SurfaceFinish if !has_model => Some(StrKey::OperationsReasonModelFinish),
        _ => None,
    }
}

/// The models a new surface operation cuts, given the shapes `selected`:
/// the selected instances that are models', in their order; with none
/// selected, the project's only model; and none when it has several, so
/// the user says which (the Targets row then reads *No models*, and
/// validation asks for one).
#[must_use]
pub fn surface_targets(project: &Project, selected: &[InstanceId]) -> Vec<InstanceId> {
    let is_model = |id: &InstanceId| crate::editor::surface::is_model(project, id);
    let chosen: Vec<InstanceId> = selected.iter().filter(|id| is_model(id)).cloned().collect();
    if !chosen.is_empty() {
        return chosen;
    }
    let mut models = project
        .instances
        .iter()
        .map(|instance| &instance.id)
        .filter(|id| is_model(id));
    match (models.next(), models.next()) {
        (Some(only), None) => vec![only.clone()],
        _ => Vec::new(),
    }
}

/// Those of `ids` an operation can cut: every one that is not
/// construction geometry (phase 5, capability 100), in `ids`' order.
#[must_use]
pub fn cuttable(project: &Project, ids: &[InstanceId]) -> Vec<InstanceId> {
    ids.iter()
        .filter(|id| {
            project
                .instances
                .iter()
                .find(|instance| instance.id == **id)
                .is_none_or(|instance| !instance.construction)
        })
        .cloned()
        .collect()
}

/// The Add menu for the shapes `selected` and the pictures `pictures`
/// selected ([`crate::App::selected_pictures`]; capability 65). The kinds
/// that cut shapes are offered when every selected shape can take them,
/// and with no shape selected one sentence says to select some. A Photo
/// V-Carve is offered when there is a picture for it to carve
/// ([`photo_target`]), whatever shapes are selected, and listed with its
/// reason otherwise.
#[must_use]
pub fn add_menu(
    project: &Project,
    strings: &Strings,
    selected: &[InstanceId],
    pictures: &[BitmapId],
) -> AddMenu {
    // Construction geometry is never cut: an operation is offered for
    // the selected shapes that are, and takes those.
    let cut = cuttable(project, selected);
    let only_construction = !selected.is_empty() && cut.is_empty();
    let of: Vec<Outlines> = cut.iter().map(|id| outlines(project, id)).collect();
    let mut menu = AddMenu {
        prompt: selected
            .is_empty()
            .then(|| strings.get(StrKey::OperationsAddSelectShapes).to_owned()),
        available: Vec::new(),
        unavailable: Vec::new(),
    };
    for kind in Kind::ALL {
        let refused = match kind {
            Kind::PhotoVCarve => photo_target(project, pictures).err().map(Some),
            // A surface operation needs a model, and finds its own
            // targets among what is selected.
            Kind::SurfaceRough | Kind::SurfaceFinish => surface_refusal(project, kind).map(Some),
            // The prompt says it for every kind that cuts shapes.
            _ if selected.is_empty() => Some(None),
            _ if only_construction => Some(Some(StrKey::OperationsReasonConstruction)),
            _ => refusal(kind, &of).map(Some),
        };
        match refused {
            None => menu.available.push(kind),
            Some(reason) => menu
                .unavailable
                .push((kind, reason.map(|key| strings.get(key).to_owned()))),
        }
    }
    menu
}

/// The project's first tool that fits `kind`, as a new operation takes
/// it. For a carve (V-Carve, Inlay, Photo V-Carve) that is the first tool
/// its Tool row's picker offers ([`crate::editor::offered_tools`], which
/// asks validation what the kind carves with), so a new carve never names
/// a tool its picker would not list: a project whose only carving bit is
/// a tapered ball nose gets it for a V-Carve or an Inlay (#685), and a
/// Photo V-Carve takes a V-bit alone. For every other kind it is the
/// first tool of a type that fits.
#[must_use]
pub fn fitting_tool(project: &Project, kind: Kind) -> Option<ToolId> {
    let offered: Vec<&Tool> = match carve_probe(project, kind) {
        Some(carve) => crate::editor::offered_tools(project, &carve),
        None => project.tools.iter().filter(|t| kind.fits(t)).collect(),
    };
    offered.first().map(|t| t.id.clone())
}

/// A carve of `kind` with no tool and no targets, to ask its picker what
/// it offers; `None` for a kind that is not a carve. It is never stored,
/// so its name is not shown: the English table names it.
fn carve_probe(project: &Project, kind: Kind) -> Option<Operation> {
    let none = ToolId::new("");
    match kind {
        Kind::VCarve | Kind::Inlay => with_tool(project, &Strings::english(), kind, &[], none),
        Kind::PhotoVCarve => Some(Operation::PhotoVCarve(
            dc_job::project_from::default_photo_v_carve(BitmapId::new(""), none),
        )),
        Kind::Profile
        | Kind::Pocket
        | Kind::Drill
        | Kind::Bore
        | Kind::Engrave
        | Kind::SurfaceRough
        | Kind::SurfaceFinish => None,
    }
}

/// `<Kind> <n>` with the first `n` from 1 that no operation is named.
fn next_name(project: &Project, strings: &Strings, kind: Kind) -> String {
    let kind_name = strings.get(kind.label());
    (1_usize..)
        .map(|n| {
            strings.fmt(
                StrKey::OperationsName,
                &[("kind", kind_name), ("n", &n.to_string())],
            )
        })
        .find(|name| !project.operations.iter().any(|o| o.name() == name))
        .unwrap_or_else(|| kind_name.to_owned())
}

/// The first `op<n>` no operation has.
fn next_id(project: &Project) -> OperationId {
    let taken: Vec<&str> = project.operations.iter().map(|o| o.id().as_str()).collect();
    OperationId::new(crate::command::next_free_id(&taken, "op"))
}

/// A new Photo V-Carve of bitmap `image` (slice 15, #544): `init`'s
/// ([`dc_job::project_from::default_photo_v_carve`]: no maximum depth,
/// which is the user's (S20), raster grooves at 22.5° 1.1 groove widths
/// apart), with the project's first V-bit (or none, the empty id) and the
/// next free name and id.
#[must_use]
pub fn new_photo_v_carve(project: &Project, strings: &Strings, image: &BitmapId) -> Operation {
    let tool = fitting_tool(project, Kind::PhotoVCarve).unwrap_or_else(|| ToolId::new(""));
    let mut photo = dc_job::project_from::default_photo_v_carve(image.clone(), tool);
    photo.id = next_id(project);
    photo.name = next_name(project, strings, Kind::PhotoVCarve);
    Operation::PhotoVCarve(photo)
}

/// A new operation of `kind` on `targets` with the CLI's defaults, the
/// first fitting tool (or none, the empty id) and the next free name and
/// id. A Photo V-Carve has no targets: it carves the project's only
/// picture ([`photo_target`] with none selected; [`new_photo_v_carve`]
/// names one), and is `None` when that does not decide one.
#[must_use]
pub fn new_operation(
    project: &Project,
    strings: &Strings,
    kind: Kind,
    targets: &[InstanceId],
) -> Option<Operation> {
    let tool = fitting_tool(project, kind).unwrap_or_else(|| ToolId::new(""));
    with_tool(project, strings, kind, targets, tool)
}

/// The Floor stepover a new V-Carve starts with: none, so it takes its
/// tool's, when the tool has one; else [`V_CARVE_FLOOR_STEP_OVER`], where
/// it used to be unset and an error until typed (the testers of
/// 0.6.0-alpha.1: a beginner guessed 40 % and got 1.2 mm ridges). It is
/// in the field, to see and change, not a hidden default.
fn v_carve_floor_step_over(project: &Project, tool: &ToolId) -> Option<f64> {
    let tools = project.tools.iter().find(|t| t.id == *tool);
    tools
        .and_then(|t| t.step_over_fraction)
        .is_none()
        .then_some(V_CARVE_FLOOR_STEP_OVER)
}

/// The Floor stepover a new V-Carve gets when its tool has none, as a
/// fraction of the cut width at the flat depth: the book's 10 %, which
/// leaves ridges a tenth of the flat depth (the book's V-Carve chapter,
/// "The V-bit floor").
pub const V_CARVE_FLOOR_STEP_OVER: f64 = 0.1;

/// [`new_operation`] with `tool` as its tool, whatever the project's
/// tools are. A Photo V-Carve finds its own ([`new_photo_v_carve`]).
fn with_tool(
    project: &Project,
    strings: &Strings,
    kind: Kind,
    targets: &[InstanceId],
    tool: ToolId,
) -> Option<Operation> {
    let id = next_id(project);
    let name = next_name(project, strings, kind);
    let targets = targets.to_vec();
    let floor_step_over = v_carve_floor_step_over(project, &tool);
    // `init`'s Profile carries the settings every kind shares.
    let mut init = dc_job::project_from::default_profile(targets.clone(), tool.clone());
    let (safe_z_mm, through_cut_allowance_mm) = (init.safe_z_mm, init.through_cut_allowance_mm);
    let (direction, machining_order) = (init.direction, init.machining_order);
    let depth_passes = init.depth_passes;
    Some(match kind {
        Kind::Profile => {
            init.id = id;
            init.name = name;
            // A two-sided project's tabs are the shapes', placed once
            // (twins-and-through capability 235): no request.
            if project.stock.sides.is_two() {
                init.tabs = None;
            }
            Operation::Profile(init)
        }
        Kind::Pocket => Operation::Pocket(PocketOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets,
            tool,
            strategy: ClearanceStrategy::Offset,
            wall_pass: WallPass::Last,
            depth: None,
            step_down_mm: None,
            depth_passes,
            step_over_fraction: None,
            direction,
            stock_to_leave_mm: 0.0,
            rest_of: None,
            entry: init.entry,
            corner_relief: init.corner_relief,
            machining_order,
            through_cut_allowance_mm,
            safe_z_mm,
            face: dc_project::Face::Top,
        }),
        Kind::Drill => {
            Operation::Drill(dc_job::project_from::default_drill(id, name, targets, tool))
        }
        Kind::Bore => Operation::Bore(BoreOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets,
            tool,
            depth: None,
            pitch_mm: None,
            direction,
            stock_to_leave_mm: 0.0,
            through_cut_allowance_mm,
            safe_z_mm,
            face: dc_project::Face::Top,
        }),
        Kind::Engrave => Operation::Engrave(EngraveOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets,
            tool,
            depth: None,
            step_down_mm: None,
            depth_passes,
            alternate_direction: false,
            enter: dc_project::PathPoint::Auto,
            leave: dc_project::PathPoint::Auto,
            machining_order,
            through_cut_allowance_mm,
            safe_z_mm,
            face: dc_project::Face::Top,
        }),
        Kind::VCarve => Operation::VCarve(VCarveOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets,
            tool,
            strategy: VCarveStrategy::Medial,
            clearing: Vec::new(),
            depth_passes,
            flat_depth_mm: None,
            start_depth_mm: 0.0,
            start_plane_cleared_externally: false,
            step_over_fraction: floor_step_over,
            machining_order,
            through_cut_allowance_mm,
            safe_z_mm,
            face: dc_project::Face::Top,
            surface_models: Vec::new(),
        }),
        Kind::Inlay => Operation::Inlay(InlayOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets,
            tool,
            male_board: MaleBoard::default(),
            depth_mm: None,
            glue_gap_mm: None,
            plug_depth_mm: None,
            margin_mm: None,
            outline_rounding_mm: None,
            boundary: Vec::new(),
            clearing: Vec::new(),
            depth_passes,
            step_over_fraction: None,
            machining_order,
            through_cut_allowance_mm,
            safe_z_mm,
            cut_out: None,
            face: dc_project::Face::Top,
            surface: None,
        }),
        Kind::PhotoVCarve => {
            let image = photo_target(project, &[]).ok()?;
            new_photo_v_carve(project, strings, &image)
        }
        // Capability 143's table.
        Kind::SurfaceRough => Operation::SurfaceRough(SurfaceRoughOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets: surface_targets(project, &targets),
            tool,
            step_down_mm: None,
            step_over_fraction: None,
            clearance: ClearanceStrategy::Offset,
            direction: CutDirection::Conventional,
            order: SurfaceOrder::ByArea,
            leave_radial_mm: 0.0,
            leave_axial_mm: 0.0,
            entry: Entry::Plunge,
            boundary: Boundary::ToModelEdge,
            safe_z_mm,
            face: dc_project::Face::Top,
            past_edge_mm: 0.0,
            rest_of: None,
        }),
        // Capability 144's table.
        Kind::SurfaceFinish => Operation::SurfaceFinish(SurfaceFinishOp {
            twin: None,
            stop_after: None,
            id,
            name,
            enabled: true,
            targets: surface_targets(project, &targets),
            tool,
            strategy: FinishStrategy::Parallel,
            scallop_height_mm: None,
            step_over_fraction: None,
            step_down_mm: None,
            angle_deg: 0.0,
            direction: FinishDirection::Conventional,
            leave_mm: 0.0,
            slope_min_deg: None,
            slope_max_deg: None,
            adaptive: true,
            cleanup: None,
            boundary: Boundary::ToModelEdge,
            safe_z_mm,
            face: dc_project::Face::Top,
            past_edge_mm: 0.0,
        }),
    })
}

/// *Add ▸ `kind`* on the shapes `selected` and the pictures `pictures`
/// selected: `None` when [`add_menu`] does not offer the kind for
/// them. A Photo V-Carve carves [`photo_target`]'s picture; every other
/// kind targets the shapes.
#[must_use]
pub fn add(
    project: &Project,
    strings: &Strings,
    kind: Kind,
    selected: &[InstanceId],
    pictures: &[BitmapId],
) -> Option<Command> {
    add_on(project, strings, kind, selected, pictures, Face::Top)
}

/// [`add`] on side `face` of a two-sided project (two-sided functional
/// spec, capability 160: "a new operation is added to the side being
/// looked at"). With one side the operation is the top's, whatever
/// `face` says.
#[must_use]
pub fn add_on(
    project: &Project,
    strings: &Strings,
    kind: Kind,
    selected: &[InstanceId],
    pictures: &[BitmapId],
    face: Face,
) -> Option<Command> {
    let face = if project.stock.sides.is_two() {
        face
    } else {
        Face::Top
    };
    if !add_menu(project, strings, selected, pictures)
        .available
        .contains(&kind)
    {
        return None;
    }
    let operation = if kind == Kind::PhotoVCarve {
        let image = photo_target(project, pictures).ok()?;
        new_photo_v_carve(project, strings, &image)
    } else {
        new_operation(project, strings, kind, &cuttable(project, selected))?
    };
    Some(Command::AddOperation(operation.with_face(face)))
}

/// The tools *Add rest rough* offers for Surface Rough `of` (rest-rough
/// functional spec, capability 225), by id and name: every end mill and
/// ball nose of the project, those smaller than the rough's first, each
/// part smallest first, in list order where they are the same size.
/// Empty for any other operation.
#[must_use]
pub fn rest_rough_tools(project: &Project, of: &OperationId) -> Vec<(ToolId, String)> {
    let Some(Operation::SurfaceRough(rough)) = project.operations.iter().find(|o| o.id() == of)
    else {
        return Vec::new();
    };
    let rough_mm = project
        .tools
        .iter()
        .find(|t| t.id == rough.tool)
        .map_or(f64::INFINITY, |t| t.diameter_mm);
    let mut tools: Vec<&dc_project::Tool> = project
        .tools
        .iter()
        .filter(|t| matches!(t.cutter, ToolKind::EndMill | ToolKind::BallNose))
        .collect();
    tools.sort_by(|a, b| {
        let smaller = |t: &dc_project::Tool| t.diameter_mm >= rough_mm;
        smaller(a)
            .cmp(&smaller(b))
            .then(a.diameter_mm.total_cmp(&b.diameter_mm))
    });
    tools
        .into_iter()
        .map(|t| (t.id.clone(), t.name.clone()))
        .collect()
}

/// Moving operation `id` to position `to`, or `None` when it is there.
#[must_use]
pub fn reorder(project: &Project, id: &OperationId, to: usize) -> Option<Command> {
    let from = project.operations.iter().position(|o| o.id() == id)?;
    (from != to && to < project.operations.len())
        .then(|| Command::ReorderOperation { id: id.clone(), to })
}

/// Moving operation `id` to row `to` of `rows`, the list as shown
/// ([`rows`]: one side's operations in a two-sided project): it takes
/// the place in the project's list of the row that is there, so the
/// other side's operations keep their order among themselves and it
/// keeps its side. `None` when it is there, or `to` is no row.
#[must_use]
pub fn reorder_shown(
    project: &Project,
    rows: &[ListRow],
    id: &OperationId,
    to: usize,
) -> Option<Command> {
    reorder(project, id, rows.get(to)?.position)
}

/// The palette index of the colour of the operation at `position` in the
/// project's list (capability 73, *By operation*: "each operation its own
/// colour, repeating after eight"): the position itself, counting every
/// operation, ticked or not. This is the one rule for an operation's
/// colour: its row's glyph, its editor's header, every tool run of its
/// toolpath on both boards (`scene::SceneOperation::colour`), its target
/// marks and its swatch in the Layers key all read it, so they cannot
/// differ. It depends on nothing but the list's order: unticking an
/// operation, an operation that fails, or one with clearing passes moves
/// no other operation's colour. The shell takes it modulo the palette's
/// eight.
#[must_use]
pub const fn colour_at(position: usize) -> usize {
    position
}

/// The palette index of operation `id`'s colour ([`colour_at`] its place
/// in `project`'s list); `None` when the project has no such operation.
#[must_use]
pub fn colour(project: &Project, id: &OperationId) -> Option<usize> {
    project
        .operations
        .iter()
        .position(|o| o.id() == id)
        .map(colour_at)
}

/// A row's status cell (`experience.md`, section 7, "Status cell").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Nothing to say.
    Clean,
    /// Waiting for its result: the spinner.
    Generating,
    /// This many warnings (hints aside).
    Warnings(usize),
    /// An error stops it.
    Error,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    /// The operation.
    pub id: OperationId,
    /// Its place in the project's list, from 0: the row's own place with
    /// one side, and what [`reorder_shown`] moves by with two.
    pub position: usize,
    /// The side it could be moved to, in a two-sided project: the one it
    /// is not on (its row's *Move to the bottom side*, or *top*). `None`
    /// with one side.
    pub other_side: Option<Face>,
    /// Its kind, for the glyph.
    pub kind: Kind,
    /// The palette index of its colour ([`colour`]): its glyph's, and its
    /// toolpaths' on the Viewport.
    pub colour: usize,
    /// Its name.
    pub name: String,
    /// Whether it is cut.
    pub enabled: bool,
    /// The second line: the kind and the tool's name.
    pub detail: String,
    /// Whether its toolpath is hidden (the eye; view state).
    pub hidden: bool,
    /// Whether the editor shows it.
    pub editing: bool,
    /// The status cell.
    pub status: Status,
    /// What hovering the status cell lists: the operation's errors, then
    /// its warnings, as the Warnings panel words them; first of all that
    /// it cuts nothing, when it does not.
    pub messages: Vec<String>,
    /// Whether it is generated and cuts nothing ([`cuts_nothing`]).
    pub cuts_nothing: bool,
}

/// Whether operation `id` is enabled, generated for the project as it
/// is, and left with nothing to cut: no feed move and no hole in any of
/// its runs. A bit too wide for every shape of a Pocket does that, and
/// the warnings say why for each shape; this says it of the operation.
/// Not so while it is being generated, when an error keeps it from being
/// generated, or when it is switched off.
#[must_use]
pub fn cuts_nothing(app: &App, id: &OperationId) -> bool {
    let enabled = app
        .project()
        .operations
        .iter()
        .any(|op| op.id() == id && op.enabled());
    let generation = app.generation();
    if !enabled || generation.is_regenerating(id) || !generation.is_current(id) {
        return false;
    }
    // A generator that refused the operation leaves no runs, and an
    // empty list is no proof the tool cuts nothing: the error says why.
    generation.result(id).is_some_and(|result| {
        !result.findings.has_errors()
            && result.runs.iter().all(|run| {
                run.holes.as_ref().is_none_or(Vec::is_empty)
                    && !run
                        .toolpath
                        .moves
                        .iter()
                        .any(|step| step.feed_mm_min.is_some())
            })
    })
}

/// The operation the editor shows after a click on shape `id` on the
/// Operations step: the one it shows, `editing`, when that cuts the
/// shape; else the first in cut order that does; `None`, the editor
/// closed, when none does. The testers of 0.6.0-alpha.1 clicked a shape
/// with another operation open and typed its depth into that one.
#[must_use]
pub fn shown_for_shape(
    project: &Project,
    editing: Option<&OperationId>,
    id: &InstanceId,
) -> Option<OperationId> {
    let cuts = |op: &Operation| op.targets().contains(id);
    if let Some(open) = editing
        && project
            .operations
            .iter()
            .any(|op| op.id() == open && cuts(op))
    {
        return Some(open.clone());
    }
    project
        .operations
        .iter()
        .find(|op| cuts(op))
        .map(|op| op.id().clone())
}

/// The list's rows, in cut order (capability 65): in a two-sided
/// project, those of the side shown ([`App::face`]; two-sided functional
/// spec, capability 160), each with the colour of its place in the whole
/// list.
#[must_use]
pub fn rows(app: &App) -> Vec<ListRow> {
    let project = app.project();
    let strings = app.strings();
    let findings = app.warnings();
    let generation = app.generation();
    let two_sided = project.stock.sides.is_two();
    let face = app.face();
    project
        .operations
        .iter()
        .enumerate()
        .filter(|(_, op)| !two_sided || op.face() == face)
        .map(|(index, op)| {
            let kind = Kind::of(op);
            let tool = project
                .tools
                .iter()
                .find(|t| t.id == *op.tool())
                .map_or_else(
                    || strings.get(StrKey::OperationsNoTool),
                    |t| t.name.as_str(),
                );
            let mine = || findings.iter().filter(|f| f.op.as_ref() == Some(op.id()));
            let nothing = cuts_nothing(app, op.id());
            let status = if generation.is_regenerating(op.id()) {
                Status::Generating
            } else if mine().any(|f| f.tier == dc_job::Tier::Error) {
                Status::Error
            } else {
                match mine().filter(|f| f.tier == dc_job::Tier::Warning).count() {
                    // Cutting nothing is worth a mark with no warning
                    // beside it.
                    0 if nothing => Status::Warnings(1),
                    0 => Status::Clean,
                    n => Status::Warnings(n),
                }
            };
            let kind_label = if nothing {
                strings.get(StrKey::OperationsCutsNothing)
            } else {
                strings.get(kind.label())
            };
            ListRow {
                id: op.id().clone(),
                position: index,
                other_side: two_sided.then(|| op.face().other()),
                kind,
                colour: colour_at(index),
                name: op.name().to_owned(),
                enabled: op.enabled(),
                detail: strings.fmt(
                    StrKey::OperationsDetail,
                    &[("kind", kind_label), ("tool", tool)],
                ),
                hidden: app.view().hidden_ops.contains(op.id()),
                editing: app.editing() == Some(op.id()),
                status,
                messages: nothing
                    .then(|| strings.get(StrKey::OperationsCutsNothingNote).to_owned())
                    .into_iter()
                    .chain(
                        [dc_job::Tier::Error, dc_job::Tier::Warning]
                            .into_iter()
                            .flat_map(|tier| mine().filter(move |f| f.tier == tier))
                            .map(|f| f.message.clone()),
                    )
                    .collect(),
                cuts_nothing: nothing,
            }
        })
        .collect()
}

/// The *Stop* divider that follows operation `id` in the list, with its
/// note (stop-after spec, capability 243): `Stop: Pin the stock …`, or
/// `Stop: the program ends here.` with no note; `None` when the
/// operation has no stop, or is disabled, which ignores it.
#[must_use]
pub fn stop_after(project: &Project, strings: &Strings, id: &OperationId) -> Option<String> {
    let op = project.operations.iter().find(|op| op.id() == id)?;
    let stop = op.stop_after().filter(|_| op.enabled())?;
    let note = stop.note.trim();
    Some(if note.is_empty() {
        strings.get(StrKey::OperationsStop).to_owned()
    } else {
        strings.fmt(StrKey::OperationsStopNote, &[("note", note)])
    })
}

/// Whether a *Glue-up* divider follows operation `id` in the list
/// (carved-inlay addendum, capability 213): it is an enabled Inlay on
/// the model's surface, whose glue-up divides the stock's programs.
#[must_use]
pub fn glue_up_after(project: &Project, id: &OperationId) -> bool {
    project.operations.iter().any(|op| {
        matches!(op, Operation::Inlay(inlay) if inlay.id == *id && inlay.enabled && inlay.surface.is_some())
    })
}
