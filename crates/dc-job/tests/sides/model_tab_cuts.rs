// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! No cut but a surface operation's goes into a model's tab
//! (`docs/specs/phase-7/twins-and-through.md`, capability 280, S39,
//! acceptance 281–282; slice 71; open question 20). A model's tab is left
//! by the surface operations of both sides (two-sided capability 163,
//! public rule 17); a Profile round the model, or a Pocket, Drill,
//! Engrave or V-Carve beside it, does not rise over it, so S39 refuses
//! one that goes into it below its top, on every path to a written
//! program.
//!
//! The fixture is the committed two-sided project: the six-cornered ball
//! (radius 10 mm, its outline a square turned 45° about (30, 30)) in 60 ×
//! 60 × 26 mm stock, its edge line at 13 mm, four 6 mm tabs 6 mm thick
//! (10 to 16 mm above either face) in the middles of its outline's sides,
//! each bar running out towards a corner of the stock, where an alignment
//! hole is drilled through. `tab1` stands at (35, 35), its bar running
//! towards (60, 60).

use dc_geometry::{Point, Polyline, Transform, Vertex};
use dc_job::ProgramSplit;
use dc_project::test_support::{
    sample_drill, sample_engrave, sample_pocket, sample_project, sample_v_carve, tool_v_bit_90,
    two_sided_project,
};
use dc_project::{
    DefinitionId, Depth, Face, FeatureDefinition, FeatureInstance, InstanceId, Operation,
    OperationId, PostProcessorRef, Project, Side, ToolId,
};

use crate::common::DATE;

const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The committed fixture, written for `post`.
fn fixture(post: &str) -> Project {
    let mut project = two_sided_project();
    project.post_processor = PostProcessorRef::latest(post).unwrap();
    project
}

/// The sample's Profile as `id` on `face`, Outside round the ball, cut
/// `depth` deep, with no tab request.
fn round_the_ball(id: &str, face: Face, depth: Depth) -> Operation {
    let Some(Operation::Profile(sample)) = sample_project().operations.first().cloned() else {
        panic!("the sample's first operation is a Profile");
    };
    Operation::Profile(dc_project::ProfileOp {
        id: OperationId::new(id),
        name: format!("Cut out {id}"),
        targets: vec![InstanceId::new("i1")],
        side: Side::Outside,
        depth: Some(depth),
        tabs: None,
        face,
        ..sample
    })
}

