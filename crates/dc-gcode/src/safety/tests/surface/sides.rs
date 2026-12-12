// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The safety pass on a surface operation of each side
//! (`docs/specs/phase-7/two-sided.md`, capabilities 161 and 162,
//! acceptance 204, S23 to S27 "measured from the face that is up", S28;
//! `docs/specs/phase-7/two-sided-design.md`, "Test plan → Surfaces from
//! below (slice 28)"). The emitter makes each side's view of the project
//! itself and the pass makes the operation's
//! [`Surface`](dc_cam::surface::Surface) again from that view: so a
//! bottom program is held to the model's underside as it lies once the
//! stock is turned over, and to the edge line as that side reads it.
//! Nothing in the pass knows of sides but that.
//!
//! The fixtures are DreamCarve's own shapes with a closed form for each
//! face: a lens, the ball in its block and the two-sided spoon, each
//! with a rough and a finish a side, to the model's edge and half a
//! millimetre past the edge line. Every claim is made of the written
//! programs, read back.

use super::*;
use dc_geometry::mesh::shapes::TwoFaced;
use dc_project::test_support::two_sided_project;
use dc_project::{Face, Flip, Sides, Turn};

/// How far past the edge line each side's operations go, mm.
const PAST_MM: f64 = 0.5;

/// How far the edge line read from a mesh may be from the shape's
/// closed form, mm (`dc_cam`'s `surface::tests::sides::edge_read_mm`,
/// which says why): the line is read at the end of the facets' band
/// nearer the middle of the stock (the band rule of 2026-12-07), 0.0021
/// mm off on the lens, nothing on the ball, up to 0.11 mm round the
/// spoon's bowl.
fn edge_read_mm(name: &str) -> f64 {
    if name == "spoon" { 0.12 } else { 0.0025 }
}

/// A shape with two faces in a stock cut from both sides, with its four
/// operations and three tabs, and its closed forms in project space.
struct Part {
    name: &'static str,
    project: Project,
    shape: TwoFaced,
    at: (f64, f64),
    lift_mm: f64,
    thickness_mm: f64,
    turn: Turn,
}

