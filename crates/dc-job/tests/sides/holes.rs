// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Drill through a project's alignment holes, as written
//! (two-sided functional spec, capability 159, S1 and S2;
//! `docs/specs/phase-7/two-sided-design.md`, "Algorithms → Alignment
//! holes", step 4): an ordinary Drill on the top side, its depth the
//! stock's thickness, so it goes its own through-cut allowance below
//! the stock bottom and no more.

use dc_gcode::parse::MachineMove;
use dc_gcode::transform::MachineTransform;
use dc_geometry::{Point, Point3, Transform};
use dc_job::sides::alignment_holes;
use dc_job::{Program, ProgramSplit};
use dc_project::Depth;
use dc_project::test_support::two_sided_project;
use dc_project::{Face, Flip, InstanceId, Operation, PostProcessorRef, Project, Sides, Units};

use crate::common::DATE;

const T: f64 = 26.0;
const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// The two-sided fixture turned over by `flip`, its four circles at the
/// places [`alignment_holes`] gives for their own diameter, 6.35 mm,
/// and its Drill, `o1`, alone: through the stock, with `allowance_mm`.
fn drilled(flip: Flip, allowance_mm: f64) -> (Project, Vec<Point>) {
    let mut project = two_sided_project();
    project.stock.sides = Sides::Two { flip };
    let mut bare = project.clone();
    bare.instances.truncate(1);
    let holes = alignment_holes(&bare, 6.35).expect("room for the holes");
    let centres = holes.centres();
    assert_eq!(centres.len(), 4);
    for (id, at) in ["i2", "i3", "i4", "i5"].iter().zip(&centres) {
        let instance = project
            .instances
            .iter_mut()
            .find(|i| i.id == InstanceId::new(*id))
            .expect("the fixture's hole");
        instance.transform = Transform::translate(at.x, at.y);
    }
    project.model_tabs.clear();
    project.operations.retain(|op| op.id().as_str() == "o1");
    for op in &mut project.operations {
        let Operation::Drill(drill) = op else {
            panic!("o1 is the Drill");
        };
        assert_eq!(drill.face, Face::Top);
        drill.depth = Some(Depth::Mm(T));
        drill.through_cut_allowance_mm = allowance_mm;
    }
    (project, centres)
}

/// Each move of `program` with where it ends in project space, mm, and
/// its feed in mm/min.
fn moves_of(project: &Project, program: &Program) -> Vec<(MachineMove, Point3, Option<f64>)> {
    let post = project.post_processor.resolve().expect("bundled");
    let transform = MachineTransform::new(project, &post).expect("a transform");
    let model = dc_gcode::CycleModel::of(&post);
    dc_gcode::parse_motion_with(&program.text, &model)
        .expect("the program parses")
        .into_iter()
        .filter_map(|mv| {
            let to = transform.to_project(Point3::new(mv.to.x?, mv.to.y?, mv.to.z?), mv.units);
            let feed = mv.feed.map(|feed| match mv.units {
                Units::Mm => feed,
                Units::Inch => feed * 25.4,
            });
            Some((mv, to, feed))
        })
        .collect()
}

/// S1, S2 and S5 on the written Drill of the alignment holes, on three
/// post-processors, both flips, with no allowance and with half a
/// millimetre: one top-side program; every hole is drilled, at its
/// centre; no move goes below the stock bottom by more than the
/// allowance, and the deepest is exactly that far below it; every
/// crossing between holes is at safe Z, 5 mm above the stock; and every
/// cutting move is at the tool's plunge rate.
#[test]
fn the_drill_stays_within_the_allowance() {
    for flip in FLIPS {
        for post in ["grbl", "linuxcnc", "mach3"] {
            for allowance_mm in [0.0, 0.5] {
                let what = format!("{post}, {flip:?}, allowance {allowance_mm}");
                let (mut project, centres) = drilled(flip, allowance_mm);
                project.post_processor = PostProcessorRef::latest(post).expect("bundled");
                let plunge = project
                    .tools
                    .iter()
                    .find(|t| t.id.as_str() == "t1")
                    .and_then(|t| t.plunge_mm_min)
                    .expect("the drill's tool has a plunge rate");
                let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
                assert!(
                    !built.findings.has_errors(),
                    "{what}: {:?}",
                    built.findings.errors
                );
                let [program] = built.programs.as_slice() else {
                    panic!("{what}: {} programs", built.programs.len());
                };
                assert_eq!(program.face, Some(Face::Top), "{what}");
                let moves = moves_of(&project, program);
                let safe_z = T + 5.0;
                let (mut lowest, mut drilled_at) = (f64::INFINITY, vec![false; centres.len()]);
                let mut before: Option<Point3> = None;
                for (mv, to, feed) in &moves {
                    assert!(
                        to.z >= -allowance_mm - 1e-3,
                        "{what}: {to:?} is below the allowance"
                    );
                    assert!(to.z <= safe_z + 1e-3, "{what}: {to:?}");
                    lowest = lowest.min(to.z);
                    if mv.kind.is_cut() {
                        let feed = feed.expect("a cutting move has a feed");
                        assert!(
                            (feed - plunge).abs() <= 0.5,
                            "{what}: fed at {feed}, not {plunge}"
                        );
                        let hole = centres
                            .iter()
                            .position(|c| c.distance_to(to.xy()) <= 0.005)
                            .unwrap_or_else(|| panic!("{what}: a cut at {to:?}, at no hole"));
                        drilled_at[hole] = true;
                    } else if let Some(from) = before
                        && (from.x - to.x).hypot(from.y - to.y) > 1e-6
                    {
                        assert!(
                            to.z >= safe_z - 1e-3 && from.z >= safe_z - 1e-3,
                            "{what}: crossing from {from:?} to {to:?} below safe Z"
                        );
                    }
                    before = Some(*to);
                }
                assert!(
                    (lowest + allowance_mm).abs() <= 1e-3,
                    "{what}: lowest at {lowest}"
                );
                assert_eq!(drilled_at, [true; 4], "{what}");
            }
        }
    }
}

/// S20: a Drill whose tool has no plunge rate writes nothing; no rate
/// is invented for the alignment holes.
#[test]
fn the_alignment_drill_needs_its_tools_plunge_rate() {
    let (mut project, _) = drilled(Flip::LeftToRight, 0.0);
    for tool in &mut project.tools {
        if tool.id.as_str() == "t1" {
            tool.plunge_mm_min = None;
        }
    }
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(built.findings.has_errors());
    assert!(built.programs.is_empty());
    let said = format!("{:?}", built.findings.errors);
    assert!(said.contains("plunge"), "{said}");
}
