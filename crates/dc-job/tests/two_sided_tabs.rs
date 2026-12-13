// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tabs on drawn shapes in a two-sided project, on written programs
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 233–237,
//! acceptance 258–262; slice 65): a tab on a drawn shape is a model tab
//! of the shape, centred in the stock's thickness, and every Profile of
//! either side that cuts the outline leaves it, each up to the tab's
//! face as seen from its own side.
//!
//! The evidence is read from the programs alone. An independent sampler
//! parses each side's G-code, brings the bottom's moves back to project
//! space through `Turn` (the one mirror), sweeps a flat end mill along
//! every move, and asks of points across each tab whether any move took
//! them away. It knows nothing of how a generator lays a tab.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test code reports failure by panicking; a sampler's step counts are small"
)]

mod common;

use dc_gcode::parse::{MachineMove, MotionKind};
use dc_gcode::transform::MachineTransform;
use dc_geometry::{Point, Point3, Polyline, Transform, Vertex};
use dc_job::twins::copy_to_other_side;
use dc_job::{Program, ProgramSplit};
use dc_project::test_support::sample_project;
use dc_project::{
    DefinitionId, Depth, Face, FeatureDefinition, FeatureInstance, Flip, InstanceId, ModelTab,
    Operation, OperationId, PlacedTab, PocketOp, PostProcessorRef, ProfileOp, Project, Side, Sides,
    Stock, TabId, TabPlacement, TabShape, TabSpec, Turn,
};

use common::DATE;

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];
/// The stock's thickness, mm, as in the maintainer's test of 2026-12-13.
const T_MM: f64 = 12.0;
/// Every Profile's through-cut allowance, mm, as in that test.
const ALLOWANCE_MM: f64 = 0.15;
/// A default tab's width, mm.
const WIDTH_MM: f64 = 8.0;
/// How much thicker than asked a tab may be left, mm: the programs'
/// rounding is a thousandth of a millimetre.
const THICKER_MM: f64 = 0.01;
/// How much longer than asked a tab may be left along a straight tool
/// path, mm: a rectangular tab's cutter lifts over its width and its
/// diameter, which leaves the width exactly; this covers the arc chords
/// the sampler draws and the programs' rounding.
const LONGER_MM: f64 = 0.1;

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// Where a test tab stands on a part, in the part's own coordinates: the
/// outline, the point, the outline's direction there and the direction
/// across it away from the part's material, towards the cut.
#[derive(Clone, Copy)]
struct TabAt {
    profile: usize,
    at: (f64, f64),
    along: (f64, f64),
    away: (f64, f64),
}

/// A generated part: an instance id, where its definition is placed, its
/// outlines and its tabs.
struct Part {
    id: &'static str,
    at: (f64, f64),
    profiles: Vec<Polyline>,
    tabs: Vec<TabAt>,
}

/// `tan(22.5°)`: the bulge of a quarter circle.
const QUARTER: f64 = 0.414_213_562_373_095_1;

/// A rectangle `w × h` with its corner at `(x, y)`, counter-clockwise.
fn rect(x: f64, y: f64, w: f64, h: f64) -> Polyline {
    Polyline::new(
        vec![
            Vertex::new(x, y, 0.0),
            Vertex::new(x + w, y, 0.0),
            Vertex::new(x + w, y + h, 0.0),
            Vertex::new(x, y + h, 0.0),
        ],
        true,
    )
}

/// The edges' middles of a `w × h` rectangle at the origin, as tabs on
/// its outer outline, `profile`.
fn edge_middles(profile: usize, w: f64, h: f64) -> Vec<TabAt> {
    vec![
        TabAt {
            profile,
            at: (w / 2.0, 0.0),
            along: (1.0, 0.0),
            away: (0.0, -1.0),
        },
        TabAt {
            profile,
            at: (w, h / 2.0),
            along: (0.0, 1.0),
            away: (1.0, 0.0),
        },
        TabAt {
            profile,
            at: (w / 2.0, h),
            along: (-1.0, 0.0),
            away: (0.0, 1.0),
        },
        TabAt {
            profile,
            at: (0.0, h / 2.0),
            along: (0.0, -1.0),
            away: (-1.0, 0.0),
        },
    ]
}

