// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A new project from a drawing (`docs/specs/phase-4/design.md`, "Data
//! model → dc-job"), moved from `crates/dreamcarve/src/init.rs` with its
//! defaults unchanged (`docs/specs/phase-1/design.md`, "CLI (dreamcarve)"):
//! stock = drawing bounds plus a 10 mm margin on each side; origin
//! bottom-left at the stock top; and, with defaults, one placeholder tool
//! "Set me" (6.35 mm, 2 flutes, no feeds or step-down) and one outside
//! climb Profile of every closed shape, safe Z 5 mm, asking for four
//! 8 × 3 mm rectangular tabs on each part it cuts and none on its holes
//! (#105, ADR-0005). The app passes `with_defaults: false` (functional
//! spec, open question 1): shapes and stock only, since its empty
//! Operations list and *Add* do what the placeholder does for a CLI user.
//!
//! The stock thickness, the Profile depth, the feeds, the spindle speed and
//! the step-down are left unset (`null`), so `export` refuses the project
//! until the user fills them in (S3, #64, #98): a drawing cannot say what
//! the material or the machine is. The step-down is the tool's: the
//! operation's, which would override it, stays `null` too.
//!
//! [`picture`] is the same for a picture (format 27; #645): the bitmap
//! placed with the same margin, a 60° V-bit and one Photo V-Carve.
//!
//! [`mesh`] and [`heightmap`] are the same for a model (phase 7
//! functional spec, capability 128, *New from model…*): the stock sized
//! round the model's outline with the same margin, and its thickness
//! taken from the model, which does say how thick the material must be.
//! No tool and no operation: the user adds the surface operations.

use std::collections::BTreeMap;

use dc_geometry::{FLATTEN_TOLERANCE_DEFAULT_MM, MAX_COORDINATE_MM, Point, Rect, Transform};
use dc_project::{
    BitmapId, CURRENT_VERSION, CornerRelief, CutDirection, DepthPasses, Entry, Grayscale, Heights,
    MachineOrigin, MachiningOrder, Operation, OperationId, OriginXy, OriginZ, PhotoStrategy,
    PhotoVCarveOp, PostProcessorRef, ProfileOp, Project, Side, StartAt, Stock, TabPlacement,
    TabShape, TabSpec, Tool, ToolId, ToolKind, Units,
};

use crate::error::JobError;
use crate::import::Drawing;
use crate::model::{HeightmapChoice, MeshChoice, Placed, SourceFile};
use crate::picture::PictureSize;
use dc_import::model::{HeightsFile, MeshFile};

/// Margin between the drawing's bounds and each stock edge, mm.
pub const STOCK_MARGIN_MM: f64 = 10.0;
/// Stock sizes and instance offsets are rounded up to this many steps per
/// millimetre (0.01 mm), so the file reads cleanly.
const ROUND_STEPS_PER_MM: f64 = 100.0;
/// How far a value may sit above a 0.01 mm step and still round down to it.
/// The imported bounds come from flattened curves and carry noise of a few
/// micrometres (the coaster's circle spans 4.9999981..95.0000026 mm), which
/// would otherwise push a 110 mm stock to 110.01 and shift the drawing by
/// 0.01 mm. The margin can fall short by less than this, which is below the
/// 0.001 mm resolution programs are written with.
const ROUND_SLACK_MM: f64 = 0.001;
/// The placeholder tool: a 1/4" two-flute end mill.
const TOOL_ID: &str = "t1";
const TOOL_NAME: &str = "Set me";
const TOOL_DIAMETER_MM: f64 = 6.35;
const TOOL_FLUTES: u8 = 2;
/// The one operation the defaults write, a Profile, and its settings.
const OPERATION_ID: &str = "op1";
/// Arc-fitting tolerance a new project starts with, mm (functional spec,
/// capability 24). The app's *New* starts from it too.
pub const ARC_FIT_TOLERANCE_MM: f64 = 0.01;
const SAFE_Z_MM: f64 = 5.0;
const TAB_COUNT: u8 = 4;
const TAB_WIDTH_MM: f64 = 8.0;
const TAB_HEIGHT_MM: f64 = 3.0;
/// The ramp angle a new project's Profile enters each pass at, degrees
/// (functional spec, capability 16; #119).
const INIT_RAMP_ANGLE_DEG: f64 = dc_cam::entry::INIT_RAMP_ANGLE_DEG;

