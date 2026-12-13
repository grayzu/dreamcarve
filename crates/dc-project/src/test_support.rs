// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Fixture builders for tests in this crate and, with the `test-support`
//! feature, in crates that depend on it (`docs/rust-guidelines.md`, "Tests").

use crate::Depth;
use crate::ids::{
    BitmapId, DefinitionId, GroupId, InstanceId, ModelId, OperationId, TabId, ToolId,
};
use crate::migrate::CURRENT_VERSION;
use crate::model::{
    Bitmap, Board, BoreOp, Boundary, ClearanceStrategy, ClearingPass, CornerRelief, CutDirection,
    DrillCycle, DrillOp, EngraveOp, Entry, FeatureDefinition, FeatureInstance, FinishDirection,
    FinishStrategy, Group, Heights, InlayOp, MachineOrigin, MachiningOrder, MaleBoard, ModelTab,
    Operation, OriginXy, OriginZ, PhotoStrategy, PhotoVCarveOp, PlacedTab, PocketOp, ProfileOp,
    Project, Side, StartAt, Stock, SurfaceFinishOp, SurfaceOrder, SurfaceRoughOp, TabPlacement,
    TabShape, TabSpec, Tool, ToolKind, Units, VCarveOp, VCarveStrategy, WallPass,
};
use crate::model_data::{
    HeightmapModel, MeshData, MeshModel, MeshUnits, Model, ModelShape, ModelSource, PictureData,
    UpAxis,
};
use crate::post_processor::{PostProcessorRef, bundled_definition};
use crate::shape::{Corner, Measured, Shape};
use crate::side::{Face, Flip, Sides};
use base64::Engine as _;
use dc_geometry::{
    FLATTEN_TOLERANCE_DEFAULT_MM, Path, PathNode, Point, Polyline, Span, Transform, Vertex,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A reference to the bundled GRBL definition, version 1, with its
/// default settings. Pinned to version 1, not the latest, so the committed
/// fixtures stay valid when a version is added.
#[allow(
    clippy::expect_used,
    reason = "GRBL version 1 is bundled for good; a failure is a broken build"
)]
pub fn grbl_post_processor() -> PostProcessorRef {
    let mut post = bundled_definition("grbl", 1)
        .expect("GRBL version 1 is bundled")
        .default_ref();
    // As a file from before format 32 migrates: each tool's own number.
    post.tool_numbers = crate::ToolNumbering::AsNumbered;
    post
}

/// A 6.35 mm two-flute up-cut end mill with every value set.
pub fn tool_6_35_upcut() -> Tool {
    Tool {
        id: ToolId::new("t1"),
        name: "6.35 mm upcut".into(),
        vendor: None,
        product_id: None,
        number: None,
        cutter: ToolKind::EndMill,
        diameter_mm: 6.35,
        flutes: 2,
        feed_mm_min: Some(1000.0),
        plunge_mm_min: Some(300.0),
        rpm: Some(18000),
        step_down_mm: Some(2.0),
        step_over_fraction: Some(0.4),
    }
}

/// A 90°, 6.35 mm (1/4 in) V-bit, id `t2`, with every value set: its
/// cone is 3.175 mm tall.
pub fn tool_v_bit_90() -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "90° V-bit".into(),
        cutter: ToolKind::VBit {
            included_angle_deg: 90.0,
        },
        step_down_mm: None,
        ..tool_6_35_upcut()
    }
}

/// The bench's IDC Woodcraft Ultra-High Detail tapered ball nose (#445),
/// id `t2`, every value set: tip 0.762 mm (radius 0.015 in), 6.7° per
/// side, 19.05 mm of flute, a 6.35 mm cutting diameter. Its flutes end
/// below the cap, so it cuts at most 5.153 mm wide.
pub fn tool_tbn_ultra() -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "IDC Ultra-High Detail".into(),
        vendor: Some("IDC Woodcraft".into()),
        cutter: ToolKind::TaperedBallNose {
            tip_diameter_mm: Some(0.762),
            taper_angle_deg: Some(6.7),
            flute_length_mm: Some(19.05),
        },
        step_down_mm: None,
        step_over_fraction: None,
        ..tool_6_35_upcut()
    }
}

/// The bench's IDC Woodcraft Fine Detail tapered ball nose (#445), id
/// `t3`, every value set: tip 2.286 mm (radius 0.045 in), 6.7° per side,
/// 19.05 mm of flute, a 6.35 mm cutting diameter, which its cone reaches
/// 18.374 mm up, below the flute top.
pub fn tool_tbn_fine() -> Tool {
    Tool {
        id: ToolId::new("t3"),
        name: "IDC Fine Detail".into(),
        cutter: ToolKind::TaperedBallNose {
            tip_diameter_mm: Some(2.286),
            taper_angle_deg: Some(6.7),
            flute_length_mm: Some(19.05),
        },
        ..tool_tbn_ultra()
    }
}

/// The sample project with [`tool_tbn_ultra`] (`t2`) and a V-Carve of
/// `i1` that uses it, [`sample_v_carve`] (format 28). Matches the
/// committed fixture `tests/fixtures/dcv/v28/tapered.dcv`, which validation accepts
/// (27c, #679).
pub fn tapered_project() -> Project {
    let mut project = sample_project();
    project.tools.push(tool_tbn_ultra());
    project.operations.push(Operation::VCarve(sample_v_carve()));
    project
}

/// A valid project with no validation problems: 100 × 100 × 6 mm stock, one
/// 50 × 30 mm rectangle placed at (10, 10), one tool, and one outside climb
/// profile through the stock with a request for four tabs, none placed
/// yet, and no bitmap. Matches the committed fixture
/// `tests/fixtures/dcv/v33/sample.dcv`.
pub fn sample_project() -> Project {
    let rect = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Rectangle".into(),
        shape: None,
        profiles: vec![Polyline::rect(Point { x: 0.0, y: 0.0 }, 50.0, 30.0)],
        model: None,
    };
    Project {
        version: CURRENT_VERSION,
        name: "Sample".into(),
        display_units: Units::Mm,
        flatten_tolerance_mm: FLATTEN_TOLERANCE_DEFAULT_MM,
        arc_fit_tolerance_mm: Some(0.01),
        stock: Stock {
            width_mm: 100.0,
            height_mm: 100.0,
            thickness_mm: Some(6.0),
            sides: crate::Sides::One,
        },
        origin: MachineOrigin {
            xy: OriginXy::BottomLeft,
            z: OriginZ::StockTop,
        },
        heights: Heights::unset(),
        definitions: BTreeMap::from([(rect.id.clone(), rect)]),
        instances: vec![FeatureInstance {
            id: InstanceId::new("i1"),
            definition: DefinitionId::new("d1"),
            transform: Transform::translate(10.0, 10.0),
            name: "Rectangle 1".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(6.0),
            z_bottom_mm: Some(0.0),
        }],
        bitmaps: Vec::new(),
        models: Vec::new(),
        tools: vec![tool_6_35_upcut()],
        operations: vec![Operation::Profile(ProfileOp {
            twin: None,
            stop_after: None,
            id: OperationId::new("o1"),
            name: "Cut out".into(),
            enabled: true,
            targets: vec![InstanceId::new("i1")],
            tool: ToolId::new("t1"),
            side: Side::Outside,
            depth: Some(Depth::Mm(6.0)),
            step_down_mm: None,
            depth_passes: crate::DepthPasses::FullStepsFirst,
            direction: CutDirection::Climb,
            through_cut_allowance_mm: 0.0,
            safe_z_mm: 5.0,
            tabs: Some(TabSpec {
                placement: TabPlacement::Count { count: 4 },
                width_mm: 6.0,
                height_mm: 2.0,
                shape: TabShape::Rect,
                // As every older fixture migrates (#109); the rectangle
                // has no hole, so either value cuts the same.
                on_holes: true,
                // As every older fixture migrates (#285).
                avoid_corners: false,
            }),
            machining_order: MachiningOrder::FullDepthFirst,
            entry: Entry::Plunge,
            lead: None,
            corner_relief: CornerRelief::None,
            last_pass: None,
            start: StartAt::Auto,
            face: crate::Face::Top,
            alternate_direction: false,
        })],
        // No placed tabs: the Profile's tab request is placed by `dc-cam`
        // (#105), so the sample is a project as a format 10 file migrates.
        tabs: Vec::new(),
        groups: Vec::new(),
        post_processor: grbl_post_processor(),
        model_tabs: Vec::new(),
    }
}

