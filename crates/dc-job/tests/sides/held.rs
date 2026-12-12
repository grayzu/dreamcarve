// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A two-sided part is never left loose, through the pipeline
//! (`docs/specs/phase-7/two-sided.md`, capability 164, acceptance 201,
//! S29; `docs/specs/phase-7/two-sided-design.md`, "The part is never
//! left loose" and "Test plan → Never loose (slice 30)").
//!
//! The fixtures are the three two-faced shapes in their stocks, as
//! `dc_cam`'s tests place them: the lens (60 × 50 × 15 mm), the ball in
//! its block (60 × 60 × 26 mm) and the spoon (270 × 80 × 28 mm), each
//! with the two-sided fixture's four operations, a rough and a finish a
//! side to the model's edge (`o2` and `o3` on the top, `o4` and `o5` on
//! the bottom), and the tabs slice 29's tests give each, or none. And
//! the committed fixture itself, a ball of six corners, which generates
//! in a moment and so is the one exported on six post-processors.
//!
//! Every path to a written program is asked: the checks of the project
//! (`project_checks`, which `check` and the window's Warnings panel
//! print), the window's project-level pass (`finish`), the whole build
//! (`build`, `build_board`, `build_setup` with a side), and the emitter
//! given runs directly (`emit_programs`, `emit`).

use dc_gcode::ExportError;
use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_geometry::{Point, Polyline, Transform, Vertex};
use dc_job::sim::{CellSpec, Grid, Heightfield, Outcome, Solid, build};
use dc_job::simulate::plan;
use dc_job::{EmitOp, EstimateConfig, ProgramSplit};
use dc_project::Depth;
use dc_project::test_support::two_sided_project;
use dc_project::{
    Board, Face, Flip, InstanceId, MeshData, MeshModel, ModelShape, ModelTab, Operation,
    OperationId, PostProcessorRef, Project, Sides, Stock, TabId, Turn,
};
use std::sync::Arc;
use std::time::Instant;

use crate::common::DATE;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];
const POSTS: [&str; 6] = ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"];

/// A two-faced shape and where it lies in its stock.
struct Shape {
    name: &'static str,
    shape: TwoFaced,
    /// The stock's width, height and thickness, mm.
    stock: (f64, f64, f64),
    /// Where the shape's own origin is in plan.
    at: Point,
    /// Where its lowest point is above the bed, mm.
    z_bottom_mm: f64,
    /// Its tabs: how far round its outline each is, and their width and
    /// thickness, mm.
    tabs: (&'static [f64], f64, f64),
}

fn lens() -> Shape {
    Shape {
        name: "lens",
        shape: shapes::lens(14.0, 6.0, 3.0, 48, 8),
        stock: (60.0, 50.0, 15.0),
        at: Point::new(31.0, 24.0),
        z_bottom_mm: 3.0,
        tabs: (&[0.06, 0.39, 0.71], 5.0, 4.0),
    }
}

fn ball() -> Shape {
    let (ball, stock) = shapes::ball_in_block();
    Shape {
        name: "ball",
        shape: ball,
        stock: (stock.max.x, stock.max.y, stock.max.z),
        at: Point::new(0.0, 0.0),
        z_bottom_mm: 3.0,
        tabs: (&[0.03, 0.28, 0.53, 0.78], 6.0, 6.0),
    }
}

fn spoon() -> Shape {
    Shape {
        name: "spoon",
        shape: shapes::two_sided_spoon(),
        stock: (270.0, 80.0, 28.0),
        at: Point::new(9.0, 41.0),
        z_bottom_mm: 3.5,
        tabs: (&[0.08, 0.33, 0.52, 0.8], 8.0, 5.0),
    }
}

fn three() -> Vec<Shape> {
    vec![lens(), ball(), spoon()]
}

impl Shape {
    /// The point `at` of the way round the outline, in the shape's own
    /// space.
    fn on_outline(&self, at: f64) -> Point {
        let outline = self.shape.outline();
        let lengths: Vec<f64> = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(a, b)| a.distance_to(*b))
            .collect();
        let mut left_mm = at.rem_euclid(1.0) * lengths.iter().sum::<f64>();
        for ((a, b), length_mm) in outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .zip(&lengths)
        {
            if left_mm <= *length_mm {
                let t = left_mm / length_mm;
                return Point::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            }
            left_mm -= length_mm;
        }
        outline[0]
    }

    /// The two-sided fixture with this shape for its ball, turned over
    /// by `flip`: no alignment hole, `tabs` of the shape's own tabs, and
    /// the fixture's four surface operations, each `past_edge_mm` past
    /// the edge line.
    fn project(&self, flip: Flip, tabs: usize, past_edge_mm: f64) -> Project {
        let mut project = two_sided_project();
        project.stock = Stock {
            width_mm: self.stock.0,
            height_mm: self.stock.1,
            thickness_mm: Some(self.stock.2),
            sides: Sides::Two { flip },
        };
        let mesh = self.shape.mesh();
        #[allow(clippy::cast_possible_truncation, reason = "a model stores f32")]
        let positions: Vec<[f32; 3]> = mesh
            .positions()
            .iter()
            .map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let ModelShape::Mesh(model) = &project.models[0].shape else {
            panic!("the fixture's model is a mesh");
        };
        project.models[0].shape = ModelShape::Mesh(MeshModel {
            data: Arc::new(MeshData::from_buffers(&positions, mesh.triangles())),
            ..model.clone()
        });
        let outline = Polyline::new(
            self.shape
                .outline()
                .iter()
                .map(|p| Vertex::line(p.x, p.y))
                .collect(),
            true,
        );
        project.instances.truncate(1);
        let bounds = mesh.bounds();
        project.instances[0].transform = Transform::translate(self.at.x, self.at.y);
        project.instances[0].z_bottom_mm = Some(self.z_bottom_mm);
        project.instances[0].z_top_mm = Some(self.z_bottom_mm + bounds.height_mm());
        let definition = project.instances[0].definition.clone();
        project.definitions.retain(|id, _| *id == definition);
        project
            .definitions
            .get_mut(&definition)
            .expect("the model's definition")
            .profiles = vec![outline];
        let (places, width_mm, thickness_mm) = self.tabs;
        project.model_tabs = places
            .iter()
            .take(tabs)
            .enumerate()
            .map(|(index, at)| {
                let on = self.on_outline(*at);
                ModelTab {
                    id: TabId::new(format!("tab{}", index + 1)),
                    instance: InstanceId::new("i1"),
                    profile: 0,
                    x_mm: on.x,
                    y_mm: on.y,
                    width_mm,
                    thickness_mm,
                    shape: dc_project::TabShape::Rect,
                }
            })
            .collect();
        project.operations.retain(|op| op.id().as_str() != "o1");
        for op in &mut project.operations {
            match op {
                Operation::SurfaceRough(rough) => rough.past_edge_mm = past_edge_mm,
                Operation::SurfaceFinish(finish) => finish.past_edge_mm = past_edge_mm,
                _ => {}
            }
        }
        let validation = dc_job::validation(&project);
        assert!(
            !validation.has_errors(),
            "{}: {:?}",
            self.name,
            validation.errors
        );
        project
    }

    fn all_tabs(&self) -> usize {
        self.tabs.0.len()
    }
}

/// The committed fixture with `tabs` of its four tabs, written for
/// `post`.
fn six_cornered(post: &str, tabs: usize) -> Project {
    let mut project = two_sided_project();
    project.post_processor = PostProcessorRef::latest(post).unwrap();
    project.model_tabs.truncate(tabs);
    project
}