impl Part {
    fn new(
        name: &'static str,
        shape: TwoFaced,
        stock: (f64, f64, f64),
        at: (f64, f64),
        z_bottom_mm: f64,
        flip: Flip,
    ) -> Self {
        let mut project = bare(stock.0, stock.1, stock.2);
        project.stock.sides = Sides::Two { flip };
        project.models.push(mesh_model("m1", shape.mesh()));
        let bounds = shape.mesh().bounds();
        let outline = Polyline::new(
            shape
                .outline()
                .iter()
                .map(|p| dc_geometry::Vertex::line(p.x, p.y))
                .collect(),
            true,
        );
        place(
            &mut project,
            "s",
            Some("m1"),
            outline,
            at,
            Some((z_bottom_mm, z_bottom_mm + bounds.height_mm())),
        );
        for face in [Face::Top, Face::Bottom] {
            let id = |what: &str| OperationId::new(format!("{what}-{}", face.as_str()));
            project
                .operations
                .push(Operation::SurfaceRough(SurfaceRoughOp {
                    id: id("rough"),
                    boundary: Boundary::ToModelEdge,
                    past_edge_mm: PAST_MM,
                    face,
                    ..rough(&["s"], 0.3)
                }));
            project
                .operations
                .push(Operation::SurfaceFinish(SurfaceFinishOp {
                    id: id("finish"),
                    boundary: Boundary::ToModelEdge,
                    past_edge_mm: PAST_MM,
                    face,
                    ..finish(&["s"])
                }));
        }
        // What holds the part once both sides have passed the edge
        // line (S29): three tabs round its outline. With none, and no
        // skin, no program of it is written at all.
        let corners = shape.outline();
        for (index, round) in [0.1, 0.45, 0.75].into_iter().enumerate() {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "an index into the outline's corners"
            )]
            let on = corners[(round * corners.len() as f64) as usize];
            project.model_tabs.push(dc_project::ModelTab {
                id: dc_project::TabId::new(format!("tab{}", index + 1)),
                instance: InstanceId::new("s"),
                profile: 0,
                x_mm: on.x,
                y_mm: on.y,
                width_mm: 6.0,
                thickness_mm: 4.0,
                shape: dc_project::TabShape::Rect,
            });
        }
        let turn = Turn::of(&project).unwrap();
        Self {
            name,
            project,
            shape,
            at,
            lift_mm: z_bottom_mm - bounds.min.z,
            thickness_mm: stock.2,
            turn,
        }
    }

    /// The point of the shape's own plan that the point `q` of `face`'s
    /// view is.
    fn local(&self, face: Face, q: Point) -> Point {
        let p = match face {
            Face::Top => q,
            Face::Bottom => self.turn.point(q),
        };
        Point::new(p.x - self.at.0, p.y - self.at.1)
    }

    /// The model's face that `face`'s view sees, over the view's point
    /// `q`, as a height of the view; `None` outside the outline.
    fn seen_mm(&self, face: Face, q: Point) -> Option<f64> {
        let (under_mm, top_mm) = self.shape.span_mm(self.local(face, q))?;
        Some(match face {
            Face::Top => top_mm + self.lift_mm,
            Face::Bottom => self.thickness_mm - (under_mm + self.lift_mm),
        })
    }

    /// The edge line beside the view's point `q`, as a height of the
    /// view.
    fn edge_seen_mm(&self, face: Face, q: Point) -> f64 {
        let e_mm = self.shape.edge_mm(self.local(face, q)) + self.lift_mm;
        match face {
            Face::Top => e_mm,
            Face::Bottom => self.thickness_mm - e_mm,
        }
    }

    /// How far the view's point `q` is from the outline, mm.
    fn off_outline_mm(&self, face: Face, q: Point) -> f64 {
        let q = self.local(face, q);
        let outline = self.shape.outline();
        outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(a, b)| {
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let length_sq = dx * dx + dy * dy;
                let t = if length_sq > 0.0 {
                    (((q.x - a.x) * dx + (q.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (q.x - a.x - t * dx).hypot(q.y - a.y - t * dy)
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// Every operation of `project` generated in its side's view, as the
/// pipeline hands them to the emitter: the operation as the view has
/// it, its toolpath in the view's frame, tagged with its side.
fn runs(project: &Project) -> Vec<EmitOp> {
    let mut runs = Vec::new();
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).unwrap();
        for entry in generated(&view) {
            runs.push(EmitOp { face, ..entry });
        }
    }
    runs
}

/// The lens off both centre lines of a 60 × 50 × 15 mm stock, the ball
/// in its block, and the two-sided spoon off both centre lines of a
/// 270 × 80 × 28 mm stock; each with its runs, generated once.
fn parts() -> &'static [(Part, Vec<EmitOp>)] {
    static PARTS: OnceLock<Vec<(Part, Vec<EmitOp>)>> = OnceLock::new();
    PARTS.get_or_init(|| {
        let (ball, block) = shapes::ball_in_block();
        vec![
            Part::new(
                "lens",
                shapes::lens(14.0, 6.0, 3.0, 48, 8),
                (60.0, 50.0, 15.0),
                (31.0, 24.0),
                3.0,
                Flip::FrontToBack,
            ),
            Part::new(
                "ball",
                ball,
                (block.max.x, block.max.y, block.max.z),
                (0.0, 0.0),
                3.0,
                Flip::LeftToRight,
            ),
            Part::new(
                "spoon",
                shapes::two_sided_spoon(),
                (270.0, 80.0, 28.0),
                (9.0, 41.0),
                3.5,
                Flip::LeftToRight,
            ),
        ]
        .into_iter()
        .map(|part| {
            let runs = runs(&part.project);
            (part, runs)
        })
        .collect()
    })
}

/// Acceptance 204, S23, S24 and S28 on the written programs. The lens,
/// the ball and the spoon, each roughed and finished from both sides,
/// are written by all six post-processors in every split (the lens and
/// the ball in inches too), and every program has passed the whole
/// safety pass against its own side's view. Read back, in that view:
///
/// - every program is of one side;
/// - no cutting move ends under the bed, or with the tool's tip under
///   the face the side sees, by the shape's closed form (the underside,
///   turned up, for the bottom);
/// - outside the outline none ends lower than the edge line less
///   [`PAST_MM`], by the closed form, and each side does come down to
///   it.
#[test]
fn the_ball_and_the_spoon_pass_on_six_posts_and_both_splits() {
    for (part, ops) in parts() {
        assert_eq!(ops.len(), 4, "{}", part.name);
        for post in POSTS {
            for units in [Units::Mm, Units::Inch] {
                if units == Units::Inch && part.name == "spoon" {
                    continue;
                }
                let project = on_post(&part.project, post, units);
                let tolerance_mm = height_tolerance_mm(units);
                for split in splits(&project) {
                    let case = format!("{} on {post} in {units:?}, {split:?}", part.name);
                    let (programs, _) = emit_programs(&project, ops, split, DATE)
                        .unwrap_or_else(|e| panic!("{case}: {e}"));
                    let mut reached = [f64::INFINITY; 2];
                    for program in &programs {
                        let face = program.face.unwrap_or_else(|| panic!("{case}: no side"));
                        let view = project.on_side(face).unwrap();
                        let cuts = cutting_moves(&view, &program.text);
                        assert!(cuts.len() > 50, "{case}: {} cutting moves", cuts.len());
                        for (_, to, _) in cuts {
                            assert!(to.z >= -tolerance_mm, "{case}: {to:?} is under the bed");
                            let off_outline_mm = part.off_outline_mm(face, to.xy());
                            if off_outline_mm < 0.05 {
                                continue;
                            }
                            match part.seen_mm(face, to.xy()) {
                                // S24's own allowance, and the rounding.
                                Some(face_mm) => assert!(
                                    to.z >= face_mm - 0.01 - tolerance_mm,
                                    "{case}, the {} side: the tip at {to:?} is under the model's face at {face_mm}",
                                    face.as_str()
                                ),
                                None => {
                                    let stops_mm = part.edge_seen_mm(face, to.xy()) - PAST_MM;
                                    assert!(
                                        to.z >= stops_mm - edge_read_mm(part.name) - tolerance_mm,
                                        "{case}, the {} side: {to:?} is past where it stops, {stops_mm}",
                                        face.as_str()
                                    );
                                    if off_outline_mm > 1.0 {
                                        let side = usize::from(face == Face::Bottom);
                                        reached[side] = reached[side].min(to.z - stops_mm);
                                    }
                                }
                            }
                        }
                    }
                    assert!(
                        reached.iter().all(|over_mm| *over_mm <= 0.2),
                        "{case}: the sides come down to {reached:?} above where they stop"
                    );
                }
            }
        }
    }
}

/// The bottom finish of the lens alone, as written and as read back in
/// the bottom side's view.
fn bottom_finish_of_the_lens() -> (&'static Part, Written) {
    let (part, ops) = &parts()[0];
    let entry = ops
        .iter()
        .find(|o| o.op.id().as_str() == "finish-bottom")
        .expect("the bottom's finish")
        .clone();
    let project = on_post(&part.project, "grblhal", Units::Mm);
    let (programs, _) = emit_programs(
        &project,
        std::slice::from_ref(&entry),
        ProgramSplit::ProjectDefault,
        DATE,
    )
    .unwrap();
    let [program] = &programs[..] else {
        panic!("{} programs for one operation", programs.len());
    };
    assert_eq!(program.face, Some(Face::Bottom));
    let view = project.on_side(Face::Bottom).unwrap();
    let definition = view.post_processor.resolve().unwrap();
    let transform = MachineTransform::new(&view, &definition).unwrap();
    let model = CycleModel {
        units: transform.output_units(),
        ..CycleModel::of(&definition)
    };
    let blocks = parse_program_with(&program.text, &model).unwrap();
    (
        part,
        Written {
            project: view,
            op: entry.op,
            tool: entry.tool,
            text: program.text.clone(),
            blocks,
            transform,
        },
    )
}

/// Sabotage, S24 and S23 from below. One block of the lens's good
/// bottom finish, lowered 0.05 mm under the lens's underside as it lies
/// turned up, is refused as inside the model, with the operation and
/// the line; and one beside the lens lowered 0.05 mm past where the
/// side stops, half a millimetre past the edge line, is refused as
/// inside the model or below the floor.
#[test]
fn a_bottom_program_into_the_underside_is_refused() {
    let (part, written) = bottom_finish_of_the_lens();
    written
        .held(&written.text)
        .unwrap_or_else(|e| panic!("the good program: {e}"));
    // Over the lens, well inside its outline, where it is nearly level.
    let (line, _, to) = written.pick(|_, to| {
        let face_mm = part.seen_mm(Face::Bottom, to.xy())?;
        (part.off_outline_mm(Face::Bottom, to.xy()) > 8.0).then_some(to.z - face_mm)
    });
    let face_mm = part.seen_mm(Face::Bottom, to.xy()).unwrap();
    let low = Point3::new(to.x, to.y, face_mm - 0.05);
    let result = written.held(&written.with_end(line, low));
    assert!(
        matches!(
            &result,
            Err(ExportError::InsideModel { op, line: at, .. })
                if op.as_str() == "finish-bottom" && *at == line
        ),
        "line {line}: {result:?}"
    );
    // Beside it.
    let (line, _, to) = written.pick(|_, to| {
        (part.seen_mm(Face::Bottom, to.xy()).is_none()
            && part.off_outline_mm(Face::Bottom, to.xy()) > 0.5)
            .then_some(to.z)
    });
    let stops_mm = part.edge_seen_mm(Face::Bottom, to.xy()) - PAST_MM;
    assert!((to.z - stops_mm).abs() < 0.1, "{to:?} against {stops_mm}");
    let low = Point3::new(to.x, to.y, stops_mm - 0.05);
    let result = written.held(&written.with_end(line, low));
    assert!(
        matches!(
            &result,
            Err(ExportError::InsideModel { op, line: at, .. }
                | ExportError::BelowSurfaceFloor { op, line: at, .. })
                if op.as_str() == "finish-bottom" && *at == line
        ),
        "line {line}: {result:?}"
    );
}

/// Sabotage, S30 for a surface: the top side's finish handed to the
/// emitter as the bottom's. The lens is off both centre lines and its
/// two faces differ, so the top's moves are in the underside as the
/// bottom's view has it, and past its edge line: the pass, which makes
/// the bottom's view itself, refuses the program whatever it was told.
#[test]
fn a_top_surface_toolpath_written_for_the_bottom_is_refused() {
    let (part, ops) = &parts()[0];
    let of = |id: &str| ops.iter().find(|o| o.op.id().as_str() == id).unwrap();
    let swapped = EmitOp {
        toolpath: of("finish-top").toolpath.clone(),
        ..of("finish-bottom").clone()
    };
    let err = emit_programs(
        &part.project,
        &[swapped],
        ProgramSplit::ProjectDefault,
        DATE,
    )
    .unwrap_err();
    assert!(
        matches!(
            &err,
            ExportError::InsideModel { op, .. }
                | ExportError::BelowSurfaceFloor { op, .. }
                | ExportError::InKeptMaterial { op, .. }
                | ExportError::OffMaterial { op, .. }
                if op.as_str() == "finish-bottom"
        ),
        "{err:?}"
    );
}

// ── A model's tabs (slice 29) ───────────────────────────────────────

/// The two-sided fixture's ball: six corners, 10 mm from its centre at
/// (30, 30, 13) in 60 × 60 × 26 mm, so its outline is a square on its
/// corner and its edge line is level at 13 mm. Its tabs are 6 mm wide
/// and 6 mm thick, one at the middle of each side of the outline.
const TAB_MM: f64 = 6.0;
const EDGE_MM: f64 = 13.0;
const THICKNESS_MM: f64 = 26.0;

/// How far the project's point `p` is into the body of the fixture's
/// tab whose point is (`x`, `y`) from the ball's centre, seen from
/// above, mm: the least of how far it is inside the bar's two sides
/// and outside the outline; below 0 outside the body. By hand: the
/// outline's side through (`x`, `y`) runs square to the line from the
/// centre, 7.07 mm from it, and the tab is the bar half its width
/// either way along that side, running outward.
fn in_tab_mm(p: Point, (x, y): (f64, f64)) -> f64 {
    let far_mm = x.hypot(y);
    let (ox, oy) = (x / far_mm, y / far_mm);
    let (dx, dy) = (p.x - 30.0, p.y - 30.0);
    let outward_mm = dx * ox + dy * oy - far_mm;
    let across_mm = (dx * oy - dy * ox).abs();
    outward_mm.min(TAB_MM / 2.0 - across_mm)
}

/// The fixture with the tabs at `tabs` alone, each given by its point
/// from the ball's centre, and its four surface operations (its Drill,
/// which is no surface's, left out); with each operation's runs,
/// generated in its side's view.
fn tabbed(tabs: &[(f64, f64)], flip: Flip) -> (Project, Vec<EmitOp>) {
    let mut project = two_sided_project();
    project.stock.sides = Sides::Two { flip };
    project
        .operations
        .retain(|op| matches!(op, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)));
    project
        .model_tabs
        .retain(|tab| tabs.contains(&(tab.x_mm, tab.y_mm)));
    assert_eq!(project.model_tabs.len(), tabs.len());
    let runs = runs(&project);
    (project, runs)
}

const FOUR_TABS: [(f64, f64); 4] = [(5.0, 5.0), (-5.0, 5.0), (-5.0, -5.0), (5.0, -5.0)];

/// Acceptance 200 and 204, S23 on a tab and S29's second half, on the
/// written programs. The committed two-sided fixture's surface
/// operations, a rough and a finish a side round a ball with four tabs,
/// are written by all six post-processors in every split (and once in
/// inches), and every program has passed the whole safety pass against
/// its own side's view. Then two of the four tabs
/// alone, which are not each other's mirror images, with both flips.
/// Read back, each side's moves brought to project space:
///
/// - no cutting move ends with the tool's tip inside a tab's body under
///   the tab's top, 3 mm above the edge line as that side sees it;
/// - each side does cut beside the tabs, down past their tops, and
///   rides over them.
#[test]
fn a_tabbed_model_passes_on_six_posts_and_both_splits() {
    let two = [(-5.0, 5.0), (5.0, -5.0)];
    type Case<'a> = (&'a [(f64, f64)], Flip, &'a [&'a str]);
    let cases: [Case<'_>; 3] = [
        (&FOUR_TABS, Flip::LeftToRight, &POSTS),
        (&two, Flip::LeftToRight, &["grblhal"]),
        (&two, Flip::FrontToBack, &["linuxcnc"]),
    ];
    for (tabs, flip, posts) in cases {
        let (fixture, ops) = tabbed(tabs, flip);
        assert_eq!(ops.len(), 4);
        let turn = Turn::of(&fixture).unwrap();
        for post in posts {
            for units in [Units::Mm, Units::Inch] {
                // Inches once, with the four tabs.
                if units == Units::Inch && (tabs.len() != 4 || *post != "grblhal") {
                    continue;
                }
                let project = on_post(&fixture, post, units);
                let tolerance_mm = height_tolerance_mm(units);
                for split in splits(&project) {
                    let case = format!(
                        "{} tabs, {flip:?}, {post} in {units:?}, {split:?}",
                        tabs.len()
                    );
                    let (programs, _) = emit_programs(&project, &ops, split, DATE)
                        .unwrap_or_else(|e| panic!("{case}: {e}"));
                    let (mut over, mut beside) = ([0_usize; 2], [0_usize; 2]);
                    for program in &programs {
                        let face = program.face.unwrap_or_else(|| panic!("{case}: no side"));
                        let side = usize::from(face == Face::Bottom);
                        let view = project.on_side(face).unwrap();
                        // Half the thickness above the line, in either
                        // view: the line is the middle of the stock.
                        let top_mm = match face {
                            Face::Top => EDGE_MM,
                            Face::Bottom => THICKNESS_MM - EDGE_MM,
                        } + TAB_MM / 2.0;
                        for (_, to, _) in cutting_moves(&view, &program.text) {
                            let p = match face {
                                Face::Top => to.xy(),
                                Face::Bottom => turn.point(to.xy()),
                            };
                            let into_mm = tabs
                                .iter()
                                .map(|tab| in_tab_mm(p, *tab))
                                .fold(f64::NEG_INFINITY, f64::max);
                            if into_mm > 0.01 {
                                over[side] += 1;
                                assert!(
                                    to.z >= top_mm - tolerance_mm,
                                    "{case}, the {} side: the tip at {to:?} is in a tab, under its top at {top_mm}",
                                    face.as_str()
                                );
                            } else if into_mm > -8.0 && to.z < top_mm - 1.0 {
                                beside[side] += 1;
                            }
                        }
                    }
                    assert!(
                        over.iter().all(|n| *n >= 20) && beside.iter().all(|n| *n >= 20),
                        "{case}: {over:?} ends over a tab and {beside:?} beside one, a side"
                    );
                }
            }
        }
    }
}