/// `text`, a file `save` wrote at format 33, as `save` writes it now:
/// what the step from 33 to 34 makes of it, as text. Its version line
/// changes; twins, depths from the stock and contour heightmaps add
/// nothing a file of 33 holds (`docs/specs/phase-7/twins-and-through-design.md`
/// and `contour-heightmap-design.md`, "Format 34"); and each Profile
/// gains `"alternate_direction": false` after its `direction`, each
/// V-Carve `"surface_models": []` after its
/// `start_plane_cleared_externally`, and each Inlay `"surface": null`
/// after its `safe_z_mm` (both-ways and carved-inlay design addendum,
/// "Data model"), at the operation's own indent. Work zero at the
/// stock's centre and a text's alignment are written `"center"` where
/// the file says `"centre"` (US spelling, 2026-12-12). A file of any
/// other version is returned as it is but for that spelling.
#[must_use]
pub fn at_current_version(text: &str) -> String {
    let text = text
        .replace("\"xy\": \"centre\"", "\"xy\": \"center\"")
        .replace("\"align\": \"centre\"", "\"align\": \"center\"");
    if !text.contains("\"version\": 33,") {
        return text;
    }
    let text = text.replacen(
        "\"version\": 33,",
        &format!("\"version\": {CURRENT_VERSION},"),
        1,
    );
    // The `kind` last seen at each indent: an operation's tag is its
    // first key, so it names the object the following keys at that
    // indent belong to.
    let mut kinds: BTreeMap<usize, String> = BTreeMap::new();
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        let trimmed = body.trim_start();
        let indent = body.len() - trimmed.len();
        if let Some(kind) = trimmed.strip_prefix("\"kind\": \"")
            && let Some(end) = kind.find('"')
        {
            kinds.insert(indent, kind[..end].to_owned());
        }
        let added = match kinds.get(&indent).map(String::as_str) {
            Some("profile") if trimmed.starts_with("\"direction\": ") => {
                Some("\"alternate_direction\": false")
            }
            Some("v_carve") if trimmed.starts_with("\"start_plane_cleared_externally\": ") => {
                Some("\"surface_models\": []")
            }
            Some("inlay") if trimmed.starts_with("\"safe_z_mm\": ") => Some("\"surface\": null"),
            _ => None,
        };
        let Some(added) = added else {
            out.push_str(line);
            continue;
        };
        let pad = &body[..indent];
        let newline = if line.ends_with('\n') { "\n" } else { "" };
        if let Some(anchor) = body.strip_suffix(',') {
            out.push_str(&format!("{anchor},\n{pad}{added},{newline}"));
        } else {
            out.push_str(&format!("{body},\n{pad}{added}{newline}"));
        }
    }
    out
}

/// A 6 × 2 mm rect tab `id` on the sample rectangle's outline, its centre
/// at (`x_mm`, `y_mm`) in definition space (#105), placed by hand: it
/// does not hold a slug (#302).
pub fn sample_tab(id: &str, x_mm: f64, y_mm: f64) -> PlacedTab {
    PlacedTab {
        id: TabId::new(id),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm,
        y_mm,
        width_mm: 6.0,
        height_mm: 2.0,
        shape: TabShape::Rect,
        holds_slug: Some(false),
        face: crate::Face::Top,
    }
}

/// The sample project's Profile operation, to edit. The sample has
/// exactly one operation, and it is a Profile.
#[allow(
    clippy::panic,
    reason = "the sample project is built above with a Profile first"
)]
pub fn profile_mut(project: &mut Project) -> &mut ProfileOp {
    match project.operations.first_mut() {
        Some(Operation::Profile(op)) => op,
        _ => panic!("the sample project starts with a Profile operation"),
    }
}

/// A valid 3 mm deep offset Pocket of the sample rectangle with the sample
/// tool, id `o2`, every phase 2 field at its `init` value.
pub fn sample_pocket() -> PocketOp {
    PocketOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o2"),
        name: "Pocket".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        strategy: ClearanceStrategy::Offset,
        wall_pass: WallPass::Last,
        depth: Some(Depth::Mm(3.0)),
        step_down_mm: None,
        depth_passes: crate::DepthPasses::FullStepsFirst,
        step_over_fraction: None,
        direction: CutDirection::Climb,
        stock_to_leave_mm: 0.0,
        rest_of: None,
        entry: Entry::Plunge,
        corner_relief: CornerRelief::None,
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
    }
}

/// A valid simple Drill of the sample rectangle with the sample tool, id
/// `o3`, 3 mm deep, retracting 1 mm above the hole.
pub fn sample_drill() -> DrillOp {
    DrillOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o3"),
        name: "Drill".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        cycle: DrillCycle::Simple,
        dwell_s: 0.0,
        depth: Some(Depth::Mm(3.0)),
        retract_mm: 1.0,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        allow_tool_wider_than_hole: false,
        face: crate::Face::Top,
    }
}

/// A valid Bore of the sample rectangle with the sample tool, id `o5`,
/// 3 mm deep, climb, at the tool's step-down per turn (format 18).
pub fn sample_bore() -> BoreOp {
    BoreOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o5"),
        name: "Bore".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        depth: Some(Depth::Mm(3.0)),
        pitch_mm: None,
        direction: CutDirection::Climb,
        stock_to_leave_mm: 0.0,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
    }
}