/// The error findings as (operation, message).
fn errors(findings: &dc_job::Findings) -> Vec<(Option<&str>, &str)> {
    findings
        .errors
        .iter()
        .map(|f| (f.op.as_ref().map(OperationId::as_str), f.message.as_str()))
        .collect()
}

/// The codes of the warnings.
fn codes(findings: &dc_job::Findings) -> Vec<&str> {
    findings
        .warnings
        .iter()
        .filter_map(|f| f.code.as_deref())
        .collect()
}

const LOOSE: &str = "this cut would leave `Ball 1` loose: add tabs round it, or leave a skin";

/// The operation that frees a shape's part with no tab, each surface
/// operation `past_edge_mm` past the edge line: the bottom's rough
/// when it cuts past the line, and the bottom's finish when it does
/// not, since then the rough leaves its half millimetre above the line.
fn frees(past_edge_mm: f64) -> &'static str {
    if past_edge_mm > 0.0 { "o4" } else { "o5" }
}

/// The one error of a loose part: on `op`, the operation after which
/// nothing holds it, in the functional spec's words.
fn assert_loose(findings: &dc_job::Findings, op: &str, case: &str) {
    // A frame of drawn shapes cut out round the model is a part of its
    // own (twins-and-through capability 223), which its own error names.
    let found: Vec<_> = errors(findings)
        .into_iter()
        .filter(|(_, message)| !message.contains(" loose: add tabs to "))
        .collect();
    let [(Some(on), message)] = &found[..] else {
        panic!("{case}: {found:?}");
    };
    assert_eq!(*on, op, "{case}");
    assert!(message.contains(LOOSE), "{case}: {message}");
}

/// Acceptance 201 and S29, on the three shapes and both flips, with no
/// tab and no skin: the checks of the project put the error on the
/// bottom's rough, the operation after which nothing holds the model;
/// the window's pass has that error and no program; and the emitter,
/// asked on each of six post-processors and both splits, refuses by
/// name, whatever runs it is given (none here: it asks the project
/// before it reads one). With the shape's tabs none of them says
/// anything of it.
#[test]
fn a_loose_part_is_an_error_on_every_path() {
    let started = Instant::now();
    for shape in three() {
        for flip in FLIPS {
            for past_edge_mm in [0.0, 1.0] {
                let case = format!("{} {flip:?}, {past_edge_mm} past", shape.name);
                let loose = shape.project(flip, 0, past_edge_mm);
                let op = frees(past_edge_mm);
                assert_loose(&dc_job::project_checks(&loose, &[]), op, &case);
                let finished = dc_job::finish(
                    &loose,
                    &[],
                    ProgramSplit::ProjectDefault,
                    DATE,
                    &EstimateConfig::default(),
                );
                assert_loose(&finished.findings, op, &case);
                assert!(finished.programs.is_empty(), "{case}");
                for post in POSTS {
                    let mut project = loose.clone();
                    project.post_processor = PostProcessorRef::latest(post).unwrap();
                    for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
                        let refused = dc_gcode::emit_programs(&project, &[], split, DATE);
                        let Err(ExportError::PartLoose { op, instance }) = &refused else {
                            panic!("{case}, {post}, {split:?}: {refused:?}");
                        };
                        assert_eq!(
                            (op.as_str(), instance.as_str()),
                            (frees(past_edge_mm), "i1"),
                            "{case}"
                        );
                    }
                    let refused = dc_gcode::emit(&project, &[], DATE);
                    assert!(
                        matches!(refused, Err(ExportError::PartLoose { .. })),
                        "{case}, {post}: {refused:?}"
                    );
                }

                let held = shape.project(flip, shape.all_tabs(), past_edge_mm);
                let checks = dc_job::project_checks(&held, &[]);
                assert_eq!(errors(&checks), [], "{case}");
                assert!(!codes(&checks).contains(&"part_on_one_tab"), "{case}");
                // With no run it has nothing to write, and says that:
                // the part is not what stops it.
                let refused =
                    dc_gcode::emit_programs(&held, &[], ProgramSplit::ProjectDefault, DATE);
                assert!(
                    matches!(refused, Err(ExportError::NoEnabledOperations)),
                    "{case}: {refused:?}"
                );
            }
        }
    }
    println!("every path, three shapes: {:.1?}", started.elapsed());
}

/// Acceptance 201 and S29 through the whole build, where every
/// operation is generated first. The committed fixture with its tabs
/// taken away, on six post-processors, and the ball in its block, both
/// flips: the build has the one error, on the bottom's rough; it has no
/// program of either side and no runs; and so has the build of one
/// side alone, which is what `export --side` writes from, and of one
/// board, which is what the window's export writes from.
#[test]
fn a_loose_part_writes_nothing_for_either_side() {
    let started = Instant::now();
    // The committed fixture's operations cut 1 mm past the edge line.
    let mut cases: Vec<(String, Project, &str)> = POSTS
        .iter()
        .map(|post| {
            (
                format!("six corners, {post}"),
                six_cornered(post, 0),
                frees(1.0),
            )
        })
        .collect();
    for flip in FLIPS {
        cases.push((
            format!("ball {flip:?}"),
            ball().project(flip, 0, 0.0),
            frees(0.0),
        ));
    }
    for (case, project, op) in &cases {
        for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
            let built = dc_job::build(project, split, DATE);
            assert_loose(&built.findings, op, case);
            assert!(built.programs.is_empty(), "{case}");
            assert!(built.generated.is_none(), "{case}");
        }
        for face in [Face::Top, Face::Bottom] {
            let built = dc_job::build_setup(
                project,
                ProgramSplit::ProjectDefault,
                DATE,
                None,
                Some(face),
            );
            assert_loose(&built.findings, op, case);
            assert!(
                built.programs.is_empty() && built.generated.is_none(),
                "{case}"
            );
        }
        let built = dc_job::build_board(
            project,
            ProgramSplit::ProjectDefault,
            DATE,
            Some(Board::Female),
        );
        assert_loose(&built.findings, op, case);
        assert!(
            built.programs.is_empty() && built.generated.is_none(),
            "{case}"
        );
    }
    println!("nothing written: {:.1?}", started.elapsed());
}