/// The three parts of acceptance 258: a 60 × 40 rectangle with 6 mm
/// round corners, a 60 × 40 rectangle with a 30 × 16 hole (a tab on the
/// hole's edge too, holding the slug), and a 16 × 12 rectangle whose
/// outline is short (two tabs).
fn parts() -> Vec<Part> {
    let rounded = Polyline::new(
        vec![
            Vertex::new(6.0, 0.0, 0.0),
            Vertex::new(54.0, 0.0, QUARTER),
            Vertex::new(60.0, 6.0, 0.0),
            Vertex::new(60.0, 34.0, QUARTER),
            Vertex::new(54.0, 40.0, 0.0),
            Vertex::new(6.0, 40.0, QUARTER),
            Vertex::new(0.0, 34.0, 0.0),
            Vertex::new(0.0, 6.0, QUARTER),
        ],
        true,
    );
    let mut holed = edge_middles(0, 60.0, 40.0);
    holed.push(TabAt {
        profile: 1,
        at: (30.0, 12.0),
        along: (1.0, 0.0),
        away: (0.0, 1.0),
    });
    let small = edge_middles(0, 16.0, 12.0).into_iter().step_by(2).collect();
    vec![
        Part {
            id: "i1",
            at: (12.0, 12.0),
            profiles: vec![rounded],
            tabs: edge_middles(0, 60.0, 40.0),
        },
        Part {
            id: "i2",
            at: (90.0, 12.0),
            profiles: vec![rect(0.0, 0.0, 60.0, 40.0), rect(15.0, 12.0, 30.0, 16.0)],
            tabs: holed,
        },
        Part {
            id: "i3",
            at: (12.0, 70.0),
            profiles: vec![rect(0.0, 0.0, 16.0, 12.0)],
            tabs: small,
        },
    ]
}

/// A two-sided stock 170 × 100 × 12 mm turned over by `flip`, with the
/// three parts drawn and their tabs placed at the default size, a 6.35
/// mm end mill, and no operation.
fn drawn(flip: Flip) -> Project {
    let mut project = sample_project();
    project.stock = Stock {
        width_mm: 170.0,
        height_mm: 100.0,
        thickness_mm: Some(T_MM),
        sides: Sides::Two { flip },
    };
    project.operations.clear();
    project.definitions.clear();
    project.instances.clear();
    project.tabs.clear();
    let thickness_mm = dc_project::shape_tab_thickness_mm(&project.stock);
    let mut n = 0;
    for part in parts() {
        let definition = DefinitionId::new(format!("d{}", part.id));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("Part {}", part.id),
                shape: None,
                profiles: part.profiles.clone(),
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: InstanceId::new(part.id),
            definition,
            transform: Transform::translate(part.at.0, part.at.1),
            name: format!("Part {}", part.id),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
        for tab in &part.tabs {
            n += 1;
            project.model_tabs.push(ModelTab {
                id: TabId::new(format!("tab{n}")),
                instance: InstanceId::new(part.id),
                profile: tab.profile,
                x_mm: tab.at.0,
                y_mm: tab.at.1,
                width_mm: WIDTH_MM,
                thickness_mm,
                shape: TabShape::Rect,
            });
        }
    }
    project
}

/// The sample's Profile as `id` on `face`, Outside round the three
/// parts, `depth`, no tab request.
fn profile(id: &str, face: Face, depth: Depth) -> ProfileOp {
    let Some(Operation::Profile(mut p)) = sample_project().operations.into_iter().next() else {
        panic!("the sample starts with a Profile");
    };
    p.id = op(id);
    p.name = format!("Cut out {id}");
    p.face = face;
    p.side = Side::Outside;
    p.targets = ["i1", "i2", "i3"].map(InstanceId::new).to_vec();
    p.depth = Some(depth);
    p.through_cut_allowance_mm = ALLOWANCE_MM;
    p.tabs = None;
    p
}

/// The parts cut out by twin Profiles *To the middle*, the bottom's made
/// by *Copy to the other side*.
fn twins(flip: Flip) -> Project {
    let mut base = drawn(flip);
    base.operations = vec![Operation::Profile(profile("o1", Face::Top, Depth::Middle))];
    copy_to_other_side(&base, &op("o1"), true).unwrap().0
}

/// `project` with `post`.
fn on(project: &Project, post: &str) -> Project {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    project
}