/// A valid 1 mm deep Engrave of the sample rectangle with the sample tool,
/// id `o4`.
pub fn sample_engrave() -> EngraveOp {
    EngraveOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o4"),
        name: "Engrave".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        depth: Some(Depth::Mm(1.0)),
        step_down_mm: None,
        depth_passes: crate::DepthPasses::FullStepsFirst,
        alternate_direction: false,
        enter: crate::PathPoint::Auto,
        leave: crate::PathPoint::Auto,
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
    }
}

/// A valid medial V-Carve of the sample rectangle with
/// [`tool_v_bit_90`] (`t2`, which the caller adds to the project), id
/// `o6`: no flat depth, no clearing, from the stock top (format 20).
pub fn sample_v_carve() -> VCarveOp {
    VCarveOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o6"),
        name: "V-Carve".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t2"),
        strategy: VCarveStrategy::Medial,
        clearing: Vec::new(),
        depth_passes: crate::DepthPasses::FullStepsFirst,
        flat_depth_mm: None,
        start_depth_mm: 0.0,
        start_plane_cleared_externally: false,
        step_over_fraction: None,
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
        surface_models: Vec::new(),
    }
}

/// `bytes`, the samples of a `width_px` × `height_px` picture top row
/// first, as the text a [`Bitmap`] stores in `png_base64` (format 27): a
/// PNG of colour type `colour` at `depth` bits a sample, in base64 with
/// the standard alphabet and padding. `bytes` must hold what that colour
/// type takes, three bytes a pixel for RGB.
#[allow(
    clippy::expect_used,
    reason = "a fixture builder: a size that does not match its samples is a broken test"
)]
pub fn png_base64(
    width_px: u32,
    height_px: u32,
    colour: png::ColorType,
    depth: png::BitDepth,
    bytes: &[u8],
) -> String {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width_px, height_px);
    encoder.set_color(colour);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().expect("the PNG header is written");
    writer
        .write_image_data(bytes)
        .expect("the samples fit the picture");
    writer.finish().expect("the PNG is finished");
    base64::engine::general_purpose::STANDARD.encode(png)
}

/// `bytes`, 8-bit gray samples top row first, as a [`Bitmap`]'s
/// `png_base64`: the one form a project stores ([`png_base64`]).
pub fn gray_png_base64(width_px: u32, height_px: u32, bytes: &[u8]) -> String {
    png_base64(
        width_px,
        height_px,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        bytes,
    )
}

/// The samples of [`sample_bitmap`], top row first: 4 × 2 pixels, a ramp
/// from black at the left to white at the right, the bottom row a step
/// darker so the rows differ.
pub const SAMPLE_BITMAP_BYTES: [u8; 8] = [0, 85, 170, 255, 0, 64, 128, 192];

/// A valid bitmap, id `b1` (format 27): the 4 × 2 pixel ramp
/// [`SAMPLE_BITMAP_BYTES`], placed with its bottom-left corner at (15,
/// 15), inside the sample rectangle, and 40 × 20 mm, so a pixel is 10 mm square
/// and the picture's aspect is its pixels'.
pub fn sample_bitmap() -> Bitmap {
    Bitmap {
        id: BitmapId::new("b1"),
        name: "ramp".into(),
        width_px: 4,
        height_px: 2,
        x_mm: 15.0,
        y_mm: 15.0,
        width_mm: 40.0,
        height_mm: 20.0,
        visible: true,
        locked: false,
        opacity_fraction: 1.0,
        png_base64: gray_png_base64(4, 2, &SAMPLE_BITMAP_BYTES),
    }
}

/// Acceptance 59's picture (#646), 64 × 32 pixels top row first: black
/// at its left edge to white at its right, column `c` at
/// `round(255 · c / 63)`, with a pure white 8 × 8 block at columns 8 to
/// 15, rows 12 to 19, and a pure black one at columns 48 to 55, rows 12
/// to 19, so neither block's depth is the gradient's. The same picture as `tests/fixtures/photo/gradient.png` (#645),
/// built in code so the generator's tests need no file.
#[must_use]
pub fn gradient_bytes() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(64 * 32);
    for row in 0..32_u16 {
        for col in 0..64_u16 {
            let in_rows = (12..20).contains(&row);
            let ramp = (col * 255 * 2 + 63) / 126;
            let g = if in_rows && (8..16).contains(&col) {
                255
            } else if in_rows && (48..56).contains(&col) {
                0
            } else {
                ramp
            };
            // 255 · c / 63, rounded, is at most 255.
            bytes.push(u8::try_from(g).unwrap_or(u8::MAX));
        }
    }
    bytes
}

/// [`gradient_bytes`] as bitmap `b1`, `width_mm` wide (and half that
/// high) with its bottom-left corner at (`x_mm`, `y_mm`).
#[must_use]
pub fn gradient_bitmap(x_mm: f64, y_mm: f64, width_mm: f64) -> Bitmap {
    Bitmap {
        id: BitmapId::new("b1"),
        name: "gradient".into(),
        width_px: 64,
        height_px: 32,
        x_mm,
        y_mm,
        width_mm,
        height_mm: width_mm / 2.0,
        visible: true,
        locked: false,
        opacity_fraction: 1.0,
        png_base64: gray_png_base64(64, 32, &gradient_bytes()),
    }
}

/// A valid Photo V-Carve of [`sample_bitmap`] (`b1`) with
/// [`tool_v_bit_90`] (`t2`), both of which the caller adds to the
/// project; id `o8` (format 27): 1.5 mm deep at most, within the bit's
/// 3.175 mm cone, from the stock top, with the values `init` writes
/// (22.5° lines 1.1 groove widths apart, sampled every 0.25 mm).
pub fn sample_photo_v_carve() -> PhotoVCarveOp {
    PhotoVCarveOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o8"),
        name: "Photo V-Carve".into(),
        enabled: true,
        image: BitmapId::new("b1"),
        tool: ToolId::new("t2"),
        max_depth_mm: Some(1.5),
        start_depth_mm: 0.0,
        start_plane_cleared_externally: false,
        line_angle_deg: 22.5,
        line_spacing_fraction: 1.1,
        strategy: PhotoStrategy::Raster,
        invert: false,
        sample_mm: 0.25,
        stepover_retract_mm: 1.0,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
    }
}

/// The sample project with the 90° V-bit `t2`, [`sample_bitmap`] and
/// [`sample_photo_v_carve`] after its Profile: a valid project with no
/// validation problems (format 27). Matches the committed fixture
/// `tests/fixtures/dcv/v27/photo.dcv`, but for the bytes of the PNG, which
/// a release of the encoder may change; the pixels are the same.
pub fn photo_project() -> Project {
    let mut project = sample_project();
    project.tools.push(tool_v_bit_90());
    project.bitmaps.push(sample_bitmap());
    project
        .operations
        .push(Operation::PhotoVCarve(sample_photo_v_carve()));
    project
}