/// The sabotage of S29's second line of defence. The emitter is given
/// runs that `project_checks` never saw: every run of the committed
/// fixture, generated with its tabs standing, and then the project with
/// the tabs taken away, as a caller that skipped the checks, or checked
/// another project, would hand them over. The entries are each the
/// operation as its side's view has it, so nothing else refuses them:
/// with the tabs the same call writes both sides' programs. On six
/// post-processors, for all the runs, for one side's alone, and for the
/// one-program entry.
#[test]
fn the_emitter_refuses_a_loose_part_whatever_it_is_told() {
    for post in POSTS {
        let held = six_cornered(post, 4);
        let built = dc_job::build(&held, ProgramSplit::ProjectDefault, DATE);
        assert_eq!(errors(&built.findings), [], "{post}");
        let runs: Vec<EmitOp> = built.generated.expect("it generates");
        let (programs, _) =
            dc_gcode::emit_programs(&held, &runs, ProgramSplit::ProjectDefault, DATE)
                .unwrap_or_else(|e| panic!("{post}: {e}"));
        assert!(
            programs.iter().any(|p| p.face == Some(Face::Top))
                && programs.iter().any(|p| p.face == Some(Face::Bottom)),
            "{post}"
        );

        let loose = six_cornered(post, 0);
        let top: Vec<EmitOp> = runs
            .iter()
            .filter(|run| run.face == Face::Top)
            .cloned()
            .collect();
        for given in [&runs, &top] {
            for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
                let refused = dc_gcode::emit_programs(&loose, given, split, DATE);
                let Err(ExportError::PartLoose { op, instance }) = &refused else {
                    panic!("{post}, {split:?}: {refused:?}");
                };
                assert_eq!((op.as_str(), instance.as_str()), ("o4", "i1"), "{post}");
            }
        }
        // One tool run of the top, as the one-program entry takes it.
        let one: Vec<EmitOp> = top
            .iter()
            .filter(|run| run.op.id().as_str() == "o3")
            .cloned()
            .collect();
        assert!(!one.is_empty());
        assert!(dc_gcode::emit(&held, &one, DATE).is_ok(), "{post}");
        let refused = dc_gcode::emit(&loose, &one, DATE);
        assert!(
            matches!(refused, Err(ExportError::PartLoose { .. })),
            "{post}: {refused:?}"
        );
        assert_eq!(
            refused.unwrap_err().to_string(),
            "operation `o4` would leave the model of instance `i1` loose, joined to the stock by nothing once it is cut: add tabs round it, or leave a skin; nothing is exported"
        );
    }
}

/// Acceptance 201, the tabs. With one tab the ball is held in one
/// place: the build warns `part_on_one_tab`, has no error and writes
/// both sides' programs. With two it says nothing and writes them.
#[test]
fn one_tab_warns_and_exports() {
    for flip in FLIPS {
        for (tabs, warns) in [(1, true), (2, false)] {
            let project = ball().project(flip, tabs, 0.0);
            let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
            let case = format!("{flip:?}, {tabs} tabs");
            assert_eq!(errors(&built.findings), [], "{case}");
            assert_eq!(
                codes(&built.findings).contains(&"part_on_one_tab"),
                warns,
                "{case}: {:?}",
                built.findings.warnings
            );
            if warns {
                let warning = built
                    .findings
                    .warnings
                    .iter()
                    .find(|f| f.code.as_deref() == Some("part_on_one_tab"))
                    .unwrap();
                assert!(
                    warning.message.contains("is held in one place only")
                        && warning.message.contains("`Ball 1`"),
                    "{}",
                    warning.message
                );
            }
            assert!(
                built.programs.iter().any(|p| p.face == Some(Face::Top))
                    && built.programs.iter().any(|p| p.face == Some(Face::Bottom)),
                "{case}"
            );
        }
    }
}

/// Acceptance 202 through the checks: the fixture's operations in the
/// order cut say nothing; with the bottom's rough moved before the
/// top's finish the rough has the warning `side_order`, and the
/// project still builds, in the order cut.
#[test]
fn a_bottom_rough_listed_before_the_top_finish_warns() {
    let project = two_sided_project();
    assert!(!codes(&dc_job::project_checks(&project, &[])).contains(&"side_order"));
    let mut listed = project.clone();
    let rough = listed.operations.remove(3);
    assert_eq!(rough.id().as_str(), "o4");
    listed.operations.insert(2, rough);
    let checks = dc_job::project_checks(&listed, &[]);
    let said: Vec<_> = checks
        .warnings
        .iter()
        .filter(|f| f.code.as_deref() == Some("side_order"))
        .collect();
    let [warning] = &said[..] else {
        panic!("{:?}", checks.warnings);
    };
    assert_eq!(warning.op, Some(OperationId::new("o4")));
    assert!(
        warning.message.contains("the top side is always cut first"),
        "{}",
        warning.message
    );
    assert_eq!(errors(&checks), []);
}

/// The side length of a simulation cell, mm.
const CELL_MM: f64 = 0.5;

/// What the simulated stock says of a two-sided project: how many
/// pieces of at least `least` cells are left, after both sides' runs
/// are cut into a field a face. The runs are generated an operation at
/// a time, so a project the build refuses is cut all the same.
fn pieces(project: &Project, least: u32) -> usize {
    let (top, bottom) = faces(project);
    let turn = Turn::of(project).unwrap();
    let solid = Solid::new(&top, &bottom, &turn).unwrap();
    solid
        .pieces()
        .iter()
        .filter(|piece| piece.cells >= least)
        .count()
}

/// The stock of a two-sided project cut by both sides' runs, a field a
/// face (the top's, and the bottom's in its own frame), as [`pieces`]
/// cuts it.
fn faces(project: &Project) -> (Heightfield, Heightfield) {
    let mut runs: Vec<EmitOp> = Vec::new();
    for face in [Face::Top, Face::Bottom] {
        for op in project.operations.iter().filter(|op| op.face() == face) {
            let generated = dc_job::generate_operation(project, op.id());
            assert!(
                !generated.findings.has_errors(),
                "{:?}",
                generated.findings.errors
            );
            runs.extend(generated.runs);
        }
    }
    let plan = plan(project, &runs, &EstimateConfig::default()).expect("it plans");
    let board = plan.board(Board::Female).expect("the stock is cut").clone();
    let stock = &project.stock;
    let grid = Grid::of(stock.width_mm, stock.height_mm, CellSpec::CellMm(CELL_MM)).unwrap();
    let cut = |face: Face| {
        let uncut = Heightfield::uncut(grid, stock.thickness_mm.unwrap()).unwrap();
        match build(
            uncut,
            &board.face_runs(face),
            0,
            &mut |_, _| {},
            &mut |_| true,
        )
        .unwrap()
        {
            Outcome::Finished(field) => field,
            Outcome::Stopped => panic!("not told to stop"),
        }
    };
    (cut(Face::Top), cut(Face::Bottom))
}