/// `value_mm` rounded up to the next multiple of 0.01 mm, ignoring up to
/// `ROUND_SLACK_MM` of noise above a multiple.
fn round_up_mm(value_mm: f64) -> f64 {
    ((value_mm - ROUND_SLACK_MM) * ROUND_STEPS_PER_MM).ceil() / ROUND_STEPS_PER_MM
}

/// A stock sized round some shapes ([`fit_stock`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StockFit {
    /// The translation that moves the shapes so their bounds sit the
    /// margin in from the stock's bottom-left corner.
    pub shift: Transform,
    /// The stock width, mm.
    pub width_mm: f64,
    /// The stock height, mm.
    pub height_mm: f64,
}

/// The stock `init` sizes round shapes with `bounds` (mm, project space)
/// at `margin_mm` from every edge, and the shift that places them: the
/// rule [`drawing`] applies with [`STOCK_MARGIN_MM`], for the app's *Fit
/// stock to shapes* with the margin the user types (functional spec,
/// capability 61). Offsets and sizes are rounded up to 0.01 mm, so the
/// shapes stay at least the margin (less `ROUND_SLACK_MM`) from every edge
/// and the file reads cleanly.
#[must_use]
pub fn fit_stock(bounds: Rect, margin_mm: f64) -> StockFit {
    let dx_mm = round_up_mm(margin_mm - bounds.min.x);
    let dy_mm = round_up_mm(margin_mm - bounds.min.y);
    StockFit {
        shift: Transform::translate(dx_mm, dy_mm),
        width_mm: round_up_mm(bounds.max.x + dx_mm + margin_mm),
        height_mm: round_up_mm(bounds.max.y + dy_mm + margin_mm),
    }
}

/// The project `dreamcarve init` writes for `import`, named `name` (the
/// drawing's file stem), with post-processor `post_processor` and
/// `display_units`. Instances are moved so the drawing's bounds sit at
/// least [`STOCK_MARGIN_MM`] in from the stock's bottom-left corner;
/// definitions keep the imported coordinates. The imported bounds carry
/// float noise from flattening, so the offset and the stock size are
/// rounded up to 0.01 mm: the drawing stays at least [`STOCK_MARGIN_MM`]
/// (less under `ROUND_SLACK_MM`) from every edge, and the file reads
/// cleanly. With `with_defaults` the project also has the placeholder tool
/// and the Profile of every closed shape; without, it has no tool and no
/// operation (functional spec, acceptance 63).
///
/// # Errors
///
/// [`JobError::NoShapes`] for a drawing with nothing to import, and
/// [`JobError::StockTooLarge`] when the drawing imported within
/// [`MAX_COORDINATE_MM`] but the margin pushes the stock past it: better
/// refused than written as a project `check` rejects.
pub fn drawing(
    name: &str,
    import: Drawing,
    post_processor: PostProcessorRef,
    display_units: Units,
    with_defaults: bool,
) -> Result<Project, JobError> {
    let bounds = import.bounds().ok_or(JobError::NoShapes)?;
    let (definitions, instances) = import.into_shapes();
    let project = default_project(
        name,
        definitions,
        instances,
        bounds,
        post_processor,
        display_units,
        with_defaults,
    );
    let stock = &project.stock;
    if stock.width_mm > MAX_COORDINATE_MM || stock.height_mm > MAX_COORDINATE_MM {
        return Err(JobError::StockTooLarge {
            width_mm: stock.width_mm,
            height_mm: stock.height_mm,
            margin_mm: STOCK_MARGIN_MM,
            limit_mm: MAX_COORDINATE_MM,
        });
    }
    Ok(project)
}