/// An ellipse `width_mm` × `height_mm` as 0.5.0-alpha.1 to 0.6.0-alpha.1
/// drew it, which the format 29 to 32 drawing fixtures hold: straight
/// chords between points of the curve, as many, a multiple of four, as
/// keep each within `tolerance_mm` of it, from the +X point. An ellipse
/// is arcs now (after the maintainer's report of 2026-11-30), and a file
/// that has these chords still matches its sizes
/// ([`Shape::outline_matches`]).
pub fn ellipse_chords(width_mm: f64, height_mm: f64, tolerance_mm: f64) -> Polyline {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let (a, b) = (width_mm / 2.0, height_mm / 2.0);
    let fraction = tolerance_mm / a.max(b);
    let segments = if fraction > 0.0 && fraction < 1.0 {
        (TAU / (2.0 * (1.0 - fraction).acos()))
            .ceil()
            .clamp(16.0, 16_384.0)
    } else {
        16.0
    };
    let per_quadrant = (segments / 4.0).ceil();
    let quadrant: Vec<(f64, f64)> = (0..16_384)
        .map(f64::from)
        .take_while(|k| *k < per_quadrant)
        .map(|k| {
            let angle = FRAC_PI_2 * k / per_quadrant;
            (a * angle.cos(), b * angle.sin())
        })
        .collect();
    let mut vertices = Vec::new();
    vertices.extend(quadrant.iter().map(|&(x, y)| Vertex::line(x, y)));
    vertices.push(Vertex::line(0.0, b));
    vertices.extend(
        quadrant
            .iter()
            .skip(1)
            .rev()
            .map(|&(x, y)| Vertex::line(-x, y)),
    );
    vertices.extend(quadrant.iter().map(|&(x, y)| Vertex::line(-x, -y)));
    vertices.push(Vertex::line(0.0, -b));
    vertices.extend(
        quadrant
            .iter()
            .skip(1)
            .rev()
            .map(|&(x, y)| Vertex::line(x, -y)),
    );
    Polyline::new(vertices, true)
}

/// The sample project with what drawing in the app saves (format 29),
/// valid and with nothing for validation to say. A definition of every
/// kind of shape but text, each with the outline its sizes give
/// ([`Shape::outline`]), none overlapping another; the ellipse's is the
/// straight chords the build that wrote the fixtures drew
/// ([`ellipse_chords`]), which its arcs now match:
///
/// | Definition | Shape | Instance |
/// | --- | --- | --- |
/// | `d2` | Rectangle 60 × 30, square corners | `i2` at (50, 60), in group `g1` |
/// | `d3` | Circle, diameter 20 | `i3` at (15, 88), in `g1` |
/// | `d4` | a closed path with a curve and an arc | `i4` at (30, 90), construction geometry |
/// | `d5` | Rectangle 60 × 30, corners rounded 5 | `i5` at (40, 130) |
/// | `d6` | Rectangle 60 × 30, corners chamfered 5 | `i6` at (110, 130) |
/// | `d7` | Ellipse 40 × 20 | `i7` at (40, 170) |
/// | `d8` | Polygon, 6 sides, 10 to the flats | `i8` at (90, 170) |
/// | `d9` | Slot, length 40, width 12 | `i9` at (150, 175), turned 30° |
/// | `d10` | Gear, 24 teeth on 40, bore 6 | `i10` at (40, 220) |
///
/// Besides them: the groups `g1`, selected together, and `g2`, empty
/// and selected one at a time; and
/// [`sample_bitmap`] at 40 % opacity.
pub fn drawing_project() -> Project {
    let mut project = sample_project();
    project.name = "Drawing".into();
    let path = Path::new(
        vec![
            PathNode {
                x: 0.0,
                y: 0.0,
                span: Span::Cubic {
                    handle_out: Point::new(10.0, 12.0),
                    handle_in: Point::new(30.0, 12.0),
                },
                smooth: true,
            },
            PathNode::line(40.0, 0.0),
            PathNode {
                x: 40.0,
                y: -10.0,
                span: Span::Arc { bulge: -0.25 },
                smooth: false,
            },
            PathNode::line(0.0, -10.0),
        ],
        true,
    );
    let rectangle = |corner: Corner| Shape::Rectangle {
        width_mm: 60.0,
        height_mm: 30.0,
        corner,
    };
    let gear = dc_geometry::shapes::gear::Gear::with_defaults(20.0);
    let at = Transform::translate;
    // (definition, instance, name, shape, placement, group, construction)
    let drawn = [
        (
            "d2",
            "i2",
            "Rectangle 1",
            rectangle(Corner::Square),
            at(50.0, 60.0),
            Some("g1"),
            false,
        ),
        (
            "d3",
            "i3",
            "Circle 1",
            Shape::Circle { diameter_mm: 20.0 },
            at(15.0, 88.0),
            Some("g1"),
            false,
        ),
        (
            "d4",
            "i4",
            "Line 1",
            Shape::Path { paths: vec![path] },
            at(30.0, 90.0),
            None,
            true,
        ),
        (
            "d5",
            "i5",
            "Rectangle 2",
            rectangle(Corner::Rounded { radius_mm: 5.0 }),
            at(40.0, 130.0),
            None,
            false,
        ),
        (
            "d6",
            "i6",
            "Rectangle 3",
            rectangle(Corner::Chamfered { distance_mm: 5.0 }),
            at(110.0, 130.0),
            None,
            false,
        ),
        (
            "d7",
            "i7",
            "Ellipse 1",
            Shape::Ellipse {
                width_mm: 40.0,
                height_mm: 20.0,
            },
            at(40.0, 170.0),
            None,
            false,
        ),
        (
            "d8",
            "i8",
            "Hexagon 1",
            Shape::Polygon {
                sides: 6,
                radius_mm: 10.0,
                measured: Measured::Flats,
            },
            at(90.0, 170.0),
            None,
            false,
        ),
        (
            "d9",
            "i9",
            "Slot 1",
            Shape::Slot {
                length_mm: 40.0,
                width_mm: 12.0,
            },
            Transform::rotate(std::f64::consts::FRAC_PI_6).then(at(150.0, 175.0)),
            None,
            false,
        ),
        (
            "d10",
            "i10",
            "Gear 1",
            Shape::Gear {
                teeth: gear.teeth,
                outside_diameter_mm: 40.0,
                pressure_angle_deg: gear.pressure_angle_deg,
                flanks: gear.flanks,
                whole_depth_mm: gear.whole_depth_mm,
                root: gear.root,
                root_fillet_mm: gear.root_fillet_mm,
                crest: gear.crest,
                crest_radius_mm: gear.crest_radius_mm,
                bore_diameter_mm: Some(6.0),
            },
            at(40.0, 220.0),
            None,
            false,
        ),
    ];
    for (definition, instance, name, shape, transform, group, construction) in drawn {
        // Every kind here has an outline, and these sizes give one; an
        // empty outline would fail the tests that load the fixture.
        let profiles = match shape {
            Shape::Ellipse {
                width_mm,
                height_mm,
            } => vec![ellipse_chords(
                width_mm,
                height_mm,
                project.flatten_tolerance_mm,
            )],
            _ => shape
                .outline(project.flatten_tolerance_mm)
                .and_then(Result::ok)
                .unwrap_or_default(),
        };
        let id = DefinitionId::new(definition);
        project.definitions.insert(
            id.clone(),
            FeatureDefinition {
                id: id.clone(),
                name: name.into(),
                shape: Some(shape),
                profiles,
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: InstanceId::new(instance),
            definition: id,
            transform,
            name: name.into(),
            visible: true,
            locked: false,
            construction,
            group: group.map(GroupId::new),
            z_top_mm: None,
            z_bottom_mm: None,
        });
    }
    project.groups = vec![
        Group {
            id: GroupId::new("g1"),
            name: "Holes".into(),
            together: true,
        },
        Group {
            id: GroupId::new("g2"),
            name: "Later".into(),
            together: false,
        },
    ];
    project.bitmaps.push(Bitmap {
        opacity_fraction: 0.4,
        ..sample_bitmap()
    });
    project
}