/// What `build` writes for `project` on `post`: no error, no part loose
/// and no tab that nothing crosses.
fn programs(project: &Project, post: &str) -> Vec<Program> {
    let built = dc_job::build(&on(project, post), ProgramSplit::ProjectDefault, DATE);
    assert!(
        !built.findings.has_errors(),
        "{post}: {:?}",
        built.findings.errors
    );
    for code in [
        "tab_not_crossed",
        "part_on_one_tab",
        "tab_request_two_sided",
    ] {
        assert!(
            !built
                .findings
                .warnings
                .iter()
                .any(|w| w.code.as_deref() == Some(code)),
            "{post}: {code} in {:?}",
            built.findings.warnings
        );
    }
    assert!(!built.programs.is_empty(), "{post}: no program");
    built.programs
}

// ── The sampler ──

/// A move of the cutter's tip, mm, in the frame of the side that cuts
/// it: the stock as that side's machine has it, Z up from its bed.
type Segment = [Point3; 2];

/// One program's moves, with the turn that takes a point of project
/// space into its frame (`None` for the top side, whose frame is project
/// space). The cutter comes down from above in its own frame.
struct Cuts {
    turn: Option<Turn>,
    segments: Vec<Segment>,
}

/// The centre of an arc of `mv`, machine XY: its start plus I and J, or
/// for an R arc the centre on the chord's right for G2 and its left for
/// G3 (the other side for a negative R).
fn arc_centre(mv: &MachineMove, from: Point, to: Point) -> Point {
    if let Some(r) = mv.arc.r {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let chord = dx.hypot(dy);
        let h = (r * r - chord * chord / 4.0).max(0.0).sqrt();
        let (mx, my) = (from.x + dx / 2.0, from.y + dy / 2.0);
        let (ux, uy) = (-dy / chord, dx / chord);
        let left = (mv.kind == MotionKind::ArcCcw) == (r > 0.0);
        let side = if left { h } else { -h };
        return Point::new(mx + ux * side, my + uy * side);
    }
    Point::new(
        from.x + mv.arc.i.unwrap_or(0.0),
        from.y + mv.arc.j.unwrap_or(0.0),
    )
}

/// Every move of `program` as straight pieces of the tip's path in its
/// side's frame: arcs split into chords of at most 0.05 mm of arc. A
/// point of the stock is taken into the bottom side's frame by `Turn`,
/// the one mirror, and never by a formula of this test's.
fn cuts(project: &Project, program: &Program) -> Cuts {
    let resolved = project.post_processor.resolve().expect("bundled");
    let transform = MachineTransform::new(project, &resolved).expect("a transform");
    let model = dc_gcode::CycleModel::of(&resolved);
    let moves = dc_gcode::parse_motion_with(&program.text, &model).expect("the program parses");
    let turn = (program.face == Some(Face::Bottom)).then(|| Turn::of(project).expect("two sides"));
    let place = |p: Point3, mv: &MachineMove| transform.to_project(p, mv.units);
    let mut out = Vec::new();
    for mv in &moves {
        let (Some(fx), Some(fy), Some(fz), Some(tx), Some(ty), Some(tz)) =
            (mv.from.x, mv.from.y, mv.from.z, mv.to.x, mv.to.y, mv.to.z)
        else {
            continue;
        };
        match mv.kind {
            MotionKind::Rapid | MotionKind::Linear => out.push([
                place(Point3::new(fx, fy, fz), mv),
                place(Point3::new(tx, ty, tz), mv),
            ]),
            MotionKind::ArcCw | MotionKind::ArcCcw => {
                let (from, to) = (Point::new(fx, fy), Point::new(tx, ty));
                let c = arc_centre(mv, from, to);
                let radius = (from.x - c.x).hypot(from.y - c.y);
                let a0 = (from.y - c.y).atan2(from.x - c.x);
                let a1 = (to.y - c.y).atan2(to.x - c.x);
                let tau = std::f64::consts::TAU;
                let mut sweep = a1 - a0;
                if mv.kind == MotionKind::ArcCcw {
                    if sweep <= 1e-12 {
                        sweep += tau;
                    }
                } else if sweep >= -1e-12 {
                    sweep -= tau;
                }
                let steps = ((sweep.abs() * radius / 0.05).ceil() as usize).max(1);
                let at = |k: usize| {
                    let f = k as f64 / steps as f64;
                    let a = a0 + sweep * f;
                    Point3::new(
                        c.x + radius * a.cos(),
                        c.y + radius * a.sin(),
                        fz + (tz - fz) * f,
                    )
                };
                for k in 0..steps {
                    out.push([place(at(k), mv), place(at(k + 1), mv)]);
                }
            }
        }
    }
    Cuts {
        turn,
        segments: out,
    }
}