/// Builds the project with the `init` defaults ([`drawing`]).
fn default_project(
    name: &str,
    definitions: Vec<dc_project::FeatureDefinition>,
    mut instances: Vec<dc_project::FeatureInstance>,
    bounds: Rect,
    post_processor: PostProcessorRef,
    display_units: Units,
    with_defaults: bool,
) -> Project {
    let fit = fit_stock(bounds, STOCK_MARGIN_MM);
    for instance in &mut instances {
        instance.transform = instance.transform.then(fit.shift);
    }
    let definitions: BTreeMap<_, _> = definitions.into_iter().map(|d| (d.id.clone(), d)).collect();
    let (tools, operations) = if with_defaults {
        // Profile cuts closed shapes only; open paths stay in the project
        // for the user to see, untargeted (functional spec, capability 8).
        let targets = instances
            .iter()
            .filter(|i| {
                definitions
                    .get(&i.definition)
                    .is_some_and(|d| d.profiles.iter().any(|p| p.is_closed()))
            })
            .map(|i| i.id.clone())
            .collect();
        let tool = placeholder_tool(ToolId::new(TOOL_ID), TOOL_NAME);
        let profile = default_profile(targets, tool.id.clone());
        (vec![tool], vec![Operation::Profile(profile)])
    } else {
        (Vec::new(), Vec::new())
    };
    Project {
        version: CURRENT_VERSION,
        name: name.to_owned(),
        display_units,
        flatten_tolerance_mm: FLATTEN_TOLERANCE_DEFAULT_MM,
        arc_fit_tolerance_mm: Some(ARC_FIT_TOLERANCE_MM),
        stock: Stock {
            width_mm: fit.width_mm,
            height_mm: fit.height_mm,
            thickness_mm: None,
            sides: dc_project::Sides::One,
        },
        origin: MachineOrigin {
            xy: OriginXy::BottomLeft,
            z: OriginZ::StockTop,
        },
        // #283: the clearance, tool-change and park heights are the
        // user's to set, like the thickness; unset, the program is as
        // before they existed.
        heights: Heights::unset(),
        definitions,
        instances,
        // A drawing brings no picture (format 27).
        bitmaps: Vec::new(),
        tools,
        operations,
        tabs: Vec::new(),
        groups: Vec::new(),
        post_processor,
        models: Vec::new(),
        model_tabs: Vec::new(),
    }
}

/// `init`'s placeholder tool, under `id` and `name`: a 1/4" two-flute end
/// mill (the file needs a diameter) with no feed, plunge rate, speed,
/// step-down or stepover, which are never invented (S20). `init` writes it
/// as `t1`, "Set me"; the app's *New tool* (functional spec, phase 4,
/// capability 63) starts from it too.
#[must_use]
pub fn placeholder_tool(id: ToolId, name: impl Into<String>) -> Tool {
    Tool {
        id,
        name: name.into(),
        vendor: None,
        product_id: None,
        number: None,
        cutter: ToolKind::EndMill,
        diameter_mm: TOOL_DIAMETER_MM,
        flutes: TOOL_FLUTES,
        feed_mm_min: None,
        plunge_mm_min: None,
        rpm: None,
        step_down_mm: None,
        step_over_fraction: None,
    }
}

/// The Profile `op1` of `targets` with `tool`: outside, climb, no depth,
/// even depth passes (format 32), a
/// tab request of four 8 × 3 mm rect tabs off the corners and not on
/// holes, a 15° ramp into each pass, safe Z 5 mm. The app's *Add ▸
/// Profile* starts from it too (functional spec, capability 65), so a new
/// Profile is `init`'s whichever shell made it.
#[must_use]
pub fn default_profile(targets: Vec<dc_project::InstanceId>, tool: ToolId) -> ProfileOp {
    ProfileOp {
        twin: None,
        stop_after: None,
        id: OperationId::new(OPERATION_ID),
        name: "Profile".into(),
        enabled: true,
        targets,
        tool,
        side: Side::Outside,
        depth: None,
        step_down_mm: None,
        depth_passes: DepthPasses::Even,
        direction: CutDirection::Climb,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: SAFE_Z_MM,
        tabs: Some(TabSpec {
            placement: TabPlacement::Count { count: TAB_COUNT },
            width_mm: TAB_WIDTH_MM,
            height_mm: TAB_HEIGHT_MM,
            shape: TabShape::Rect,
            // #109: a hole's slug is waste.
            on_holes: false,
            // #285: tabs are weakest, and hardest to clean up, on a corner.
            avoid_corners: true,
        }),
        machining_order: MachiningOrder::FullDepthFirst,
        entry: Entry::Ramp {
            angle_deg: INIT_RAMP_ANGLE_DEG,
        },
        lead: None,
        corner_relief: CornerRelief::None,
        last_pass: None,
        start: StartAt::Auto,
        face: dc_project::Face::Top,
        alternate_direction: false,
    }
}