/// A valid Inlay of the sample rectangle with [`tool_v_bit_90`] (`t2`,
/// which the caller adds to the project), id `o7` (format 22):
/// Corbin's superficial-inlay values, `depth_mm` 2.5, `glue_gap_mm` 0.25,
/// `plug_depth_mm` 1.5, and a 6 mm `margin_mm`, no clearing, its male
/// board unset (#498), so only the female is cut. The female engages the
/// bit 2.5 mm, within its 3.175 mm cone; the male of the same values
/// engages it 3.75 mm (security review H4).
pub fn sample_inlay() -> InlayOp {
    InlayOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o7"),
        name: "Inlay".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t2"),
        male_board: MaleBoard::default(),
        depth_mm: Some(2.5),
        glue_gap_mm: Some(0.25),
        plug_depth_mm: Some(1.5),
        margin_mm: Some(6.0),
        outline_rounding_mm: None,
        boundary: Vec::new(),
        clearing: Vec::new(),
        depth_passes: crate::DepthPasses::FullStepsFirst,
        step_over_fraction: None,
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        cut_out: None,
        face: crate::Face::Top,
        surface: None,
    }
}

/// The ridge between neighbouring cells of [`line_art_project`], mm,
/// left to right: 0.2, 0.5 and 1.
pub const LINE_ART_RIDGES_MM: [f64; 3] = [0.2, 0.5, 1.0];

/// A thin wedge of material `length_mm` long, `half_deg` either side of
/// its axis, standing out of a wall at `base` toward `heading_deg`: the
/// end of a drawn line that stops inside a region. Its foot's two points
/// and its tip, as `[left, tip, right]` seen looking along the heading.
fn wedge(base: (f64, f64), heading_deg: f64, length_mm: f64, half_deg: f64) -> [(f64, f64); 3] {
    let (sin, cos) = heading_deg.to_radians().sin_cos();
    let half_mm = length_mm * half_deg.to_radians().tan();
    let (ax, ay) = (-sin * half_mm, cos * half_mm);
    [
        (base.0 + ax, base.1 + ay),
        (base.0 + cos * length_mm, base.1 + sin * length_mm),
        (base.0 - ax, base.1 - ay),
    ]
}

/// A closed polyline through `points`, straight edges.
fn closed(points: &[(f64, f64)]) -> Polyline {
    Polyline::new(
        points
            .iter()
            .map(|&(x, y)| dc_geometry::Vertex::line(x, y))
            .collect(),
        true,
    )
}

/// A synthetic line-art design (#463), as a drawing traced to regions
/// gives one: four 12 mm cells in a row, A to D, the ridges between them
/// [`LINE_ART_RIDGES_MM`] wide, under a 48 × 20 mm region E 0.5 mm above
/// them. A and E have dangling line ends (thin wedges of material, up to a
/// few medial steps long, standing into the region from its outline); B
/// holds a 4 mm island with a 2 mm region in it, C a diamond island with a
/// line end of its own, D an island with two small regions in it. Placed
/// at (8, 8) as instance `i1` on 64 × 50 × 12 mm stock, with a 60° 6.35 mm
/// V-bit `t1` (floor step-over 0.1) and a 3.175 mm end mill `t2`; no
/// operations. Before #463 every carve of it stopped at E's line ends.
pub fn line_art_project() -> Project {
    let [r0, r1, r2] = LINE_ART_RIDGES_MM;
    let (b0, c0, d0) = (12.0 + r0, 24.0 + r1, 36.0 + r2);
    // A: a line end down from its top edge, tilted, and one in from its
    // right edge.
    let top = wedge((5.0, 12.0), -73.0, 0.375, 6.0);
    let right = wedge((12.0, 6.0), 197.0, 0.6, 11.0);
    let a = closed(&[
        (0.0, 0.0),
        (12.0, 0.0),
        right[0],
        right[1],
        right[2],
        (12.0, 12.0),
        top[0],
        top[1],
        top[2],
        (0.0, 12.0),
    ]);
    // E: two short line ends down from its top edge, each half a medial
    // step long (E's step is 20 / 160 mm), one straight, one slanted.
    let slanted = wedge((36.0, 32.5), -60.0, 0.0625, 20.0);
    let straight = wedge((12.0, 32.5), -90.0, 0.0625, 20.0);
    let e = closed(&[
        (0.0, 12.5),
        (48.0, 12.5),
        (48.0, 32.5),
        slanted[0],
        slanted[1],
        slanted[2],
        straight[0],
        straight[1],
        straight[2],
        (0.0, 32.5),
    ]);
    let rect =
        |x0: f64, y0: f64, x1: f64, y1: f64| closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    // C's island: a diamond with a line end out of its right corner.
    let out = wedge((32.0, 6.0), 17.0, 0.5, 6.0);
    let island = closed(&[
        (30.0, 3.0),
        out[2],
        out[1],
        out[0],
        (30.0, 9.0),
        (28.0, 6.0),
    ]);
    let design = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Line art".into(),
        shape: None,
        profiles: vec![
            a,
            rect(b0, 0.0, 24.0, 12.0),
            rect(16.0, 4.0, 20.0, 8.0),
            rect(17.0, 5.0, 19.0, 7.0),
            rect(c0, 0.0, 36.0, 12.0),
            island,
            rect(d0, 0.0, 48.0, 12.0),
            rect(39.0, 2.0, 46.0, 10.0),
            rect(40.0, 3.0, 41.0, 4.0),
            closed(&[(42.0, 7.0), (44.0, 7.0), (43.0, 8.5)]),
            e,
        ],
        model: None,
    };
    let mut project = sample_project();
    project.name = "Line art".into();
    project.stock = Stock {
        width_mm: 64.0,
        height_mm: 50.0,
        thickness_mm: Some(12.0),
        sides: crate::Sides::One,
    };
    project.definitions = BTreeMap::from([(design.id.clone(), design)]);
    project.instances = vec![FeatureInstance {
        id: InstanceId::new("i1"),
        definition: DefinitionId::new("d1"),
        transform: Transform::translate(8.0, 8.0),
        name: "Line art".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    }];
    project.tools = vec![
        Tool {
            id: ToolId::new("t1"),
            name: "60° V-bit".into(),
            cutter: ToolKind::VBit {
                included_angle_deg: 60.0,
            },
            step_down_mm: None,
            step_over_fraction: Some(0.1),
            ..tool_6_35_upcut()
        },
        Tool {
            id: ToolId::new("t2"),
            name: "3.175 mm end mill".into(),
            diameter_mm: 3.175,
            ..tool_6_35_upcut()
        },
    ];
    project.operations = Vec::new();
    project
}