/// Whether a flat end mill of `radius_mm` moving along any move of any
/// of `programs` takes away the stock at `at`, a point of project space:
/// in that program's frame its tip goes no higher than the point within
/// its radius of it in plan.
fn removed(programs: &[Cuts], radius_mm: f64, at: Point3) -> bool {
    programs.iter().any(|program| {
        let p = program.turn.map_or(at, |turn| turn.point3(at));
        swept(&program.segments, radius_mm, p)
    })
}

/// Whether the cutter along `segments` comes down to `p`, in their frame.
fn swept(segments: &[Segment], radius_mm: f64, p: Point3) -> bool {
    segments.iter().any(|[a, b]| {
        let (t0, t1) = if (b.z - a.z).abs() < 1e-12 {
            if a.z <= p.z { (0.0, 1.0) } else { return false }
        } else {
            let t = (p.z - a.z) / (b.z - a.z);
            if b.z > a.z {
                (0.0, t.min(1.0))
            } else {
                (t.max(0.0), 1.0)
            }
        };
        if t0 > t1 {
            return false;
        }
        let q0 = Point::new(a.x + (b.x - a.x) * t0, a.y + (b.y - a.y) * t0);
        let q1 = Point::new(a.x + (b.x - a.x) * t1, a.y + (b.y - a.y) * t1);
        let (dx, dy) = (q1.x - q0.x, q1.y - q0.y);
        let length2 = dx * dx + dy * dy;
        let t = if length2 > 0.0 {
            (((p.x - q0.x) * dx + (p.y - q0.y) * dy) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p.x - (q0.x + dx * t)).hypot(p.y - (q0.y + dy * t)) <= radius_mm
    })
}

/// What a tab must leave standing, mm above the bed in project space:
/// from `bottom_mm` to `top_mm`.
#[derive(Clone, Copy, Debug)]
struct Left {
    bottom_mm: f64,
    top_mm: f64,
}

/// The bridge *To the middle* and Through leave from both faces: the
/// tab's Thickness about the middle.
fn about_the_middle(project: &Project) -> Left {
    let t = dc_project::shape_tab_thickness_mm(&project.stock);
    Left {
        bottom_mm: T_MM / 2.0 - t / 2.0,
        top_mm: T_MM / 2.0 + t / 2.0,
    }
}

/// What the moves of `written`, `project`'s programs, leave wrong at the
/// tabs, in words: at every tab of every part, across the tab's width
/// along the tool path and between `left`'s heights, nothing may be
/// taken away; just above its top, and just below its bottom when that
/// is above the bed, the cut must have gone; and a little beyond its
/// width, at mid-stock, too. Empty when every tab is as asked.
fn misses(project: &Project, written: &[Program], left: Left) -> Vec<String> {
    let cuts: Vec<Cuts> = written
        .iter()
        .map(|program| cuts(project, program))
        .collect();
    let radius_mm = project.tools[0].diameter_mm / 2.0;
    let mut missed = Vec::new();
    for part in parts() {
        for tab in &part.tabs {
            let foot = Point::new(part.at.0 + tab.at.0, part.at.1 + tab.at.1);
            let centre = Point::new(
                foot.x + tab.away.0 * radius_mm,
                foot.y + tab.away.1 * radius_mm,
            );
            let at = |s: f64, z: f64| {
                Point3::new(centre.x + tab.along.0 * s, centre.y + tab.along.1 * s, z)
            };
            let name = format!("{} tab at {:?}", part.id, tab.at);
            let half = WIDTH_MM / 2.0;
            for s in [-half + 0.05, -half / 2.0, 0.0, half / 2.0, half - 0.05] {
                for z in [left.bottom_mm + 0.02, T_MM / 2.0, left.top_mm - 0.02] {
                    if removed(&cuts, radius_mm, at(s, z)) {
                        missed.push(format!("{name} is cut away at {s} mm along it, {z} mm up"));
                    }
                }
            }
            if !removed(&cuts, radius_mm, at(0.0, left.top_mm + THICKER_MM)) {
                missed.push(format!("{name} is left thicker than asked above"));
            }
            if left.bottom_mm > 0.0
                && !removed(&cuts, radius_mm, at(0.0, left.bottom_mm - THICKER_MM))
            {
                missed.push(format!("{name} is left thicker than asked below"));
            }
            for s in [-half - LONGER_MM, half + LONGER_MM] {
                if !removed(&cuts, radius_mm, at(s, T_MM / 2.0)) {
                    missed.push(format!("{name} is left longer than asked"));
                }
            }
        }
    }
    missed
}

/// Every tab of `project` as `left` says, read from `written` alone
/// ([`misses`]).
fn assert_tabs_left(project: &Project, written: &[Program], left: Left, what: &str) {
    let missed = misses(project, written, left);
    assert!(missed.is_empty(), "{what}: {missed:#?}");
}

// ── Acceptance 258 ──

/// Twin Profiles *To the middle* with four default tabs on each large
/// part and two on the small one: held, written on all six
/// post-processors under both flips, and the moves of both sides leave
/// each tab's Width by its Thickness about mid-stock, and no more.
#[test]
fn twins_to_the_middle_leave_each_tab_on_six_posts() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let project = twins(flip);
        assert_eq!(dc_project::shape_tab_thickness_mm(&project.stock), 3.0);
        for post in POSTS {
            let written = programs(&project, post);
            assert_eq!(written.len(), 2, "{flip:?} {post}: a program a side");
            assert_tabs_left(
                &on(&project, post),
                &written,
                about_the_middle(&project),
                &format!("{flip:?} {post}"),
            );
        }
    }
}