/// Sabotage, S23 on a tab and S29's second half. One block of each
/// side's good finish that ends over a tab, at the tab's top, lowered
/// half a millimetre into the tab, is refused with the operation and
/// the line: the pass makes each side's surface again from that side's
/// view of the project, tabs and all, whatever it was handed. (Half a
/// millimetre under a tab's top is 2.5 mm above the edge line and 3 mm
/// above where the side stops, 0.5 mm past the line as the fixture has
/// it: with no tab there the move would be allowed.)
#[test]
fn a_program_lowered_into_a_tab_is_refused() {
    let tabs = [(-5.0, 5.0), (5.0, -5.0)];
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let (fixture, ops) = tabbed(&tabs, flip);
        let turn = Turn::of(&fixture).unwrap();
        for face in [Face::Top, Face::Bottom] {
            let entry = ops
                .iter()
                .find(|o| o.face == face && matches!(o.op, Operation::SurfaceFinish(_)))
                .expect("the side's finish")
                .clone();
            let id = entry.op.id().clone();
            let project = on_post(&fixture, "grblhal", Units::Mm);
            let (programs, _) = emit_programs(
                &project,
                std::slice::from_ref(&entry),
                ProgramSplit::ProjectDefault,
                DATE,
            )
            .unwrap();
            let [program] = &programs[..] else {
                panic!("{} programs for one operation", programs.len());
            };
            assert_eq!(program.face, Some(face));
            let view = project.on_side(face).unwrap();
            let definition = view.post_processor.resolve().unwrap();
            let transform = MachineTransform::new(&view, &definition).unwrap();
            let model = CycleModel {
                units: transform.output_units(),
                ..CycleModel::of(&definition)
            };
            let written = Written {
                project: view,
                op: entry.op,
                tool: entry.tool,
                text: program.text.clone(),
                blocks: parse_program_with(&program.text, &model).unwrap(),
                transform,
            };
            written
                .held(&written.text)
                .unwrap_or_else(|e| panic!("{flip:?} {face:?}, the good program: {e}"));
            let top_mm = THICKNESS_MM / 2.0 + TAB_MM / 2.0;
            let into_mm = |q: Point| {
                let p = match face {
                    Face::Top => q,
                    Face::Bottom => turn.point(q),
                };
                tabs.iter()
                    .map(|tab| in_tab_mm(p, *tab))
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            // Deepest in a tab's body, in plan.
            let (line, _, to) =
                written.pick(|_, to| (into_mm(to.xy()) > 0.5).then_some(-into_mm(to.xy())));
            assert!(
                (to.z - top_mm).abs() < 0.01,
                "{flip:?} {face:?}: over a tab the good program is at {to:?}, the tab's top {top_mm}"
            );
            let low = Point3::new(to.x, to.y, top_mm - 0.5);
            let result = written.held(&written.with_end(line, low));
            assert!(
                matches!(
                    &result,
                    Err(ExportError::BelowSurfaceFloor { op, line: at, .. }
                        | ExportError::InsideModel { op, line: at, .. })
                        if *op == id && *at == line
                ),
                "{flip:?} {face:?}, line {line}: {result:?}"
            );
            // Said as a tab's (slice 34): the floor there is the tab's top.
            if let Err(e @ ExportError::BelowSurfaceFloor { .. }) = &result {
                assert!(e.to_string().contains("tab"), "{e}");
            }
            // With the tabs taken out of the project, that block is not
            // what is refused: it was the tab that refused it.
            let mut bare = Written {
                project: written.project.clone(),
                op: written.op.clone(),
                tool: written.tool.clone(),
                text: written.text.clone(),
                blocks: Vec::new(),
                transform: MachineTransform::new(&written.project, &definition).unwrap(),
            };
            bare.project.model_tabs.clear();
            let lone = written.with_end(line, low);
            let result = bare.held(&lone);
            assert!(
                !matches!(
                    &result,
                    Err(ExportError::BelowSurfaceFloor { line: at, .. }
                        | ExportError::InsideModel { line: at, .. }) if *at == line
                ),
                "{flip:?} {face:?}, line {line}, no tab: {result:?}"
            );
        }
    }
}