/// An Inlay `o1` of [`line_art_project`]'s design, as the maintainer's
/// line-art inlay (#463): `depth_mm` 4, `glue_gap_mm` 1, `plug_depth_mm`
/// 2, a 6 mm margin, the V-bit's floor at step-over 0.1, and a clearing
/// pass with the end mill, offset, climb, ramping in at 15°. For the tests
/// of one board (#498): `Board::Male` measures its male board, the
/// stock's size and 12 mm thick; `Board::Female` leaves it unset, so only
/// the female is cut.
pub fn line_art_inlay(side: Board) -> InlayOp {
    InlayOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o1"),
        name: "Line art".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        male_board: match side {
            Board::Female => MaleBoard::default(),
            Board::Male => MaleBoard {
                width_mm: None,
                height_mm: None,
                thickness_mm: Some(12.0),
            },
        },
        depth_mm: Some(4.0),
        glue_gap_mm: Some(1.0),
        plug_depth_mm: Some(2.0),
        margin_mm: Some(6.0),
        outline_rounding_mm: None,
        boundary: Vec::new(),
        clearing: vec![ClearingPass {
            tool: ToolId::new("t2"),
            strategy: ClearanceStrategy::Offset,
            direction: CutDirection::Climb,
            entry: Entry::Ramp { angle_deg: 15.0 },
        }],
        depth_passes: crate::DepthPasses::FullStepsFirst,
        step_over_fraction: Some(0.1),
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 10.0,
        cut_out: None,
        face: crate::Face::Top,
        surface: None,
    }
}

/// A closed blob of `vertices` straight edges round `centre`, its radius
/// `radius_mm · (1 + wobble · sin(lobes · θ))` at angle `θ`: a curved
/// outline flattened to chords, as a traced drawing gives one.
fn blob(centre: (f64, f64), radius_mm: f64, wobble: f64, lobes: f64, vertices: u32) -> Polyline {
    let points: Vec<(f64, f64)> = (0..vertices)
        .map(|i| {
            let angle = f64::from(i) / f64::from(vertices) * std::f64::consts::TAU;
            let r = radius_mm * (1.0 + wobble * (lobes * angle).sin());
            (centre.0 + r * angle.cos(), centre.1 + r * angle.sin())
        })
        .collect();
    closed(&points)
}

/// A synthetic design of four curved shapes apart (#466): a six-lobed
/// blob 22 mm across and three small ones round it, 8 to 18 mm off it,
/// each outline 120 chords. Placed at (25, 25) as instance `i1` on 100 ×
/// 100 × 12 mm stock, with [`line_art_project`]'s tools: a 60° 6.35 mm
/// V-bit `t1` (floor step-over 0.1) and a 3.175 mm end mill `t2`; no
/// operations.
pub fn blobs_project() -> Project {
    let mut project = line_art_project();
    project.name = "Blobs".into();
    project.stock = Stock {
        width_mm: 100.0,
        height_mm: 100.0,
        thickness_mm: Some(12.0),
        sides: crate::Sides::One,
    };
    let design = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Blobs".into(),
        shape: None,
        profiles: vec![
            blob((32.0, 25.0), 11.0, 0.05, 6.0, 120),
            blob((12.0, 37.0), 4.5, 0.2, 2.0, 120),
            blob((6.0, 11.0), 4.0, 0.1, 2.0, 120),
            blob((45.0, 5.0), 4.0, 0.07, 4.0, 120),
        ],
        model: None,
    };
    project.definitions = BTreeMap::from([(design.id.clone(), design)]);
    if let Some(instance) = project.instances.first_mut() {
        instance.name = "Blobs".into();
        instance.transform = Transform::translate(25.0, 25.0);
    }
    project
}

/// The male Inlay `o1` of [`blobs_project`]'s design (#466): as
/// [`line_art_inlay`] (`depth_mm` 4, `glue_gap_mm` 1, `plug_depth_mm` 2,
/// the end mill's clearing pass ramping in at 15°), with a 16 mm margin
/// whose outline is rounded by 25 mm, so the band closes over the gaps
/// between the shapes.
pub fn blobs_male_inlay() -> InlayOp {
    InlayOp {
        name: "Blobs".into(),
        margin_mm: Some(16.0),
        outline_rounding_mm: Some(25.0),
        ..line_art_inlay(Board::Male)
    }
}

/// A plain medial V-Carve `o2` of [`line_art_project`]'s design with its
/// V-bit: a 1.5 mm flat depth at step-over 0.1, no clearing.
pub fn line_art_v_carve() -> VCarveOp {
    VCarveOp {
        id: OperationId::new("o2"),
        name: "Line art".into(),
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        flat_depth_mm: Some(1.5),
        step_over_fraction: Some(0.1),
        ..sample_v_carve()
    }
}

/// A 3.175 mm (1/8 in) ball nose, id `t2`, with every value set: its
/// ball's radius is 1.5875 mm.
pub fn tool_ball_3_175() -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "3.175 mm ball nose".into(),
        cutter: ToolKind::BallNose,
        diameter_mm: 3.175,
        step_down_mm: Some(1.0),
        step_over_fraction: Some(0.1),
        ..tool_6_35_upcut()
    }
}

/// A closed box from (0, 0, 0) to (`x`, `y`, `z`) as a mesh file holds
/// one: 8 positions and 12 triangles, wound counter-clockwise seen from
/// outside. After PureCutCNC's `makeBoxMesh` (`modelOrientation.test.ts`),
/// whose faces are wound for its Y-negated frame; these are wound for a
/// right-handed one.
pub fn box_buffers(x: f32, y: f32, z: f32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let positions = vec![
        [0.0, 0.0, 0.0],
        [x, 0.0, 0.0],
        [x, y, 0.0],
        [0.0, y, 0.0],
        [0.0, 0.0, z],
        [x, 0.0, z],
        [x, y, z],
        [0.0, y, z],
    ];
    let triangles = vec![
        // Bottom, seen from below.
        [0, 2, 1],
        [0, 3, 2],
        // Top.
        [4, 5, 6],
        [4, 6, 7],
        // Front (−Y), right (+X), back (+Y), left (−X).
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    (positions, triangles)
}

/// A mesh model, id `m1`, of [`box_buffers`]`(x, y, z)`: millimetres, Z
/// up, not flipped and not turned, with no source.
pub fn box_model(x: f32, y: f32, z: f32) -> Model {
    let (positions, triangles) = box_buffers(x, y, z);
    Model {
        id: ModelId::new("m1"),
        name: "Block".into(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, &triangles)),
        }),
        seen_from: crate::Face::Top,
    }
}