/// Whether the simulated stock `solid` holds the model `instance` of
/// `project` as [`dc_cam::surface::holding`] means held: some cell of
/// its body (a cell whose middle is in its outline) is joined, by the
/// simulation's own rule for a piece, to a cell on the stock's border,
/// through cells in no other model's outline (no model is stock to pass
/// through: a part hanging only on its neighbour is not held).
fn held_in_the_solid(project: &Project, solid: &Solid<'_>, instance: &InstanceId) -> bool {
    let outlines: Vec<(bool, dc_geometry::Contour)> = project
        .instances
        .iter()
        .filter(|i| {
            project
                .definitions
                .get(&i.definition)
                .is_some_and(|d| d.model.is_some())
        })
        .flat_map(|i| {
            let own = i.id == *instance;
            project.definitions[&i.definition]
                .profiles
                .iter()
                .map(move |profile| {
                    let placed = i.transform.apply_polyline(profile).unwrap();
                    (own, dc_geometry::Contour::new(placed).unwrap())
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let grid = solid.grid();
    let (nx, ny) = (grid.nx(), grid.ny());
    let (mut own, mut other) = (Vec::new(), Vec::new());
    for j in 0..ny {
        for i in 0..nx {
            let centre = grid.centre(i, j);
            let in_own = outlines
                .iter()
                .any(|(is_own, c)| *is_own && c.contains_point(centre));
            let in_other = outlines
                .iter()
                .any(|(is_own, c)| !*is_own && c.contains_point(centre));
            own.push(in_own);
            other.push(in_other && !in_own);
        }
    }
    let index = |i: u32, j: u32| (j * nx + i) as usize;
    let mut seen = vec![false; (nx * ny) as usize];
    let mut stack: Vec<(u32, u32)> = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            if own[index(i, j)] && solid.span_mm(i, j).is_some() {
                seen[index(i, j)] = true;
                stack.push((i, j));
            }
        }
    }
    while let Some((i, j)) = stack.pop() {
        if i == 0 || j == 0 || i + 1 == nx || j + 1 == ny {
            return true;
        }
        let Some((top_mm, under_mm)) = solid.span_mm(i, j) else {
            continue;
        };
        for (ni, nj) in [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)] {
            let k = index(ni, nj);
            if seen[k] || other[k] {
                continue;
            }
            let joined = solid.span_mm(ni, nj).is_some_and(|(top, under)| {
                top.min(top_mm) - under.max(under_mm) >= dc_job::sim::OPEN_MM
            });
            if joined {
                seen[k] = true;
                stack.push((ni, nj));
            }
        }
    }
    false
}

/// `holding`, which is worked out from the project, against the
/// simulated stock, which is cut by the generated moves (S22: neither
/// reads the other; the first is what export asks). On each shape,
/// both ways the stock is turned over:
///
/// - with no tab and each side 2 mm past the edge line, past the
///   fillet a ball leaves there, `holding` says loose, and the
///   simulated stock is in two pieces: the block and the part;
/// - with the shape's tabs and the same cuts, `holding` says held in
///   that many places, and the stock is one piece;
/// - with no tab and each side 1 mm short, `holding` says a skin all
///   round, and the stock is one piece.
///
/// The spoon's Parallel passes are a tool apart, which changes what is
/// cut over it and nothing of what is cut round it.
#[test]
fn holding_and_the_simulated_stock_agree() {
    let started = Instant::now();
    for shape in three() {
        // A piece as large as a tenth of the model seen from above is
        // the model or the block, and no crumb of a ridge.
        let outline = shape.shape.outline();
        let area_mm2 = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum::<f64>()
            .abs()
            / 2.0;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a count of cells"
        )]
        let least = (area_mm2 / (CELL_MM * CELL_MM) / 10.0) as u32;
        for flip in FLIPS {
            for (tabs, past_edge_mm, held, in_pieces) in [
                (0, 2.0, false, 2),
                (shape.all_tabs(), 2.0, true, 1),
                (0, -1.0, true, 1),
            ] {
                let case = format!("{} {flip:?}, {tabs} tabs, {past_edge_mm} past", shape.name);
                let mut project = shape.project(flip, tabs, past_edge_mm);
                if shape.name == "spoon" {
                    for op in &mut project.operations {
                        if let Operation::SurfaceFinish(finish) = op {
                            finish.step_over_fraction = Some(1.0);
                        }
                    }
                }
                let holding = dc_cam::surface::holding(&project).unwrap();
                let [holding] = &holding[..] else {
                    panic!("{case}: {holding:?}");
                };
                assert_eq!(
                    holding.verdict != dc_cam::surface::Held::Loose,
                    held,
                    "{case}: {holding:?}"
                );
                let (top, bottom) = faces(&project);
                let turn = Turn::of(&project).unwrap();
                let solid = Solid::new(&top, &bottom, &turn).unwrap();
                let count = solid
                    .pieces()
                    .iter()
                    .filter(|piece| piece.cells >= least)
                    .count();
                assert_eq!(count, in_pieces, "{case}");
                if held {
                    assert!(
                        held_in_the_solid(&project, &solid, &InstanceId::new("i1")),
                        "{case}: held, but not in the simulated stock"
                    );
                }
                println!("{case}: {:.1?}", started.elapsed());
            }
        }
    }
    // Several models, and tabs that may point anywhere (S29's guard):
    // every model `holding` calls held is held in the simulated stock.
    for seed in 0..LAYOUTS {
        for flip in FLIPS {
            let case = format!("layout {seed}, {flip:?}");
            let project = layout(seed, flip);
            let holding = dc_cam::surface::holding(&project).unwrap();
            let (top, bottom) = faces(&project);
            let turn = Turn::of(&project).unwrap();
            let solid = Solid::new(&top, &bottom, &turn).unwrap();
            for held in &holding {
                let in_solid = held_in_the_solid(&project, &solid, &held.instance);
                println!(
                    "{case}: {} {:?}, in the solid {in_solid}",
                    held.name, held.verdict
                );
                if held.verdict != dc_cam::surface::Held::Loose {
                    assert!(
                        in_solid,
                        "{case}: `{}` is held ({:?}) but not in the simulated stock",
                        held.name, held.verdict
                    );
                }
            }
            println!("{case}: {:.1?}", started.elapsed());
        }
    }
}

/// How many layouts [`holding_and_the_simulated_stock_agree`] asks.
const LAYOUTS: u64 = 4;

/// Layout `seed` of S29's guard: two or three of the committed
/// fixture's six-cornered balls in a 90 × 70 × 26 mm stock turned over
/// by `flip`, none nearer another than 3 mm, each with some of the four
/// tabs the fixture gives a ball (a tab may point at a neighbour), and
/// the fixture's four surface operations naming them all, each 1 or 2 mm
/// past the edge line. Layout 0 is [`side_by_side`]'s pair, with a third
/// ball. The same seed is the same layout on every machine: the
/// positions and the tabs are drawn from a small linear congruential
/// generator, not from a library.
fn layout(seed: u64, flip: Flip) -> Project {
    let mut state = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let mut next = move |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % below
    };
    let mut project = two_sided_project();
    project.stock.width_mm = 90.0;
    project.stock.height_mm = 70.0;
    project.stock.sides = Sides::Two { flip };
    project.instances.truncate(1);
    project.operations.retain(|op| op.id().as_str() != "o1");
    let corners = project.model_tabs.clone();
    project.model_tabs.clear();
    // The balls' middles, 1 mm apart on a grid, the diamonds of radius
    // 10 mm 3 mm apart or more and 14 mm or more from the stock's edge.
    let mut middles: Vec<(f64, f64)> = if seed == 0 {
        vec![(30.0, 30.0), (47.0, 47.0)]
    } else {
        Vec::new()
    };
    let wanted = if seed == 0 {
        3
    } else {
        2 + usize::from(next(2) == 1)
    };
    let mut tries = 0;
    while middles.len() < wanted && tries < 10_000 {
        tries += 1;
        #[allow(clippy::cast_precision_loss, reason = "under 100")]
        let at = (14.0 + next(63) as f64, 14.0 + next(43) as f64);
        if middles
            .iter()
            .all(|m| (m.0 - at.0).abs() + (m.1 - at.1).abs() >= 23.0)
        {
            middles.push(at);
        }
    }
    assert_eq!(middles.len(), wanted, "layout {seed}");
    let mut targets = Vec::new();
    for (k, at) in middles.iter().enumerate() {
        let id = InstanceId::new(format!("i{}", k + 1));
        let mut ball = project.instances[0].clone();
        ball.id = id.clone();
        ball.name = format!("Ball {}", k + 1);
        ball.transform = Transform::translate(at.0, at.1);
        if k > 0 {
            project.instances.push(ball);
        } else {
            project.instances[0] = ball;
        }
        for tab in &corners {
            // Layout 0's first ball has all four, so that `tab1` points
            // at the second; its second ball has none.
            let keep = match (seed, k) {
                (0, 0) => true,
                (0, 1) => false,
                _ => next(5) < 3,
            };
            if keep {
                project.model_tabs.push(ModelTab {
                    id: TabId::new(format!("{}-{}", tab.id.as_str(), k + 1)),
                    instance: id.clone(),
                    ..tab.clone()
                });
            }
        }
        targets.push(id);
    }
    #[allow(clippy::cast_precision_loss, reason = "0 or 1")]
    let past_edge_mm = 1.0 + next(2) as f64;
    for op in &mut project.operations {
        match op {
            Operation::SurfaceRough(rough) => {
                rough.targets.clone_from(&targets);
                rough.past_edge_mm = past_edge_mm;
            }
            Operation::SurfaceFinish(finish) => {
                finish.targets.clone_from(&targets);
                finish.past_edge_mm = past_edge_mm;
                // A tool apart, which changes what is cut over the balls
                // and nothing of what is cut round them.
                finish.step_over_fraction = Some(1.0);
            }
            _ => {}
        }
    }
    let validation = dc_job::validation(&project);
    assert!(
        !validation.has_errors(),
        "layout {seed}: {:?}",
        validation.errors
    );
    project
}