// ── Acceptance 259 ──

/// Two Profiles that are not twins, cutting the other way round with
/// another step-down, leave the tabs as twins do.
#[test]
fn unlinked_profiles_leave_the_tabs_as_twins_do() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut project = drawn(flip);
        let mut bottom = profile("o2", Face::Bottom, Depth::Middle);
        bottom.direction = dc_project::CutDirection::Conventional;
        bottom.step_down_mm = Some(2.0);
        project.operations = vec![
            Operation::Profile(profile("o1", Face::Top, Depth::Middle)),
            Operation::Profile(bottom),
        ];
        for post in ["grbl", "linuxcnc"] {
            let written = programs(&project, post);
            assert_tabs_left(
                &on(&project, post),
                &written,
                about_the_middle(&project),
                &format!("{flip:?} {post}"),
            );
        }
    }
}

/// A 3 mm Pocket of a spot on the bottom side, away from the parts, so
/// that both sides cut and the never-loose check asks of the parts.
fn bottom_spot(project: &mut Project) {
    let definition = DefinitionId::new("dspot");
    project.definitions.insert(
        definition.clone(),
        FeatureDefinition {
            id: definition.clone(),
            name: "Spot".into(),
            shape: None,
            profiles: vec![rect(0.0, 0.0, 12.0, 12.0)],
            model: None,
        },
    );
    project.instances.push(FeatureInstance {
        id: InstanceId::new("ispot"),
        definition,
        transform: Transform::translate(140.0, 70.0),
        name: "Spot".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    });
    project.operations.push(Operation::Pocket(PocketOp {
        id: op("o9"),
        name: "Spot".into(),
        face: Face::Bottom,
        targets: vec![InstanceId::new("ispot")],
        depth: Some(Depth::Mm(3.0)),
        ..dc_project::test_support::sample_pocket()
    }));
}

/// Through from the top and no Profile on the bottom: a cutter from
/// above cannot pass under a tab, so each tab stands from the far face up
/// to its top face, half the thickness and half its Thickness. Held.
#[test]
fn a_through_cut_from_one_face_leaves_the_tab_down_to_the_far_face() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut project = drawn(flip);
        project.operations = vec![Operation::Profile(profile("o1", Face::Top, Depth::Through))];
        bottom_spot(&mut project);
        let t = dc_project::shape_tab_thickness_mm(&project.stock);
        for post in ["grbl", "mach3"] {
            let written = programs(&project, post);
            assert_tabs_left(
                &on(&project, post),
                &written,
                Left {
                    bottom_mm: 0.0,
                    top_mm: T_MM / 2.0 + t / 2.0,
                },
                &format!("{flip:?} {post}"),
            );
        }
    }
}

/// *To the middle* from the top and Through from the bottom leave the
/// tab's Thickness about the middle.
#[test]
fn to_the_middle_and_through_leave_the_thickness() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut project = drawn(flip);
        project.operations = vec![
            Operation::Profile(profile("o1", Face::Top, Depth::Middle)),
            Operation::Profile(profile("o2", Face::Bottom, Depth::Through)),
        ];
        for post in ["generic", "uccnc"] {
            let written = programs(&project, post);
            assert_tabs_left(
                &on(&project, post),
                &written,
                about_the_middle(&project),
                &format!("{flip:?} {post}"),
            );
        }
    }
}