/// How far a new Drill retracts between pecks, mm: the Add menu's.
pub const DRILL_RETRACT_MM: f64 = 1.0;

/// A new Drill as the Add menu makes one, `id` and `name` given: of
/// `targets` with `tool`, a simple cycle, no depth until one is typed,
/// and the settings every kind shares from [`default_profile`] (its safe
/// Z and its through-cut allowance). The window's Add menu and `dreamcarve
/// sides holes` both make their Drill here.
#[must_use]
pub fn default_drill(
    id: OperationId,
    name: String,
    targets: Vec<dc_project::InstanceId>,
    tool: ToolId,
) -> dc_project::DrillOp {
    let shared = default_profile(targets.clone(), tool.clone());
    dc_project::DrillOp {
        twin: None,
        stop_after: None,
        id,
        name,
        enabled: true,
        targets,
        tool,
        cycle: dc_project::DrillCycle::Simple,
        dwell_s: 0.0,
        depth: None,
        retract_mm: DRILL_RETRACT_MM,
        through_cut_allowance_mm: shared.through_cut_allowance_mm,
        safe_z_mm: shared.safe_z_mm,
        allow_tool_wider_than_hole: false,
        face: dc_project::Face::Top,
    }
}

/// [`default_drill`] for `project` as the Add menu names it in English:
/// the first `op<n>` no operation has, and *Drill n* with the first `n`
/// from 1 no operation is named.
#[must_use]
pub fn new_drill(
    project: &dc_project::Project,
    targets: Vec<dc_project::InstanceId>,
    tool: ToolId,
) -> dc_project::DrillOp {
    let taken: Vec<&str> = project.operations.iter().map(|o| o.id().as_str()).collect();
    let id = OperationId::new(crate::sides::next_free_id(&taken, "op"));
    let name = (1_usize..)
        .map(|n| format!("Drill {n}"))
        .find(|name| !project.operations.iter().any(|o| o.name() == name))
        .unwrap_or_else(|| "Drill".to_owned());
    default_drill(id, name, targets, tool)
}