/// Where the two disagree, by intent. With both sides stopping at the
/// edge line, a ball nose leaves a fillet of its tip's radius beside
/// the ball's upright edge (0.76 mm between the sides, slice 28), and
/// the simulated stock is one piece: the part hangs by that fin all
/// round. `holding` counts only what no cutter's tip may cut, which
/// there is nothing, and says loose: a fin is no hold to trust.
#[test]
fn a_fin_at_the_edge_line_holds_nothing() {
    let shape = ball();
    let project = shape.project(Flip::LeftToRight, 0, 0.0);
    let holding = dc_cam::surface::holding(&project).unwrap();
    assert_eq!(holding[0].verdict, dc_cam::surface::Held::Loose);
    assert_eq!(pieces(&project, 500), 1);
}

/// Surfacing both sides and cutting the part out with a tabbed Profile,
/// through the whole build. The committed fixture with no model tab,
/// each surface operation stopping 1 mm short of the edge line, leaves
/// a skin from 12 to 14 mm and exports. A Profile through the stock from
/// the bottom, after the bottom's surfaces, cuts the skin away: with no
/// tab the build has the error on that Profile and writes nothing; with
/// two tabs 16 mm high, which stand from 10 mm to the top face and so
/// through the skin, it writes both sides; with two 3 mm high, which
/// stand where the top side has already cut, it refuses again.
#[test]
fn a_tabbed_profile_through_a_skin_exports_and_an_untabbed_one_does_not() {
    use dc_project::{PlacedTab, Side, TabShape};
    let mut skin = six_cornered("grbl", 0);
    for op in &mut skin.operations {
        match op {
            Operation::SurfaceRough(rough) => rough.past_edge_mm = -1.0,
            Operation::SurfaceFinish(finish) => finish.past_edge_mm = -1.0,
            _ => {}
        }
    }
    let built = dc_job::build(&skin, ProgramSplit::ProjectDefault, DATE);
    assert_eq!(errors(&built.findings), [], "the skin holds");
    assert!(!built.programs.is_empty());

    let Some(Operation::Profile(sample)) = dc_project::test_support::sample_project()
        .operations
        .first()
        .cloned()
    else {
        panic!("the sample's first operation is a Profile");
    };
    let mut cut_out = skin.clone();
    cut_out
        .operations
        .push(Operation::Profile(dc_project::ProfileOp {
            id: OperationId::new("o6"),
            name: "Cut out".into(),
            targets: vec![InstanceId::new("i1")],
            side: Side::Outside,
            depth: Some(Depth::Mm(26.0)),
            tabs: None,
            face: Face::Bottom,
            ..sample
        }));
    let tabs = |height_mm: f64| {
        [("pt1", 5.0, 5.0), ("pt2", -5.0, -5.0)].map(|(id, x_mm, y_mm)| PlacedTab {
            id: TabId::new(id),
            instance: InstanceId::new("i1"),
            profile: 0,
            x_mm,
            y_mm,
            width_mm: 8.0,
            height_mm,
            shape: TabShape::Rect,
            holds_slug: Some(false),
            face: Face::Bottom,
        })
    };
    for (height_mm, holds) in [(None, false), (Some(16.0), true), (Some(3.0), false)] {
        let mut project = cut_out.clone();
        project.tabs = height_mm.map(|h| tabs(h).to_vec()).unwrap_or_default();
        let case = format!("tabs {height_mm:?}");
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        if holds {
            assert_eq!(errors(&built.findings), [], "{case}");
            assert!(
                !codes(&built.findings).contains(&"part_on_one_tab"),
                "{case}"
            );
            assert!(
                built.programs.iter().any(|p| p.face == Some(Face::Top))
                    && built.programs.iter().any(|p| p.face == Some(Face::Bottom)),
                "{case}"
            );
        } else {
            assert_loose(&built.findings, "o6", &case);
            assert!(built.programs.is_empty(), "{case}");
            let refused =
                dc_gcode::emit_programs(&project, &[], ProgramSplit::ProjectDefault, DATE);
            assert!(
                matches!(&refused, Err(ExportError::PartLoose { op, .. }) if op.as_str() == "o6"),
                "{case}: {refused:?}"
            );
        }
    }
}

/// The ball of [`ball`] in a block 100 × 100 × 26 mm, its centre at
/// (50, 50), with the two of its tabs that face each other (or none),
/// cut by the fixture's four surface operations 2 mm past the edge line,
/// past the fillet a ball nose leaves there, so that the simulated stock
/// is not joined by a fin: room round it for shapes the surface
/// operations do not reach.
fn ball_in_room(tabbed: bool) -> Project {
    let mut project = ball().project(Flip::LeftToRight, 4, 2.0);
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 100.0;
    project.instances[0].transform = Transform::translate(20.0, 20.0);
    let mut index = 0;
    project.model_tabs.retain(|_| {
        index += 1;
        tabbed && index % 2 == 1
    });
    project
}