/// The bridge each tab leaves (capability 234), as the window's tab
/// panel and `tabs list` say it: the Thickness, and the Profiles of
/// each side that leave it.
#[test]
fn the_bridge_is_the_thickness_and_names_what_leaves_it() {
    let project = twins(Flip::LeftToRight);
    let bridge = dc_job::tabs::bridge(&project, &TabId::new("tab1")).expect("a bridge");
    assert!((bridge.bottom_z_mm - 4.5).abs() < 1e-9, "{bridge:?}");
    assert!((bridge.top_z_mm - 7.5).abs() < 1e-9, "{bridge:?}");
    assert!((bridge.thickness_mm() - 3.0).abs() < 1e-9, "{bridge:?}");
    let o2 = project.operations[1].id().clone();
    assert_eq!(bridge.by, vec![(op("o1"), Face::Top), (o2, Face::Bottom)]);

    let mut through = drawn(Flip::LeftToRight);
    through.operations = vec![Operation::Profile(profile("o1", Face::Top, Depth::Through))];
    let bridge = dc_job::tabs::bridge(&through, &TabId::new("tab1")).expect("a bridge");
    assert!((bridge.bottom_z_mm - 0.0).abs() < 1e-9, "{bridge:?}");
    assert!((bridge.thickness_mm() - 7.5).abs() < 1e-9, "{bridge:?}");

    let mut none = drawn(Flip::LeftToRight);
    none.operations.clear();
    let bridge = dc_job::tabs::bridge(&none, &TabId::new("tab1")).expect("a bridge");
    assert!(bridge.by.is_empty(), "{bridge:?}");

    // A one-sided project's tabs, and a model's, have no such bridge.
    let mut one = twins(Flip::LeftToRight);
    one.stock.sides = Sides::One;
    assert_eq!(dc_job::tabs::bridge(&one, &TabId::new("tab1")), None);
}

// ── Acceptance 261 ──

/// A Thickness over the stock's is refused at its field, and nothing is
/// written: never a thinner tab than asked.
#[test]
fn a_tab_thicker_than_the_stock_is_refused_at_the_field() {
    let mut project = twins(Flip::LeftToRight);
    project.model_tabs[0].thickness_mm = T_MM + 1.0;
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(built.programs.is_empty());
    let finding = built
        .findings
        .errors
        .iter()
        .find(|f| f.field.as_deref() == Some("model_tabs[tab1].thickness_mm"))
        .unwrap_or_else(|| panic!("{:?}", built.findings.errors));
    assert!(finding.message.contains("thickness"), "{finding:?}");
}

/// With no tab, every export path refuses the parts (S36), as before.
#[test]
fn with_no_tab_every_export_path_refuses() {
    let mut project = twins(Flip::FrontToBack);
    project.model_tabs.clear();
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(built.programs.is_empty());
    assert!(
        built
            .findings
            .errors
            .iter()
            .any(|f| f.message.contains("would leave `Part i1` loose")),
        "{:?}",
        built.findings.errors
    );
    let generated: Vec<dc_job::EmitOp> = project
        .operations
        .iter()
        .flat_map(|o| dc_job::generate_operation(&project, o.id()).runs)
        .collect();
    let emitted = dc_gcode::emit_programs(&project, &generated, ProgramSplit::ProjectDefault, DATE);
    assert!(
        matches!(emitted, Err(dc_gcode::ExportError::ShapeLoose { .. })),
        "{emitted:?}"
    );
}