/// The project `dreamcarve init` writes for a picture, named `name` (the
/// picture's file stem; design spec, "CLI"; functional spec, capability
/// 46): the bitmap `b1` of `pixels` at `size`, placed as a drawing is,
/// its bottom-left corner [`STOCK_MARGIN_MM`] in from the stock's (the
/// margin S7 needs, since a full-depth groove at the picture's edge
/// reaches half its width past the footprint), with the stock sized round
/// it; and, `with_defaults`, the V-bit `t1` ([`photo_v_bit`]) and the
/// Photo V-Carve `op1` of it ([`default_photo_v_carve`]). The thickness,
/// the Photo's maximum depth and the tool's feeds and speed are left
/// unset (S3): a picture cannot say what the material or the machine is.
/// The app's *New from picture* leaves the tool and the operation out,
/// as its *New from drawing* does: a placeholder bit with no feeds is a
/// trap the library picker avoids (phase 4, capability 51).
///
/// # Errors
///
/// [`JobError::PictureSize`] for a size that is not a positive length,
/// [`JobError::StockTooLarge`] when the footprint with the margin is past
/// [`MAX_COORDINATE_MM`], and [`JobError::Picture`] when the pixels
/// cannot be encoded.
pub fn picture(
    name: &str,
    pixels: &Grayscale,
    size: PictureSize,
    post_processor: PostProcessorRef,
    display_units: Units,
    with_defaults: bool,
) -> Result<Project, JobError> {
    let fit = picture_stock(pixels.width_px, pixels.height_px, size)?;
    let corner = fit.shift.apply(Point::new(0.0, 0.0));
    let bitmap = crate::picture::bitmap(BitmapId::new(BITMAP_ID), name, pixels, size, corner)?;
    let (tools, operations) = if with_defaults {
        let tool = photo_v_bit();
        let photo = default_photo_v_carve(bitmap.id.clone(), tool.id.clone());
        (vec![tool], vec![Operation::PhotoVCarve(photo)])
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(Project {
        version: CURRENT_VERSION,
        name: name.to_owned(),
        display_units,
        flatten_tolerance_mm: FLATTEN_TOLERANCE_DEFAULT_MM,
        arc_fit_tolerance_mm: Some(ARC_FIT_TOLERANCE_MM),
        stock: Stock {
            width_mm: fit.width_mm,
            height_mm: fit.height_mm,
            thickness_mm: None,
            sides: dc_project::Sides::One,
        },
        origin: MachineOrigin {
            xy: OriginXy::BottomLeft,
            z: OriginZ::StockTop,
        },
        heights: Heights::unset(),
        definitions: BTreeMap::new(),
        instances: Vec::new(),
        bitmaps: vec![bitmap],
        tools,
        operations,
        tabs: Vec::new(),
        groups: Vec::new(),
        post_processor,
        models: Vec::new(),
        model_tabs: Vec::new(),
    })
}

/// The project `dreamcarve init` writes for the mesh file `file`, named
/// `choice.name` (phase 7 functional spec, capability 128, *New from
/// model…*): its models placed as [`crate::model::place_mesh`] places
/// them, then moved with the stock sized round their outlines as
/// [`drawing`] sizes it, [`STOCK_MARGIN_MM`] from every edge. The
/// thickness is the height the bodies reach together as `choice` stands
/// them, rounded up to 0.01 mm, so the highest point is at the stock top
/// and the lowest at its bottom. No tool and no operation.
///
/// # Errors
///
/// What [`crate::model::place_mesh`] fails with, and
/// [`JobError::StockTooLarge`] when the margin pushes the stock past
/// [`MAX_COORDINATE_MM`].
pub fn mesh(
    file: &MeshFile,
    choice: &MeshChoice,
    source: Option<&SourceFile>,
    post_processor: PostProcessorRef,
    display_units: Units,
) -> Result<Project, JobError> {
    let thickness_mm = round_up_mm(crate::model::mesh_extent_mm(file, choice)?);
    let blank = blank_project(&choice.name, thickness_mm, &post_processor, display_units);
    let placed = crate::model::place_mesh(&blank, file, choice, source)?;
    model_project(
        &choice.name,
        placed,
        thickness_mm,
        post_processor,
        display_units,
    )
}

/// The thickness of the stock a project started from a heightmap gets
/// ([`heightmap`]): Top and Depth together, the model's bottom, rounded
/// up to 0.01 mm.
///
/// # Errors
///
/// [`JobError::ModelSetting`] when the model's bottom is not below the
/// stock top.
pub fn heightmap_thickness_mm(choice: &HeightmapChoice) -> Result<f64, JobError> {
    let deepest_mm = choice.top_mm + choice.depth_mm;
    if !(deepest_mm.is_finite() && deepest_mm > 0.0 && deepest_mm <= MAX_COORDINATE_MM) {
        return Err(JobError::ModelSetting {
            field: "depth_mm",
            value: deepest_mm,
            expected: "a bottom below the stock top, Top and Depth together: \
                       the stock is as thick as the model's bottom is deep",
        });
    }
    Ok(round_up_mm(deepest_mm))
}

/// The project `dreamcarve init` writes for the picture of heights
/// `file`, named `choice.name`: [`mesh`] for a heightmap. The thickness
/// is Top and Depth together, rounded up to 0.01 mm, so the
/// model's lowest point is at the stock's bottom.
///
/// # Errors
///
/// What [`crate::model::place_heightmap`] fails with;
/// [`JobError::ModelSetting`] when the model's bottom is not below the stock top,
/// so there is no thickness to take; and [`JobError::StockTooLarge`].
pub fn heightmap(
    file: &HeightsFile,
    choice: &HeightmapChoice,
    source: Option<&SourceFile>,
    post_processor: PostProcessorRef,
    display_units: Units,
) -> Result<Project, JobError> {
    let thickness_mm = heightmap_thickness_mm(choice)?;
    let blank = blank_project(&choice.name, thickness_mm, &post_processor, display_units);
    let placed = crate::model::place_heightmap(&blank, file, choice, source)?;
    model_project(
        &choice.name,
        placed,
        thickness_mm,
        post_processor,
        display_units,
    )
}

/// The project *New from model…* and `dreamcarve init` make round the
/// contour heightmap `model` (contour heightmap addendum, capability
/// 180), named `name`, its Top and Depth `span`: the stock round its
/// footprint and as thick as Top and Depth together, rounded up to
/// 0.01 mm.
///
/// # Errors
///
/// What [`crate::model::place_contour_model`] fails with, and
/// [`JobError::ModelSetting`] for a bottom not below the stock top.
pub fn contour(
    name: &str,
    model: dc_project::ContourModel,
    span: crate::model::Span,
    source: Option<&crate::model::SourceFile>,
    post_processor: PostProcessorRef,
    display_units: Units,
) -> Result<Project, JobError> {
    let deepest_mm = span.top_mm + span.depth_mm;
    if !(deepest_mm.is_finite() && deepest_mm > 0.0 && deepest_mm <= MAX_COORDINATE_MM) {
        return Err(JobError::ModelSetting {
            field: "depth_mm",
            value: deepest_mm,
            expected: "a bottom below the stock top, Top and Depth together: \
                       the stock is as thick as the model's bottom is deep",
        });
    }
    let thickness_mm = round_up_mm(deepest_mm);
    let blank = blank_project(name, thickness_mm, &post_processor, display_units);
    let placed = crate::model::place_contour_model(&blank, name, source, model, span)?;
    model_project(name, placed, thickness_mm, post_processor, display_units)
}

/// A project with nothing in it and a stock `thickness_mm` thick, for a
/// model to be placed in before its stock is sized ([`model_project`]).
fn blank_project(
    name: &str,
    thickness_mm: f64,
    post_processor: &PostProcessorRef,
    display_units: Units,
) -> Project {
    let nothing = Rect::from_point(Point::new(0.0, 0.0));
    let mut project = default_project(
        name,
        Vec::new(),
        Vec::new(),
        nothing,
        post_processor.clone(),
        display_units,
        false,
    );
    project.stock.thickness_mm = Some(thickness_mm);
    project
}

/// The project of `placed`, the models of one file: its instances moved
/// and the stock sized round their outlines ([`fit_stock`]), `thickness_mm`
/// thick.
fn model_project(
    name: &str,
    placed: Placed,
    thickness_mm: f64,
    post_processor: PostProcessorRef,
    display_units: Units,
) -> Result<Project, JobError> {
    // The instances are placed by identity transforms, so an outline's
    // bounds are the model's on the stock.
    let bounds = placed
        .definitions
        .iter()
        .flat_map(|definition| &definition.profiles)
        .filter_map(dc_geometry::Polyline::bounds)
        .reduce(|all, one| all.including(one.min).including(one.max))
        .ok_or(JobError::NoShapes)?;
    let mut project = default_project(
        name,
        placed.definitions,
        placed.instances,
        bounds,
        post_processor,
        display_units,
        false,
    );
    project.models = placed.models;
    project.groups = placed.group.into_iter().collect();
    project.stock.thickness_mm = Some(thickness_mm);
    let stock = &project.stock;
    if stock.width_mm > MAX_COORDINATE_MM || stock.height_mm > MAX_COORDINATE_MM {
        return Err(JobError::StockTooLarge {
            width_mm: stock.width_mm,
            height_mm: stock.height_mm,
            margin_mm: STOCK_MARGIN_MM,
            limit_mm: MAX_COORDINATE_MM,
        });
    }
    Ok(project)
}

/// The stock [`picture`] sizes round a `width_px × height_px` picture at
/// `size`, and the shift that puts the picture's bottom-left corner
/// [`STOCK_MARGIN_MM`] in from the stock's, checked as [`picture`] checks
/// it, from the pixel counts alone: no picture is encoded, so the app's
/// *New from picture* sheet can ask on every change of the size
/// (functional spec, phase 4, capability 51).
///
/// # Errors
///
/// [`JobError::PictureSize`] for a size that is not a positive length and
/// [`JobError::StockTooLarge`] when the footprint with the margin is past
/// [`MAX_COORDINATE_MM`].
pub fn picture_stock(
    width_px: u32,
    height_px: u32,
    size: PictureSize,
) -> Result<StockFit, JobError> {
    let (width_mm, height_mm) = size.footprint_mm(width_px, height_px)?;
    let fit = fit_stock(
        Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(width_mm, height_mm),
        },
        STOCK_MARGIN_MM,
    );
    if fit.width_mm > MAX_COORDINATE_MM || fit.height_mm > MAX_COORDINATE_MM {
        return Err(JobError::StockTooLarge {
            width_mm: fit.width_mm,
            height_mm: fit.height_mm,
            margin_mm: STOCK_MARGIN_MM,
            limit_mm: MAX_COORDINATE_MM,
        });
    }
    Ok(fit)
}