/// Adds the outline `outline`, placed as it is, to `project` as instance
/// `name`.
fn draw(project: &mut Project, name: &str, outline: Polyline) {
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

/// The error findings of `built` as one text each.
fn errors(built: &dc_job::Built) -> Vec<String> {
    built
        .findings
        .errors
        .iter()
        .map(|f| format!("{:?}: {}", f.op, f.message))
        .collect()
}

/// Whether `built` was refused by S39 at a model's tab: an error naming
/// operation `op` and one of the ball's tabs, telling what to do, and no
/// program.
fn refused_at_a_model_tab(built: &dc_job::Built, op: &str) -> bool {
    built.programs.is_empty()
        && built.findings.errors.iter().any(|f| {
            f.message.contains(&format!("operation `{op}`"))
                && f.message.contains("into tab `tab")
                && f.message.contains("of the model of instance `i1`")
                && f.message.contains("surface operation")
        })
}

/// What the emitter, given every operation's generated runs, says of
/// `project`: S39's refusal at a model's tab, by its typed error.
fn emitted(project: &Project) -> Result<(), dc_gcode::ExportError> {
    let runs: Vec<dc_job::EmitOp> = project
        .operations
        .iter()
        .flat_map(|o| dc_job::generate_operation(project, o.id()).runs)
        .collect();
    dc_gcode::emit_programs(project, &runs, ProgramSplit::ProjectDefault, DATE).map(|_| ())
}

/// Whether `result` is the emitter's typed refusal of `op` at one of the
/// ball's tabs.
fn emitter_refused(result: &Result<(), dc_gcode::ExportError>, op: &str) -> bool {
    match result {
        Err(e) => {
            let debug = format!("{e:?}");
            debug.starts_with("CutIntoModelTab {")
                && debug.contains(&format!("op: OperationId(\"{op}\")"))
                && e.to_string().contains("into tab `tab")
        }
        Ok(()) => false,
    }
}

/// Acceptance 281: a Profile round the ball, 12 mm deep from either face
/// (its floor 14 mm above that face's bed, the tabs standing from 10 to
/// 16 mm), cuts 2 mm into every tab and leaves the ball held by what is
/// left of them, so S29 passes it. S39 refuses it by name on all six
/// post-processors, through the whole build and from the emitter given
/// the runs; 9 mm deep, its floor 17 mm up, above every tab, it is
/// written.
#[test]
fn a_profile_round_a_model_into_its_tabs_is_refused() {
    for post in POSTS {
        for face in [Face::Top, Face::Bottom] {
            let case = format!("{post}, {face:?}");
            let mut into = fixture(post);
            into.operations
                .push(round_the_ball("o6", face, Depth::Mm(12.0)));
            let built = dc_job::build(&into, ProgramSplit::ProjectDefault, DATE);
            assert!(
                refused_at_a_model_tab(&built, "o6"),
                "{case}: {:?}, {} programs",
                errors(&built),
                built.programs.len()
            );
            let result = emitted(&into);
            assert!(emitter_refused(&result, "o6"), "{case}: {result:?}");

            let mut above = fixture(post);
            above
                .operations
                .push(round_the_ball("o6", face, Depth::Mm(9.0)));
            let built = dc_job::build(&above, ProgramSplit::ProjectDefault, DATE);
            assert_eq!(errors(&built), Vec::<String>::new(), "{case}");
            assert!(!built.programs.is_empty(), "{case}");
        }
    }
}

/// Acceptance 281: with no surface operation, a Profile through the stock
/// round the ball from the top, the only cut but the alignment holes,
/// cuts every tab away. S29 asks nothing of a project whose operations
/// are all on one side, so only S39 stops it: refused by name, and the
/// alignment holes drilled through in line with the tabs' bars are not
/// what it names.
#[test]
fn a_profile_through_a_model_with_no_surface_operation_is_refused() {
    for post in POSTS {
        let mut project = fixture(post);
        project.operations.retain(|o| o.id().as_str() == "o1");
        project
            .operations
            .push(round_the_ball("o6", Face::Top, Depth::Through));
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(
            refused_at_a_model_tab(&built, "o6"),
            "{post}: {:?}, {} programs",
            errors(&built),
            built.programs.len()
        );
    }
}

/// A square `side_mm` wide centred on `tab1`'s bar 7 mm out from the
/// ball's outline, at (40, 40), counter-clockwise.
fn square_on_the_bar(side_mm: f64) -> Polyline {
    let (lo, hi) = (40.0 - side_mm / 2.0, 40.0 + side_mm / 2.0);
    Polyline::new(
        vec![
            Vertex::line(lo, lo),
            Vertex::line(hi, lo),
            Vertex::line(hi, hi),
            Vertex::line(lo, hi),
        ],
        true,
    )
}

/// The fixture with `tab1` 22 mm thick, standing from 2 mm to 24 mm
/// above either face, so that a V-bit's shallow carve reaches into it;
/// shapes on its bar; and `op`, which cuts them, added.
fn with_cut_on_the_bar(post: &str, op: Operation) -> Project {
    let mut project = fixture(post);
    project.model_tabs[0].thickness_mm = 22.0;
    draw(&mut project, "square", square_on_the_bar(8.0));
    draw(&mut project, "small", square_on_the_bar(6.0));
    draw(&mut project, "tiny", square_on_the_bar(2.0));
    draw(
        &mut project,
        "hole",
        Polyline::circle(Point::new(40.0, 40.0), 3.2),
    );
    draw(
        &mut project,
        "line",
        Polyline::new(
            vec![Vertex::line(36.0, 44.0), Vertex::line(44.0, 36.0)],
            false,
        ),
    );
    // The fixture's `t2` is its ball nose.
    project.tools.push(dc_project::Tool {
        id: ToolId::new("t3"),
        ..tool_v_bit_90()
    });
    project.operations.push(op);
    project
}

/// The other 2D operations across `tab1`'s bar, each `deep` (true: into
/// the tab, below its top 2 mm under the face; false: above it).
fn others(deep: bool) -> Vec<Operation> {
    let depth = Depth::Mm(if deep { 12.0 } else { 1.5 });
    let targets = |name: &str| vec![InstanceId::new(name)];
    vec![
        Operation::Pocket(dc_project::PocketOp {
            id: OperationId::new("o6"),
            targets: targets("square"),
            depth: Some(depth),
            ..sample_pocket()
        }),
        Operation::Drill(dc_project::DrillOp {
            id: OperationId::new("o6"),
            targets: targets("hole"),
            depth: Some(depth),
            ..sample_drill()
        }),
        Operation::Engrave(dc_project::EngraveOp {
            id: OperationId::new("o6"),
            targets: targets("line"),
            depth: Some(depth),
            ..sample_engrave()
        }),
        // A 90° V-bit carves a square half its width deep: the 6 mm one
        // 3 mm, into the tab, the 2 mm one 1 mm, above it.
        Operation::VCarve(dc_project::VCarveOp {
            id: OperationId::new("o6"),
            targets: targets(if deep { "small" } else { "tiny" }),
            tool: ToolId::new("t3"),
            ..sample_v_carve()
        }),
    ]
}

/// Acceptance 281: a Pocket, a Drill, an Engrave and a V-Carve across
/// `tab1`'s bar, into the tab, are each refused by name on all six
/// post-processors; the same above the tab's top are written.
#[test]
fn other_cuts_into_a_models_tab_are_refused() {
    let mut wrong = Vec::new();
    for post in POSTS {
        for (deep, shallow) in others(true).into_iter().zip(others(false)) {
            let case = format!("{post}, {}", deep.kind());
            let into = with_cut_on_the_bar(post, deep);
            let built = dc_job::build(&into, ProgramSplit::ProjectDefault, DATE);
            if !refused_at_a_model_tab(&built, "o6") {
                wrong.push(format!(
                    "{case} into the tab: {:?}, {} programs",
                    errors(&built),
                    built.programs.len()
                ));
            }
            // Above the tab the check passes whatever the post-processor;
            // one is asked.
            if post == "grbl" {
                let above = with_cut_on_the_bar(post, shallow);
                let built = dc_job::build(&above, ProgramSplit::ProjectDefault, DATE);
                if !built.findings.errors.is_empty() || built.programs.is_empty() {
                    wrong.push(format!("{case} above the tab: {:?}", errors(&built)));
                }
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Acceptance 282: the committed fixture, whose alignment holes are
/// drilled through in line with the tabs' bars beyond where the surface
/// operations cut, is written on all six post-processors with both sides'
/// programs.
#[test]
fn the_committed_two_sided_fixture_still_exports() {
    for post in POSTS {
        let built = dc_job::build(&fixture(post), ProgramSplit::ProjectDefault, DATE);
        assert_eq!(errors(&built), Vec::<String>::new(), "{post}");
        assert!(
            built.programs.iter().any(|p| p.face == Some(Face::Top))
                && built.programs.iter().any(|p| p.face == Some(Face::Bottom)),
            "{post}"
        );
    }
}