/// Acceptance 261 and 277 (S39, sabotage): a bottom side that ignores
/// the tabs is caught. The bottom's runs are made from the project with
/// its tabs gone, so they cut through every tab from below; the emitter,
/// given the project as it is, refuses them with `CutIntoTab` naming the
/// bottom twin and a tab, on all six post-processors, and writes nothing.
/// The honest programs are written, and the sampler the tests above read
/// them with finds every tab left.
#[test]
fn a_bottom_side_that_ignores_the_tabs_is_caught() {
    for post in POSTS {
        let project = on(&twins(Flip::LeftToRight), post);
        let mut blind = project.clone();
        blind.model_tabs.clear();
        let runs = |bottom_from: &Project| -> Vec<dc_job::EmitOp> {
            project
                .operations
                .iter()
                .flat_map(|o| {
                    let from = if o.face() == Face::Bottom {
                        bottom_from
                    } else {
                        &project
                    };
                    dc_job::generate_operation(from, o.id()).runs
                })
                .collect()
        };
        let written = |bottom_from: &Project| {
            dc_gcode::emit_programs(
                &project,
                &runs(bottom_from),
                ProgramSplit::ProjectDefault,
                DATE,
            )
            .map(|(programs, _)| programs)
        };
        let honest = written(&project).expect("written");
        let missed = misses(&project, &honest, about_the_middle(&project));
        assert_eq!(missed, Vec::<String>::new(), "{post}");
        let bottom = project
            .operations
            .iter()
            .find(|o| o.face() == Face::Bottom)
            .expect("the bottom twin")
            .id()
            .clone();
        let refused = written(&blind);
        assert!(
            matches!(
                &refused,
                Err(dc_gcode::ExportError::CutIntoTab { op, tab, .. })
                    if *op == bottom && tab.as_str().starts_with("tab")
            ),
            "{post}: {:?}",
            refused.map(|p| p.len())
        );
    }

    let project = twins(Flip::LeftToRight);
    // Each view holds the tabs at their face as that side sees it, which
    // is what generation leaves.
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).unwrap();
        let tab = view
            .tabs
            .iter()
            .find(|t| t.id.as_str() == "tab1")
            .unwrap_or_else(|| panic!("{face:?}: the tab is in the view"));
        assert!((tab.height_mm - 7.5).abs() < 1e-9, "{face:?}: {tab:?}");
    }
}

// ── Acceptance 260 ──

/// *Add evenly* on a drawn shape lays its tabs as a count request lays
/// them on the Profile that cuts it, each on the outline, at the size
/// asked; and refuses a count the outline is too short for, saying how
/// many fit.
#[test]
fn add_evenly_on_a_drawn_shape_lays_them_on_its_profiles_path() {
    let mut project = twins(Flip::LeftToRight);
    project.model_tabs.clear();
    let made = dc_job::sides::model_tabs_evenly(&project, &InstanceId::new("i1"), 4, WIDTH_MM, 3.0)
        .unwrap();
    assert_eq!(made.len(), 4);
    let mut asked = project.clone();
    asked.operations.truncate(1);
    let placed = dc_job::tabs::place(
        &asked,
        &op("o1"),
        &TabSpec {
            placement: TabPlacement::Count { count: 4 },
            width_mm: WIDTH_MM,
            height_mm: 3.0,
            shape: TabShape::Rect,
            on_holes: false,
            avoid_corners: true,
        },
    )
    .unwrap()
    .tabs;
    let outline = &parts()[0].profiles[0];
    for tab in &made {
        assert_eq!(tab.instance, InstanceId::new("i1"));
        assert_eq!((tab.width_mm, tab.thickness_mm), (WIDTH_MM, 3.0));
        let near = dc_geometry::nearest_point(outline, Point::new(tab.x_mm, tab.y_mm)).unwrap();
        assert!(near.gap_mm < 1e-9, "on the outline: {tab:?}");
        let on_path = placed
            .iter()
            .filter(|p| p.instance == tab.instance)
            .any(|p| (p.x_mm - tab.x_mm).hypot(p.y_mm - tab.y_mm) < 3.2);
        assert!(on_path, "where the request lays one: {tab:?} {placed:?}");
    }
    let refused = dc_job::sides::model_tabs_evenly(&project, &InstanceId::new("i3"), 4, 8.0, 3.0)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("too short for 4 tabs"), "{refused}");
}

/// The Tab tool's and `tabs add`'s check takes a drawn shape in a
/// two-sided project, a hole's edge too, and still refuses one with one
/// side.
#[test]
fn a_drawn_shape_takes_a_tab_on_its_outline_and_its_hole() {
    let project = twins(Flip::LeftToRight);
    for tab in &project.model_tabs {
        dc_job::sides::check_model_tab(&project, tab).unwrap();
    }
    let mut one = project.clone();
    one.stock.sides = Sides::One;
    assert!(dc_job::sides::check_model_tab(&one, &project.model_tabs[0]).is_err());
}

// ── Acceptance 262 ──