/// The id of the bitmap `init` writes for a picture.
const BITMAP_ID: &str = "b1";
/// The V-bit `init` writes for a picture: 60°, 1/4", as the design spec
/// names it; a common photo bit, and the user sets the one they have.
const PHOTO_V_BIT_ANGLE_DEG: f64 = 60.0;

/// The tool `t1` of a picture's project: a 60° V-bit, 6.35 mm, two
/// flutes, named "Set me" with no feeds, speed or step-down, as `init`'s
/// end mill is.
#[must_use]
pub fn photo_v_bit() -> Tool {
    Tool {
        cutter: ToolKind::VBit {
            included_angle_deg: PHOTO_V_BIT_ANGLE_DEG,
        },
        ..placeholder_tool(ToolId::new(TOOL_ID), TOOL_NAME)
    }
}

/// The Photo V-Carve `op1` of bitmap `image` with `tool`, with the values
/// of the design spec ("CLI"): no maximum depth (the user sets it; never
/// defaulted), from the stock top, grooves at 22.5° 1.1 groove widths
/// apart, raster, not inverted, sampled every 0.25 mm, a 1 mm lift
/// between grooves, safe Z 5 mm. The app's *Add ▸ Photo V-Carve* can start
/// from it too.
#[must_use]
pub fn default_photo_v_carve(image: BitmapId, tool: ToolId) -> PhotoVCarveOp {
    PhotoVCarveOp {
        twin: None,
        stop_after: None,
        id: OperationId::new(OPERATION_ID),
        name: "Photo V-Carve".into(),
        enabled: true,
        image,
        tool,
        max_depth_mm: None,
        start_depth_mm: 0.0,
        start_plane_cleared_externally: false,
        line_angle_deg: PHOTO_LINE_ANGLE_DEG,
        line_spacing_fraction: PHOTO_LINE_SPACING_FRACTION,
        strategy: PhotoStrategy::Raster,
        invert: false,
        sample_mm: PHOTO_SAMPLE_MM,
        stepover_retract_mm: PHOTO_STEPOVER_RETRACT_MM,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: SAFE_Z_MM,
        face: dc_project::Face::Top,
    }
}

/// The Photo V-Carve's line angle, degrees from X (VCarve's and
/// RasterCarve's 22.5°).
const PHOTO_LINE_ANGLE_DEG: f64 = 22.5;
/// The distance between grooves, in groove widths at full depth.
const PHOTO_LINE_SPACING_FRACTION: f64 = 1.1;
/// How often the picture is sampled along a groove, mm.
const PHOTO_SAMPLE_MM: f64 = 0.25;
/// How high the bit lifts to step to the next groove, mm.
const PHOTO_STEPOVER_RETRACT_MM: f64 = 1.0;