/// Adds the closed outline `outline` to `project` as instance `name`.
fn draw(project: &mut Project, name: &str, outline: Polyline) {
    use dc_project::{DefinitionId, FeatureDefinition, FeatureInstance};
    let definition = FeatureDefinition {
        id: DefinitionId::new(format!("d-{name}")),
        name: name.into(),
        shape: None,
        profiles: vec![outline],
        model: None,
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new(name),
        definition: definition.id.clone(),
        transform: Transform::IDENTITY,
        name: name.into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
}

/// A Profile `id` through the stock from `face`, outside, of `target`.
fn cut_out(id: &str, face: Face, target: &str) -> Operation {
    let Some(Operation::Profile(sample)) = dc_project::test_support::sample_project()
        .operations
        .first()
        .cloned()
    else {
        panic!("the sample's first operation is a Profile");
    };
    Operation::Profile(dc_project::ProfileOp {
        id: OperationId::new(id),
        name: id.into(),
        targets: vec![InstanceId::new(target)],
        side: dc_project::Side::Outside,
        depth: Some(Depth::Mm(26.0)),
        tabs: None,
        face,
        ..sample
    })
}

/// A Pocket `id` through the stock from `face` of `target`.
fn pocket_through(id: &str, face: Face, target: &str) -> Operation {
    Operation::Pocket(dc_project::PocketOp {
        id: OperationId::new(id),
        name: id.into(),
        targets: vec![InstanceId::new(target)],
        depth: Some(Depth::Mm(26.0)),
        face,
        ..dc_project::test_support::sample_pocket()
    })
}

/// Open question 8 closed, through the pipeline and against the
/// simulated stock. Operations that name no model are counted wherever
/// they cut: a drawn rectangle round the tabbed ball profiled through
/// with no tab frees the island the ball is held in (an error on that
/// Profile, nothing written, and the simulated stock in two pieces);
/// with two tabs of the Profile's own it exports and is one piece. A
/// through Pocket and a through Profile of rectangles that cross the
/// two model tabs' bars, and a Drill through both bars, each leave the
/// ball loose, a piece of its own in the simulated stock. A Pocket in a
/// far corner changes nothing.
#[test]
fn cuts_that_name_no_model_are_counted_on_every_path() {
    use dc_project::{DrillOp, PlacedTab, TabShape};
    let started = Instant::now();
    let held = ball_in_room(true);
    // Each case, the operation that frees the ball, and how many pieces
    // the simulated stock is in.
    let mut cases: Vec<(&str, Project, Option<&str>, usize)> = Vec::new();

    let mut frame = held.clone();
    draw(
        &mut frame,
        "frame",
        Polyline::rect(Point::new(15.0, 15.0), 70.0, 70.0),
    );
    frame.operations.push(cut_out("o6", Face::Top, "frame"));
    cases.push(("a frame cut out", frame.clone(), Some("o6"), 2));
    frame.tabs = [Point::new(50.0, 15.0), Point::new(50.0, 85.0)]
        .iter()
        .enumerate()
        .map(|(index, at)| PlacedTab {
            id: TabId::new(format!("f{index}")),
            instance: InstanceId::new("frame"),
            profile: 0,
            x_mm: at.x,
            y_mm: at.y,
            width_mm: 8.0,
            height_mm: 3.0,
            shape: TabShape::Rect,
            holds_slug: Some(false),
            face: Face::Top,
        })
        .collect();
    cases.push(("a frame cut out with tabs", frame, None, 1));

    let mut across = held.clone();
    draw(
        &mut across,
        "east",
        Polyline::rect(Point::new(63.0, 20.0), 12.0, 60.0),
    );
    draw(
        &mut across,
        "west",
        Polyline::rect(Point::new(22.0, 20.0), 12.0, 60.0),
    );
    across
        .operations
        .push(pocket_through("o6", Face::Top, "east"));
    across.operations.push(cut_out("o7", Face::Bottom, "west"));
    // The ball, the block, and the slug the Profile cuts out.
    cases.push(("cuts across both tabs", across, Some("o7"), 3));

    let mut drilled = held.clone();
    let mut holes = Vec::new();
    // Three holes across each bar, 14 mm out from the ball's centre: the
    // bar and whatever the surface operations' passes leave beside it.
    for (index, tab) in held.model_tabs.iter().enumerate() {
        let angle = (tab.y_mm - 30.0).atan2(tab.x_mm - 30.0);
        let (out, across) = ((angle.cos(), angle.sin()), (-angle.sin(), angle.cos()));
        for (k, by_mm) in [-3.5, 0.0, 3.5].into_iter().enumerate() {
            let name = format!("hole{index}{k}");
            let at = Point::new(
                50.0 + 14.0 * out.0 + by_mm * across.0,
                50.0 + 14.0 * out.1 + by_mm * across.1,
            );
            draw(&mut drilled, &name, Polyline::circle(at, 1.0));
            holes.push(InstanceId::new(name));
        }
    }
    drilled.operations.push(Operation::Drill(DrillOp {
        id: OperationId::new("o6"),
        name: "o6".into(),
        targets: holes,
        depth: Some(Depth::Mm(26.0)),
        face: Face::Top,
        allow_tool_wider_than_hole: true,
        ..dc_project::test_support::sample_drill()
    }));
    // Cut from the top, while the stock below the edge line holds the
    // ball; the bottom's rough frees it.
    cases.push(("a drill through both tabs", drilled, Some("o4"), 2));

    let mut far = held.clone();
    draw(
        &mut far,
        "far",
        Polyline::rect(Point::new(82.0, 82.0), 8.0, 8.0),
    );
    far.operations
        .push(pocket_through("o6", Face::Bottom, "far"));
    cases.push(("a pocket far away", far, None, 1));

    for (case, project, frees, in_pieces) in &cases {
        let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
        match frees {
            Some(op) => {
                assert_loose(&built.findings, op, case);
                assert!(built.programs.is_empty(), "{case}");
                let refused =
                    dc_gcode::emit_programs(project, &[], ProgramSplit::ProjectDefault, DATE);
                assert!(
                    matches!(&refused, Err(ExportError::PartLoose { op: on, .. }) if on.as_str() == *op),
                    "{case}: {refused:?}"
                );
                let refused = dc_gcode::emit(project, &[], DATE);
                assert!(
                    matches!(&refused, Err(ExportError::PartLoose { op: on, .. }) if on.as_str() == *op),
                    "{case}: {refused:?}"
                );
                assert_loose(&dc_job::project_checks(project, &[]), op, case);
                let finished = dc_job::finish(
                    project,
                    &[],
                    ProgramSplit::ProjectDefault,
                    DATE,
                    &EstimateConfig::default(),
                );
                assert_loose(&finished.findings, op, case);
                assert!(finished.programs.is_empty(), "{case}");
                if *case == "a frame cut out" {
                    for face in [Face::Top, Face::Bottom] {
                        let built = dc_job::build_setup(
                            project,
                            ProgramSplit::ProjectDefault,
                            DATE,
                            None,
                            Some(face),
                        );
                        assert_loose(&built.findings, op, case);
                        assert!(built.programs.is_empty(), "{case}");
                    }
                    let built = dc_job::build_board(
                        project,
                        ProgramSplit::ProjectDefault,
                        DATE,
                        Some(Board::Female),
                    );
                    assert_loose(&built.findings, op, case);
                    assert!(built.programs.is_empty(), "{case}");
                }
            }
            None => {
                assert_eq!(errors(&built.findings), [], "{case}");
                assert!(
                    built.programs.iter().any(|p| p.face == Some(Face::Top))
                        && built.programs.iter().any(|p| p.face == Some(Face::Bottom)),
                    "{case}"
                );
            }
        }
        // A tenth of the ball's area, in cells.
        assert_eq!(pieces(project, 125), *in_pieces, "{case}");
        println!("{case}: {:.1?}", started.elapsed());
    }
}

/// Two balls in one stock, each with its four tabs, cut by one rough
/// and one finish a side that name both, each 2 mm past the edge line
/// (slice 29's unverified case: several tabbed models in one
/// operation), the second ball 50 mm right of and above the first, so
/// that no tab's bar points at the other ball. The surface rides over
/// every tab of either model: the whole build exports on both sides,
/// the safety pass having held every written move out of all eight
/// tabs' bodies (S29's second half), and the simulated stock is one
/// piece. Each model is asked of on its own: with the second ball's
/// tabs taken away it alone is loose, the error names it and not the
/// first, and the simulated stock is in two pieces.
///
/// Side by side, where the first ball's tab points at the second, is
/// `a_tab_aimed_at_a_neighbour_holds_neither_and_stands`.
#[test]
fn several_tabbed_models_in_one_operation_are_each_held() {
    let shape = ball();
    // A piece as large as a tenth of a ball seen from above.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a count of cells"
    )]
    let least = (std::f64::consts::PI * 100.0 / (CELL_MM * CELL_MM) / 10.0) as u32;
    let two_balls = |flip: Flip, second_at: Point, stock: (f64, f64)| {
        // 2 mm past the edge line, past the fillet a ball nose leaves
        // beside the ball (`holding_and_the_simulated_stock_agree`).
        let mut project = shape.project(flip, shape.all_tabs(), 2.0);
        project.stock.width_mm = stock.0;
        project.stock.height_mm = stock.1;
        let mut second = project.instances[0].clone();
        second.id = InstanceId::new("i9");
        second.name = "Ball 2".into();
        second.transform = Transform::translate(second_at.x, second_at.y);
        project.instances.push(second);
        let tabs: Vec<ModelTab> = project
            .model_tabs
            .iter()
            .enumerate()
            .map(|(k, tab)| ModelTab {
                id: TabId::new(format!("tab{}", k + 5)),
                instance: InstanceId::new("i9"),
                ..tab.clone()
            })
            .collect();
        project.model_tabs.extend(tabs);
        for op in &mut project.operations {
            match op {
                Operation::SurfaceRough(rough) => rough.targets.push(InstanceId::new("i9")),
                Operation::SurfaceFinish(finish) => finish.targets.push(InstanceId::new("i9")),
                _ => {}
            }
        }
        let validation = dc_job::validation(&project);
        assert!(!validation.has_errors(), "{:?}", validation.errors);
        project
    };
    let verdicts = |project: &Project| -> Vec<(String, dc_cam::surface::Held)> {
        dc_cam::surface::holding(project)
            .unwrap()
            .into_iter()
            .map(|held| (held.instance.as_str().to_owned(), held.verdict))
            .collect()
    };
    let places = |n| dc_cam::surface::Held::Places(n);
    {
        let flip = Flip::LeftToRight;
        let case = format!("two balls apart, {flip:?}");
        let project = two_balls(flip, Point::new(50.0, 50.0), (100.0, 100.0));
        assert_eq!(
            verdicts(&project),
            [("i1".to_owned(), places(4)), ("i9".to_owned(), places(4))],
            "{case}"
        );
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert_eq!(errors(&built.findings), [], "{case}");
        for face in [Face::Top, Face::Bottom] {
            assert!(
                built.programs.iter().any(|p| p.face == Some(face)),
                "{case}: no {} program",
                face.as_str()
            );
        }
        assert_eq!(pieces(&project, least), 1, "{case}");

        let mut one_held = project.clone();
        one_held
            .model_tabs
            .retain(|tab| tab.instance.as_str() == "i1");
        assert_eq!(
            verdicts(&one_held),
            [
                ("i1".to_owned(), places(4)),
                ("i9".to_owned(), dc_cam::surface::Held::Loose)
            ],
            "{case}"
        );
        let checks = dc_job::project_checks(&one_held, &[]);
        let found = errors(&checks);
        let [(Some(_), message)] = &found[..] else {
            panic!("{case}: {found:?}");
        };
        assert!(
            message.contains("this cut would leave `Ball 2` loose"),
            "{case}: {message}"
        );
        assert!(!message.contains("`Ball 1`"), "{case}: {message}");
        assert_eq!(pieces(&one_held, least), 2, "{case}");
    }
}