/// Two → one → two gives the same tabs back: turned to one side each
/// drawn shape's tab is a top Profile tab whose Height is its Thickness,
/// and turned to two again it is the shape's, as thick as that Height.
#[test]
fn two_to_one_to_two_gives_the_same_tabs() {
    let mut project = drawn(Flip::FrontToBack);
    project.operations = vec![Operation::Profile(profile("o1", Face::Top, Depth::Through))];
    let one = dc_job::sides::set_sides(&project, Sides::One).unwrap();
    assert!(one.model_tabs.is_empty());
    assert_eq!(one.tabs.len(), project.model_tabs.len());
    for (placed, was) in one.tabs.iter().zip(&project.model_tabs) {
        assert_eq!(placed.id, was.id);
        assert_eq!(placed.face, Face::Top);
        assert_eq!(placed.height_mm, was.thickness_mm);
        assert_eq!((placed.x_mm, placed.y_mm), (was.x_mm, was.y_mm));
    }
    let two = dc_job::sides::set_sides(
        &one,
        Sides::Two {
            flip: Flip::FrontToBack,
        },
    )
    .unwrap();
    assert!(two.tabs.is_empty());
    assert_eq!(two.model_tabs, project.model_tabs);
}

/// One → two makes every Profile tab on a drawn shape the shape's,
/// Height becoming Thickness, and keeps a Profile's tab request, which
/// validation then says is to be placed.
#[test]
fn one_to_two_makes_the_shapes_tabs_of_heights_and_requests() {
    let mut one = drawn(Flip::LeftToRight);
    one.stock.sides = Sides::One;
    one.model_tabs.clear();
    let mut cut = profile("o1", Face::Top, Depth::Through);
    cut.tabs = Some(TabSpec {
        placement: TabPlacement::Count { count: 2 },
        width_mm: 6.0,
        height_mm: 2.5,
        shape: TabShape::Smooth,
        on_holes: false,
        avoid_corners: true,
    });
    one.operations = vec![Operation::Profile(cut)];
    one.tabs = vec![PlacedTab {
        id: TabId::new("tab40"),
        instance: InstanceId::new("i3"),
        profile: 0,
        x_mm: 8.0,
        y_mm: 0.0,
        width_mm: 5.0,
        height_mm: 4.0,
        shape: TabShape::Rect,
        holds_slug: Some(false),
        face: Face::Top,
    }];
    let two = dc_job::sides::set_sides(
        &one,
        Sides::Two {
            flip: Flip::LeftToRight,
        },
    )
    .unwrap();
    assert!(two.tabs.is_empty(), "{:?}", two.tabs);
    assert_eq!(two.operations, one.operations, "the request is kept");
    assert!(
        dc_project::validate(&two)
            .iter()
            .any(|p| p.code() == "tab_request_two_sided")
    );
    let [mine] = two.model_tabs.as_slice() else {
        panic!("{:?}", two.model_tabs);
    };
    assert_eq!(mine.id.as_str(), "tab40");
    assert_eq!((mine.width_mm, mine.thickness_mm), (5.0, 4.0));
    let back = dc_job::sides::set_sides(&two, Sides::One).unwrap();
    assert_eq!(back, one, "and one side again is the project it was");
}

/// A two-sided file written before this change, whose drawn shape's
/// tabs have a Height and a side, loads with each the shape's tab, as
/// thick as its Height was, and says so.
#[test]
fn a_two_sided_file_with_height_tabs_loads_as_the_shapes_tabs() {
    let mut legacy = twins(Flip::LeftToRight);
    let thickness_mm = legacy.model_tabs[0].thickness_mm;
    legacy.tabs = legacy
        .model_tabs
        .drain(..)
        .map(|t| PlacedTab {
            id: t.id,
            instance: t.instance,
            profile: t.profile,
            x_mm: t.x_mm,
            y_mm: t.y_mm,
            width_mm: t.width_mm,
            height_mm: thickness_mm,
            shape: t.shape,
            holds_slug: Some(false),
            face: Face::Top,
        })
        .collect();
    let count = legacy.tabs.len();
    let text = dc_project::save(&legacy).unwrap();
    let loaded = dc_project::load(text.as_bytes()).unwrap();
    assert!(loaded.project.tabs.is_empty());
    assert_eq!(
        loaded.project.model_tabs,
        twins(Flip::LeftToRight).model_tabs
    );
    assert!(
        loaded.notes.iter().any(
            |n| matches!(n, dc_project::MigrationNote::TabsMadeTwoSided { count: c } if *c == count)
        ),
        "{:?}",
        loaded.notes
    );
    programs(&loaded.project, "grbl");
}