/// `samples`, the 16-bit gray samples of a `width_px` × `height_px`
/// picture top row first, as the text a heightmap model stores
/// ([`PictureData`]; format 33).
pub fn gray16_png_base64(width_px: u32, height_px: u32, samples: &[u16]) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_be_bytes()).collect();
    png_base64(
        width_px,
        height_px,
        png::ColorType::Grayscale,
        png::BitDepth::Sixteen,
        &bytes,
    )
}

/// A heightmap model, id `m2`, of the picture `png_base64` over a
/// footprint `width_mm` × `height_mm`: white high, linear, not smoothed,
/// with no source.
pub fn heightmap_model(png_base64: String, width_mm: f64, height_mm: f64) -> Model {
    Model {
        id: ModelId::new("m2"),
        name: "Terrain".into(),
        source: None,
        shape: ModelShape::Heightmap(HeightmapModel {
            width_mm,
            height_mm,
            white_is_high: true,
            gamma: 1.0,
            smoothing_px: 0.0,
            value_range: None,
            picture: Arc::new(PictureData::new(png_base64)),
        }),
        seen_from: crate::Face::Top,
    }
}

/// The samples of [`RELIEF_PICTURE_PNG_BASE64`], top row first: a 4 × 4
/// ramp from black at the top left to white at the bottom right in
/// steps of 4369 (65535 / 15), levels an 8-bit picture cannot hold.
pub fn relief_picture_samples() -> Vec<u16> {
    (0..16_u16).map(|k| k * 4369).collect()
}

/// [`relief_picture_samples`] as a 16-bit grayscale PNG in base64: the
/// picture of the fixture `tests/fixtures/dcv/v33/relief.dcv`. Written
/// out, not encoded, so the fixture does not change with a release of
/// the encoder; `model_data`'s tests hold it to its samples.
pub const RELIEF_PICTURE_PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAEEAAAAADcCh3hAAAALUlEQVR42mNgYBAUVFIyNmZwcQkNTUsrL2fo6Jg5c9Wq3bsZzpy5e/fdu///AboUD/G/ffY1AAAAAElFTkSuQmCC";

/// A valid Surface Rough of the relief's two models with the sample end
/// mill, id `o2`: offset clearing by area, 0.5 mm left for the finish.
pub fn sample_surface_rough() -> SurfaceRoughOp {
    SurfaceRoughOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o2"),
        name: "Rough".into(),
        enabled: true,
        targets: vec![InstanceId::new("i2"), InstanceId::new("i3")],
        tool: ToolId::new("t1"),
        step_down_mm: None,
        step_over_fraction: None,
        clearance: ClearanceStrategy::Offset,
        direction: CutDirection::Conventional,
        order: SurfaceOrder::ByArea,
        leave_radial_mm: 0.5,
        leave_axial_mm: 0.5,
        entry: Entry::Plunge,
        boundary: Boundary::AroundModel,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
        past_edge_mm: 0.0,
        rest_of: None,
    }
}

/// A valid Surface Finish of the relief's two models with
/// [`tool_ball_3_175`], id `o3`: Parallel at 0°, spaced by the tool's
/// stepover.
pub fn sample_surface_finish() -> SurfaceFinishOp {
    SurfaceFinishOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o3"),
        name: "Finish".into(),
        enabled: true,
        targets: vec![InstanceId::new("i2"), InstanceId::new("i3")],
        tool: ToolId::new("t2"),
        strategy: FinishStrategy::Parallel,
        scallop_height_mm: None,
        step_over_fraction: None,
        step_down_mm: None,
        angle_deg: 0.0,
        direction: FinishDirection::Conventional,
        leave_mm: 0.0,
        slope_min_deg: None,
        slope_max_deg: None,
        adaptive: false,
        cleanup: None,
        boundary: Boundary::AroundModel,
        safe_z_mm: 5.0,
        face: crate::Face::Top,
        past_edge_mm: 0.0,
    }
}

/// The sample project with two models and the two operations that cut
/// them (format 33), valid and with nothing for validation to say.
/// Matches the committed fixture `tests/fixtures/dcv/v33/relief.dcv`.
///
/// | Model | What | Definition | Instance |
/// | --- | --- | --- | --- |
/// | `m1` | a 20 × 10 × 4 mm block, 12 triangles, from `block.stl` | `d2` | `i2` at (10, 50), from 2 to 6 mm: its own height |
/// | `m2` | the 4 × 4 ramp [`RELIEF_PICTURE_PNG_BASE64`] over 20 × 20 mm | `d3` | `i3` at (60, 50), from 3 to 6 mm |
///
/// Besides them: [`tool_ball_3_175`] (`t2`), [`sample_surface_rough`]
/// (`o2`) and [`sample_surface_finish`] (`o3`).
pub fn relief_project() -> Project {
    let mut project = sample_project();
    project.name = "Relief".into();
    project.tools.push(tool_ball_3_175());
    let mut block = box_model(20.0, 10.0, 4.0);
    block.source = Some(ModelSource {
        path: "models/block.stl".into(),
        bytes: 684,
        fnv1a_64: "0123456789abcdef".into(),
        body: 0,
        follow: false,
    });
    let terrain = heightmap_model(RELIEF_PICTURE_PNG_BASE64.to_owned(), 20.0, 20.0);
    for (definition, instance, model, name, at, size, heights) in [
        (
            "d2",
            "i2",
            &block,
            "Block",
            (10.0, 50.0),
            (20.0, 10.0),
            (6.0, 2.0),
        ),
        (
            "d3",
            "i3",
            &terrain,
            "Terrain",
            (60.0, 50.0),
            (20.0, 20.0),
            (6.0, 3.0),
        ),
    ] {
        let definition = FeatureDefinition {
            id: DefinitionId::new(definition),
            name: name.into(),
            shape: None,
            profiles: vec![Polyline::rect(Point { x: 0.0, y: 0.0 }, size.0, size.1)],
            model: Some(model.id.clone()),
        };
        project.instances.push(FeatureInstance {
            id: InstanceId::new(instance),
            definition: definition.id.clone(),
            transform: Transform::translate(at.0, at.1),
            name: format!("{name} 1"),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(heights.0),
            z_bottom_mm: Some(heights.1),
        });
        project
            .definitions
            .insert(definition.id.clone(), definition);
    }
    project.models = vec![block, terrain];
    project
        .operations
        .push(Operation::SurfaceRough(sample_surface_rough()));
    project
        .operations
        .push(Operation::SurfaceFinish(sample_surface_finish()));
    project
}