/// Two of the committed fixture's six-cornered balls side by side in a
/// 90 × 90 × 26 mm stock turned over by `flip`, both named by the four
/// surface operations (each 2 mm past the edge line, so that the two
/// sides' cuts overlap) and no other operation: `Ball 1` (`i1`) where
/// the fixture has it, at (30, 30), with its four tabs; `Ball 2` (`i9`)
/// at (47, 47), with none. `tab1`, at the middle of `Ball 1`'s edge that
/// faces up and right, is aimed square at `Ball 2`'s nearest edge,
/// 9.9 mm away: its bar ([`TAB1`]) runs from the one ball to the other.
/// The rings round the two balls overlap, so no uncut stock is between
/// them.
fn side_by_side(flip: Flip) -> Project {
    let mut project = two_sided_project();
    project.stock.width_mm = 90.0;
    project.stock.height_mm = 90.0;
    project.stock.sides = Sides::Two { flip };
    project.instances.truncate(1);
    project.operations.retain(|op| op.id().as_str() != "o1");
    let mut second = project.instances[0].clone();
    second.id = InstanceId::new("i9");
    second.name = "Ball 2".into();
    second.transform = Transform::translate(47.0, 47.0);
    project.instances.push(second);
    for op in &mut project.operations {
        match op {
            Operation::SurfaceRough(rough) => {
                rough.targets.push(InstanceId::new("i9"));
                rough.past_edge_mm = 2.0;
            }
            Operation::SurfaceFinish(finish) => {
                finish.targets.push(InstanceId::new("i9"));
                finish.past_edge_mm = 2.0;
            }
            _ => {}
        }
    }
    let validation = dc_job::validation(&project);
    assert!(!validation.has_errors(), "{:?}", validation.errors);
    project
}

/// `tab1` of [`side_by_side`]'s `Ball 1` in project space: the middle of
/// its chord, outward, half its width, where it meets `Ball 2` along
/// that way, and its bottom and top (the edge line, 13 mm, ∓ 3), mm.
struct Bar {
    origin: Point,
    out: (f64, f64),
    half_width_mm: f64,
    meets_mm: f64,
    bottom_z_mm: f64,
    top_z_mm: f64,
}

const TAB1: Bar = Bar {
    origin: Point { x: 35.0, y: 35.0 },
    out: (
        std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ),
    half_width_mm: 3.0,
    // From x + y = 70 to `Ball 2`'s edge at x + y = 84.
    meets_mm: 14.0 * std::f64::consts::FRAC_1_SQRT_2,
    bottom_z_mm: 10.0,
    top_z_mm: 16.0,
};

impl Bar {
    /// Points inside the bar's body between the balls, `inset_mm` in
    /// from each of its sides and ends, in project space.
    fn inside(&self, inset_mm: f64) -> Vec<Point> {
        let mut points = Vec::new();
        let (along, across) = (
            self.meets_mm - 2.0 * inset_mm,
            self.half_width_mm - inset_mm,
        );
        for a in 0..=20 {
            for b in -6..=6 {
                let (o, c) = (
                    inset_mm + along * f64::from(a) / 20.0,
                    across * f64::from(b) / 6.0,
                );
                points.push(Point::new(
                    self.origin.x + o * self.out.0 + c * self.out.1,
                    self.origin.y + o * self.out.1 - c * self.out.0,
                ));
            }
        }
        points
    }

    /// True when the project point `p` is inside the bar between the
    /// balls, `inset_mm` in from its sides and ends.
    fn holds(&self, p: Point, inset_mm: f64) -> bool {
        let (dx, dy) = (p.x - self.origin.x, p.y - self.origin.y);
        let outward = dx * self.out.0 + dy * self.out.1;
        let across = dx * self.out.1 - dy * self.out.0;
        outward >= inset_mm
            && outward <= self.meets_mm - inset_mm
            && across.abs() <= self.half_width_mm - inset_mm
    }
}

/// The cutting moves of the generated runs of every enabled operation of
/// `project` whose tip is in `bar`'s body (a hundredth of a millimetre
/// in), each as (operation, project point): a top side tip under the
/// bar's top, a bottom side tip, turned back to project space, over its
/// bottom. Moves are read every 0.1 mm.
fn into_the_bar(project: &Project, bar: &Bar) -> Vec<(String, dc_geometry::Point3)> {
    let turn = Turn::of(project).unwrap();
    let mut found = Vec::new();
    for op in project.operations.iter().filter(|op| op.enabled()) {
        let generated = dc_job::generate_operation(project, op.id());
        assert!(
            !generated.findings.has_errors(),
            "{:?}",
            generated.findings.errors
        );
        let face = op.face();
        for run in &generated.runs {
            let mut from: Option<dc_geometry::Point3> = None;
            for mv in &run.toolpath.moves {
                let start = from.unwrap_or(mv.to);
                from = Some(mv.to);
                if matches!(mv.kind, dc_cam::MoveKind::Rapid) {
                    continue;
                }
                let to = mv.to;
                let length_mm = (to.x - start.x).hypot(to.y - start.y);
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a count of steps"
                )]
                let steps = (length_mm / 0.1).ceil().max(1.0) as u32;
                for step in 0..=steps {
                    let t = f64::from(step) / f64::from(steps);
                    let at = dc_geometry::Point3::new(
                        start.x + (to.x - start.x) * t,
                        start.y + (to.y - start.y) * t,
                        start.z + (to.z - start.z) * t,
                    );
                    let (p, inside) = match face {
                        Face::Top => (at, at.z < bar.top_z_mm - 0.01),
                        Face::Bottom => {
                            let p = turn.point3(at);
                            (p, p.z > bar.bottom_z_mm + 0.01)
                        }
                    };
                    if inside && bar.holds(Point::new(p.x, p.y), 0.01) {
                        found.push((op.id().as_str().to_owned(), p));
                        break;
                    }
                }
            }
        }
    }
    found
}

/// S29 with two models side by side in one operation, `tab1` of the
/// first aimed at the second (the 7.7 exit audit's open case; the
/// functional spec's capability 163: a tab belongs to its model and
/// holds that model). On both flips:
///
/// - `holding` says `Ball 2`, which has no tab of its own and no skin,
///   is loose, and the checks put the error on it alone; `tab1` holds
///   neither ball (`Ball 1` is held in three places), so its bar does
///   not run on past `Ball 2` to hold it from the far side;
/// - every surface operation leaves `tab1`'s bar standing all the way
///   to `Ball 2`: the levels each rough clears, which the safety pass
///   holds a written rough to, are clear of it below its top, and no
///   generated cutting move's tip is in it (a by-area rough cuts each
///   target apart, and the second's ring crossed the first's tab);
/// - the simulated stock agrees: `Ball 1` is joined to the stock's
///   border, `Ball 2` only through `Ball 1`.
#[test]
fn a_tab_aimed_at_a_neighbour_holds_neither_and_stands() {
    let started = Instant::now();
    let places = dc_cam::surface::Held::Places;
    for flip in FLIPS {
        let case = format!("side by side, {flip:?}");
        let project = side_by_side(flip);
        let verdicts: Vec<(String, dc_cam::surface::Held)> = dc_cam::surface::holding(&project)
            .unwrap()
            .into_iter()
            .map(|held| (held.instance.as_str().to_owned(), held.verdict))
            .collect();
        assert_eq!(
            verdicts,
            [
                ("i1".to_owned(), places(3)),
                ("i9".to_owned(), dc_cam::surface::Held::Loose)
            ],
            "{case}"
        );
        let checks = dc_job::project_checks(&project, &[]);
        let found = errors(&checks);
        let [(Some(_), message)] = &found[..] else {
            panic!("{case}: {found:?}");
        };
        assert!(
            message.contains("this cut would leave `Ball 2` loose"),
            "{case}: {message}"
        );

        // What the safety pass holds each rough to.
        let turn = Turn::of(&project).unwrap();
        for (id, face) in [("o2", Face::Top), ("o4", Face::Bottom)] {
            let view = project.on_side(face).unwrap();
            let Some(Operation::SurfaceRough(rough)) =
                view.operations.iter().find(|op| op.id().as_str() == id)
            else {
                panic!("{case}: no rough {id}");
            };
            let areas = dc_cam::surface::surface_rough_areas(&view, rough).unwrap();
            assert!(!areas.is_empty(), "{case}: {id} clears nothing");
            for area in areas.iter().filter(|a| a.z_mm < TAB1.top_z_mm - 0.01) {
                for p in TAB1.inside(0.05) {
                    let seen = match face {
                        Face::Top => p,
                        Face::Bottom => turn.point(p),
                    };
                    assert!(
                        !area.regions.iter().any(|r| r.contains_point(seen)),
                        "{case}: {id} may clear tab1's bar at {p:?}, level {}",
                        area.z_mm
                    );
                }
            }
        }
        let entered = into_the_bar(&project, &TAB1);
        assert_eq!(entered, [], "{case}");

        let (top, bottom) = faces(&project);
        let solid = Solid::new(&top, &bottom, &turn).unwrap();
        assert!(
            held_in_the_solid(&project, &solid, &InstanceId::new("i1")),
            "{case}"
        );
        assert!(
            !held_in_the_solid(&project, &solid, &InstanceId::new("i9")),
            "{case}"
        );
        println!("{case}: {:.1?}", started.elapsed());
    }
}

/// The side-by-side pair written on three post-processors, through the
/// safety pass (S23 to S25 and S29 on every written move): with `Ball 2`
/// untabbed nothing is written for either side, with three tabs of its
/// own that point away from `Ball 1` both sides are written, and no
/// generated cutting move is in `tab1`'s bar.
#[test]
fn side_by_side_models_are_written_only_when_each_is_held() {
    let started = Instant::now();
    for (post, flip) in [
        ("grblhal", Flip::LeftToRight),
        ("linuxcnc", Flip::FrontToBack),
        ("mach3", Flip::LeftToRight),
    ] {
        let case = format!("side by side on {post}, {flip:?}");
        let mut project = side_by_side(flip);
        project.post_processor = PostProcessorRef::latest(post).unwrap();
        // A tool apart, which changes what is cut over the balls and
        // nothing of what is cut round them.
        for op in &mut project.operations {
            if let Operation::SurfaceFinish(finish) = op {
                finish.step_over_fraction = Some(1.0);
            }
        }
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(built.programs.is_empty(), "{case}: wrote a loose part");
        assert!(
            errors(&built.findings)
                .iter()
                .any(|(_, m)| m.contains("this cut would leave `Ball 2` loose")),
            "{case}: {:?}",
            errors(&built.findings)
        );

        let away: Vec<ModelTab> = project
            .model_tabs
            .iter()
            .filter(|tab| tab.id.as_str() != "tab3")
            .map(|tab| ModelTab {
                id: TabId::new(format!("{}b", tab.id.as_str())),
                instance: InstanceId::new("i9"),
                ..tab.clone()
            })
            .collect();
        project.model_tabs.extend(away);
        let places = dc_cam::surface::Held::Places;
        let verdicts: Vec<dc_cam::surface::Held> = dc_cam::surface::holding(&project)
            .unwrap()
            .into_iter()
            .map(|held| held.verdict)
            .collect();
        assert_eq!(verdicts, [places(3), places(3)], "{case}");
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert_eq!(errors(&built.findings), [], "{case}");
        for face in [Face::Top, Face::Bottom] {
            assert!(
                built.programs.iter().any(|p| p.face == Some(face)),
                "{case}: no {} program",
                face.as_str()
            );
        }
        assert_eq!(into_the_bar(&project, &TAB1), [], "{case}");
        println!("{case}: {:.1?}", started.elapsed());
    }
}