/// The corners and triangles of a six-cornered ball: an octahedron of
/// radius `r` standing on the origin, its lowest corner at Z = 0, its
/// four widest at `r` and its top at `2 r`, wound outward. Like a ball
/// it is widest half way up and has a face that looks down below every
/// face that looks up, so each side of a two-sided project sees half of
/// it; unlike one its corners are whole numbers, so the fixture made
/// from it is the same bytes on every system.
pub fn six_cornered_ball_buffers(r: f32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let positions = vec![
        [r, 0.0, r],
        [0.0, r, r],
        [-r, 0.0, r],
        [0.0, -r, r],
        [0.0, 0.0, 2.0 * r],
        [0.0, 0.0, 0.0],
    ];
    let triangles = vec![
        [0, 1, 4],
        [1, 2, 4],
        [2, 3, 4],
        [3, 0, 4],
        [1, 0, 5],
        [2, 1, 5],
        [3, 2, 5],
        [0, 3, 5],
    ];
    (positions, triangles)
}

/// A tab on the two-sided project's ball (`i1`), id `id`, its centre at
/// (`x_mm`, `y_mm`) in definition space: 6 mm wide and 6 mm thick.
pub fn sample_model_tab(id: &str, x_mm: f64, y_mm: f64) -> ModelTab {
    ModelTab {
        id: TabId::new(id),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm,
        y_mm,
        width_mm: 6.0,
        thickness_mm: 6.0,
        shape: TabShape::Rect,
    }
}

/// A two-sided project (two-sided functional spec, capability 169),
/// valid and with nothing for validation to say. Matches the committed
/// fixture `tests/fixtures/dcv/v33/two-sided.dcv`.
///
/// 60 × 60 × 26 mm stock, turned over left to right. A six-cornered ball
/// of radius 10 mm ([`six_cornered_ball_buffers`], model `m1`,
/// definition `d1`) placed as `i1` at the stock's centre, from 3 to
/// 23 mm: centred in the thickness. Four tabs on it, `tab1` to `tab4`,
/// one at the middle of each edge of its outline. Four alignment holes
/// of the end mill's diameter, `i2` to `i5`, two pairs mirrored across
/// the flip line `x = 30`.
///
/// | Operation | Side | What |
/// | --- | --- | --- |
/// | `o1` | top | a Drill through the four holes |
/// | `o2` | top | a Surface Rough of the ball, to its edge line |
/// | `o3` | top | a Surface Finish, 1 mm past the edge line |
/// | `o4` | bottom | a Surface Rough |
/// | `o5` | bottom | a Surface Finish, 1 mm past the edge line |
pub fn two_sided_project() -> Project {
    let mut project = sample_project();
    project.name = "Two sides".into();
    project.stock = Stock {
        width_mm: 60.0,
        height_mm: 60.0,
        thickness_mm: Some(26.0),
        sides: Sides::Two {
            flip: Flip::LeftToRight,
        },
    };
    project.tools.push(tool_ball_3_175());

    let (positions, triangles) = six_cornered_ball_buffers(10.0);
    let ball = Model {
        name: "Ball".into(),
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, &triangles)),
        }),
        ..box_model(1.0, 1.0, 1.0)
    };
    let outline = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Ball".into(),
        shape: None,
        profiles: vec![closed(&[
            (10.0, 0.0),
            (0.0, 10.0),
            (-10.0, 0.0),
            (0.0, -10.0),
        ])],
        model: Some(ball.id.clone()),
    };
    let hole = FeatureDefinition {
        id: DefinitionId::new("d2"),
        name: "Alignment hole".into(),
        shape: None,
        profiles: vec![Polyline::circle(Point { x: 0.0, y: 0.0 }, 3.175)],
        model: None,
    };
    let instance =
        |id: &str, definition: &FeatureDefinition, name: &str, at: (f64, f64)| FeatureInstance {
            id: InstanceId::new(id),
            definition: definition.id.clone(),
            transform: Transform::translate(at.0, at.1),
            name: name.into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        };
    project.instances = vec![FeatureInstance {
        z_top_mm: Some(23.0),
        z_bottom_mm: Some(3.0),
        ..instance("i1", &outline, "Ball 1", (30.0, 30.0))
    }];
    for (id, name, at) in [
        ("i2", "Alignment hole 1", (8.0, 8.0)),
        ("i3", "Alignment hole 2", (52.0, 8.0)),
        ("i4", "Alignment hole 3", (8.0, 52.0)),
        ("i5", "Alignment hole 4", (52.0, 52.0)),
    ] {
        project.instances.push(instance(id, &hole, name, at));
    }
    project.definitions = BTreeMap::from([(outline.id.clone(), outline), (hole.id.clone(), hole)]);
    project.models = vec![ball];
    project.model_tabs = vec![
        sample_model_tab("tab1", 5.0, 5.0),
        sample_model_tab("tab2", -5.0, 5.0),
        sample_model_tab("tab3", -5.0, -5.0),
        sample_model_tab("tab4", 5.0, -5.0),
    ];

    let ball_alone = || vec![InstanceId::new("i1")];
    let rough = |id: &str, name: &str, face: Face| {
        Operation::SurfaceRough(SurfaceRoughOp {
            id: OperationId::new(id),
            name: name.into(),
            face,
            targets: ball_alone(),
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        })
    };
    let finish = |id: &str, name: &str, face: Face| {
        Operation::SurfaceFinish(SurfaceFinishOp {
            id: OperationId::new(id),
            name: name.into(),
            face,
            targets: ball_alone(),
            boundary: Boundary::ToModelEdge,
            past_edge_mm: 1.0,
            ..sample_surface_finish()
        })
    };
    project.operations = vec![
        Operation::Drill(DrillOp {
            id: OperationId::new("o1"),
            name: "Alignment holes".into(),
            targets: ["i2", "i3", "i4", "i5"].map(InstanceId::new).to_vec(),
            depth: Some(Depth::Mm(26.0)),
            ..sample_drill()
        }),
        rough("o2", "Rough the top", Face::Top),
        finish("o3", "Finish the top", Face::Top),
        rough("o4", "Rough the bottom", Face::Bottom),
        finish("o5", "Finish the bottom", Face::Bottom),
    ];
    project
}

/// `text`, a project file as this build saves it, without the lines
/// format 34's carves and Profiles gained at their defaults (both-ways
/// and carved-inlay design addendum, "Data model"): each Profile's
/// `"alternate_direction": false` right after its `direction`, each
/// V-Carve's `"surface_models": []` and each Inlay's `"surface": null`.
/// The other way from [`at_current_version`], for a test that writes a
/// file as an older format wrote it; every other byte is kept.
#[must_use]
pub fn without_format_34_lines(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        let after_direction = out
            .last()
            .is_some_and(|previous| previous.trim_start().starts_with("\"direction\": "));
        let added = (trimmed == "\"alternate_direction\": false," && after_direction)
            || trimmed == "\"surface_models\": [],"
            || trimmed == "\"surface\": null,";
        if !added {
            out.push(line);
        }
    }
    out.concat()
}
