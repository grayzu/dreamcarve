// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 1 of phase 4 (`docs/specs/phase-4/design.md`, "Test plan → dc-job
//! (slice 1)"): the pipeline in one call equals the app's two halves, and
//! its findings carry what a Warnings panel shows. That the pipeline's
//! bytes are the CLI's is `crates/dreamcarve/tests/pipeline_move.rs`,
//! which runs the binary.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_job::{Built, EstimateConfig, Finding, ProgramSplit, Tier, program_names};
use dc_project::Depth;
use dc_project::test_support::{profile_mut, relief_project, sample_project};
use dc_project::{Operation, OperationId, ToolId};

use common::{DATE, load_dcv};

/// For every committed project (the quick-start projects, the golden
/// cases, the tab-request corpus): [`dc_job::validation`], then
/// [`dc_job::generate_operation`] for each enabled operation, then
/// [`dc_job::finish`], gives the same findings, in the same order, and the
/// same programs and names as [`dc_job::build()`]; with every split the
/// CLI offers for the two-tool plaque. Where validation or generation
/// finds an error, both stop there with the same errors and no program.
#[test]
fn generate_operation_then_finish_equals_build() {
    for (stem, path) in common::checked_projects() {
        let project = load_dcv(&path);
        let splits: &[ProgramSplit] = if stem == "plaque" {
            &[
                ProgramSplit::ProjectDefault,
                ProgramSplit::ProgramPerTool,
                ProgramSplit::OneProgram,
            ]
        } else {
            &[ProgramSplit::ProjectDefault]
        };
        for &split in splits {
            let case = format!("{stem} ({split:?})");
            let built = dc_job::build(&project, split, DATE);

            let mut findings = dc_job::validation(&project);
            if findings.has_errors() {
                assert_eq!(built.findings, findings, "{case}: validation stops both");
                assert!(
                    built.programs.is_empty() && built.generated.is_none(),
                    "{case}"
                );
                continue;
            }
            let mut runs = Vec::new();
            for op in project.operations.iter().filter(|op| op.enabled()) {
                let generated = dc_job::generate_operation(&project, op.id());
                findings.extend(generated.findings);
                runs.extend(generated.runs);
            }
            if findings.has_errors() {
                assert_eq!(built.findings.errors, findings.errors, "{case}");
                assert!(
                    built.programs.is_empty() && built.generated.is_none(),
                    "{case}"
                );
                continue;
            }
            let finished = dc_job::finish(&project, &runs, split, DATE, &EstimateConfig::default());
            findings.extend(finished.findings);
            assert_eq!(findings, built.findings, "{case}: findings");
            assert_eq!(
                built.generated.as_deref(),
                Some(runs.as_slice()),
                "{case}: runs"
            );
            let programs: Vec<_> = finished.programs.iter().map(|s| &s.program).collect();
            let built_programs: Vec<_> = built.programs.iter().collect();
            assert_eq!(programs, built_programs, "{case}: programs");
            let names = program_names(&project, &project.name, &built.programs);
            for (k, summary) in finished.programs.iter().enumerate() {
                assert_eq!(summary.name, names[k], "{case}: program {k}");
                assert!(
                    !summary.operations.is_empty(),
                    "{case}: program {k} cuts nothing"
                );
                for op in &summary.operations {
                    assert!(
                        project
                            .operations
                            .iter()
                            .any(|o| o.id() == op && o.enabled()),
                        "{case}: program {k} names `{op}`"
                    );
                }
                assert!(
                    summary.before.starts_with("fit T"),
                    "{case}: {}",
                    summary.before
                );
                assert!(
                    summary.estimate_line.starts_with("Estimated time: "),
                    "{case}: {}",
                    summary.estimate_line
                );
                // The edge extents widen the tool centre's in X and Y only.
                let (centre, edge) = (&summary.program.extents, &summary.edge_extents);
                assert_eq!(edge.z, centre.z, "{case}");
                if let (Some(c), Some(e)) = (centre.x, edge.x) {
                    assert!(e.min <= c.min && e.max >= c.max, "{case}: {e:?} vs {c:?}");
                }
            }
            assert_eq!(
                finished.total_line.is_some(),
                finished.programs.len() > 1,
                "{case}: total line"
            );
        }
    }
}

/// Design "Data model → dc-job": `tool_change_avoidable` and `unused_tool`
/// are hints, every other warning a warning; an error has no code; a
/// located finding names its field and its operation; a finding about a
/// shape names it.
#[test]
fn findings_carry_tier_op_and_shape() {
    // `unused_tool`: a hint at the tool's field, about no operation.
    let mut project = sample_project();
    let mut spare = project.tools[0].clone();
    spare.id = ToolId::new("t9");
    spare.name = "spare".into();
    project.tools.push(spare);
    let findings = dc_job::validation(&project);
    let unused = findings
        .warnings
        .iter()
        .find(|f| f.code.as_deref() == Some("unused_tool"))
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(unused.tier, Tier::Hint);
    assert_eq!(unused.field.as_deref(), Some("tools[t9]"));
    assert_eq!(unused.op, None);

    // `tool_change_avoidable`: a hint from the order check, for Profiles
    // alternating t1, t2, t1.
    let mut project = sample_project();
    let mut second = project.tools[0].clone();
    second.id = ToolId::new("t2");
    second.name = "3 mm".into();
    second.diameter_mm = 3.0;
    project.tools.push(second);
    let first = profile_mut(&mut project).clone();
    let mut with_t2 = first.clone();
    with_t2.id = OperationId::new("o2");
    with_t2.tool = ToolId::new("t2");
    let mut again = first.clone();
    again.id = OperationId::new("o3");
    project.operations.push(Operation::Profile(with_t2));
    project.operations.push(Operation::Profile(again));
    let Built { findings, .. } = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    let hint = findings
        .warnings
        .iter()
        .find(|f| f.code.as_deref() == Some("tool_change_avoidable"))
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(hint.tier, Tier::Hint);
    assert!(
        findings
            .warnings
            .iter()
            .filter(|f| f.code.as_deref() != Some("tool_change_avoidable"))
            .all(|f| f.tier == Tier::Warning),
        "{findings:?}"
    );
    assert!(findings.warnings.iter().all(|f| f.code.is_some()));

    // An error has no code, and one about an operation's value names both.
    let mut project = sample_project();
    profile_mut(&mut project).depth = None;
    let Built { findings, .. } = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    let error: &Finding = findings
        .errors
        .iter()
        .find(|f| f.field.as_deref() == Some("operations[o1].depth_mm"))
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(error.tier, Tier::Error);
    assert_eq!(error.code, None);
    assert_eq!(error.op, Some(OperationId::new("o1")));
    assert!(findings.errors.iter().all(|f| f.code.is_none()));

    // A generation warning about a shape names the shape and its
    // operation: the tab-request corpus's square with a hole, whose tabs
    // would cover most of the hole's path.
    let (_, path) = &common::corpus_projects()[1];
    let project = load_dcv(path);
    let Built { findings, .. } = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    let about_shape = findings
        .warnings
        .iter()
        .find(|f| f.shape.is_some())
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(about_shape.op, Some(OperationId::new("o1")));
    assert_eq!(
        about_shape.code.as_deref(),
        Some("tabs_cover_most_of_contour")
    );
    let shape = about_shape.shape.as_ref().unwrap();
    assert!(
        about_shape.message.contains(&shape.to_string()),
        "{about_shape:?}"
    );
}

/// Phase 7, slices 10 and 12 (`docs/specs/phase-7/design.md`,
/// "Slices"): a Surface Rough is generated like any operation, one tool
/// run with its tool, which the preview and the simulation read
/// ([`Built::generated`]), and it is exported: its program is written
/// once the safety pass has held it to the surface it makes again from
/// the project (S23 to S25).
#[test]
fn a_surface_rough_is_generated_and_exported() {
    let mut project = relief_project();
    // The rough alone: the finish has its own test
    // (`a_surface_finish_is_generated_and_exported`).
    project
        .operations
        .retain(|op| !matches!(op, Operation::SurfaceFinish(_)));
    let rough = OperationId::new("o2");
    let generated = dc_job::generate_operation(&project, &rough);
    assert!(!generated.findings.has_errors(), "{:?}", generated.findings);
    assert_eq!(generated.runs.len(), 1);

    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let runs = built.generated.expect("every operation generates");
    assert!(runs.iter().any(|run| run.op.id() == &rough));
    assert!(!built.programs.is_empty(), "the rough is exported");
    let text: String = built.programs.iter().map(|p| p.text.as_str()).collect();
    // 18 lines that start a cut: beside the terrain its surface
    // continues at its edge (the maintainer's decision of 2026-12-02),
    // so the rough no longer clears a margin round it.
    assert!(text.lines().filter(|l| l.starts_with("G1")).count() > 10);
}

/// Phase 7, slices 11 and 12 (`docs/specs/phase-7/design.md`,
/// "Slices"): a Surface Finish with the Parallel strategy is generated
/// like any operation, one tool run with its tool, which the preview,
/// the summaries and the estimate read ([`Built::generated`]), and it is
/// exported, with the rough before it, in the programs the project's
/// post-processor splits them into; the estimate counts its time.
#[test]
fn a_surface_finish_is_generated_and_exported() {
    let mut project = relief_project();
    project
        .operations
        .retain(|op| !matches!(op, Operation::SurfaceRough(_)));
    let finish = OperationId::new("o3");
    let generated = dc_job::generate_operation(&project, &finish);
    assert!(!generated.findings.has_errors(), "{:?}", generated.findings);
    assert!(
        generated.findings.warnings.is_empty(),
        "{:?}",
        generated.findings
    );
    let [run] = &generated.runs[..] else {
        panic!("{} runs", generated.runs.len());
    };
    assert_eq!(run.op.id(), &finish);
    assert_eq!(run.tool.id, ToolId::new("t2"));

    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let runs = built.generated.expect("every operation generates");
    assert!(runs.iter().any(|run| run.op.id() == &finish));
    assert!(!built.programs.is_empty(), "the finish is exported");
    // With its rough and the cut-out, in every split the post-processor
    // writes: three tools are three programs, each through the safety
    // pass.
    let whole = relief_project();
    for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
        let built = dc_job::build(&whole, split, DATE);
        assert!(
            built.findings.errors.is_empty(),
            "{split:?}: {:?}",
            built.findings.errors
        );
        assert!(
            built.programs.len() >= 2,
            "{} programs",
            built.programs.len()
        );
    }

    // Every strategy is built (slice 17): a Constant scallop is generated
    // and exported as the Parallel finish is.
    let Some(Operation::SurfaceFinish(op)) = project
        .operations
        .iter_mut()
        .find(|op| op.id() == &OperationId::new("o3"))
    else {
        panic!("the relief has a Surface Finish");
    };
    op.strategy = dc_project::FinishStrategy::ConstantScallop;
    let scallop = dc_job::generate_operation(&project, &OperationId::new("o3"));
    assert!(!scallop.findings.has_errors(), "{:?}", scallop.findings);
    assert_eq!(scallop.runs.len(), 1);
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    assert!(
        !built.programs.is_empty(),
        "the Constant scallop is exported"
    );

    // The cleanup after roughing is built (slice 18): a cleanup its tool
    // cannot cut, the ball nose's floors, is an error on the operation,
    // by name, and nothing is generated for it; the ball nose's walls
    // are generated and exported.
    let Some(Operation::SurfaceFinish(op)) = project
        .operations
        .iter_mut()
        .find(|op| op.id() == &OperationId::new("o3"))
    else {
        panic!("the relief has a Surface Finish");
    };
    op.cleanup = Some(dc_project::Cleanup {
        walls: true,
        floors: true,
    });
    let refused = dc_job::generate_operation(&project, &OperationId::new("o3"));
    assert!(refused.runs.is_empty());
    let [error] = &refused.findings.errors[..] else {
        panic!("{:?}", refused.findings.errors);
    };
    assert_eq!(
        error.message,
        "operation `o3` cleans up after roughing (floors) with tool `3.175 mm ball nose`, a ball-nose bit; the walls take an end mill or a ball nose, the floors an end mill: choose such a tool or clear the pass"
    );
    let Some(Operation::SurfaceFinish(op)) = project
        .operations
        .iter_mut()
        .find(|op| op.id() == &OperationId::new("o3"))
    else {
        panic!("the relief has a Surface Finish");
    };
    op.cleanup = Some(dc_project::Cleanup {
        walls: true,
        floors: false,
    });
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    assert!(
        !built.programs.is_empty(),
        "the cleanup's walls are exported"
    );
}

/// A Surface Rough or a Surface Finish whose tool lacks its feed, its
/// plunge rate or its spindle speed fails as every operation's does, at
/// validation, which
/// names the tool's field: no rate and no speed is invented, and no
/// program is written. (The generator refuses a missing rate itself,
/// whoever calls it: `dc-cam`'s `a_tool_without_a_rate_is_refused`.)
#[test]
fn a_surface_operation_needs_its_tools_rates_and_speed() {
    for (rough, field, said) in [
        (false, "feed", "tools[t2].feed_mm_min is not set"),
        (false, "plunge", "tools[t2].plunge_mm_min is not set"),
        (false, "rpm", "tools[t2].rpm is not set"),
        (true, "feed", "tools[t1].feed_mm_min is not set"),
        (true, "plunge", "tools[t1].plunge_mm_min is not set"),
        (true, "rpm", "tools[t1].rpm is not set"),
    ] {
        let mut project = relief_project();
        project.operations.retain(|op| {
            if rough {
                matches!(op, Operation::SurfaceRough(_))
            } else {
                matches!(op, Operation::SurfaceFinish(_))
            }
        });
        let id = if rough { "t1" } else { "t2" };
        let tool = project
            .tools
            .iter_mut()
            .find(|t| t.id == ToolId::new(id))
            .expect("the operation's tool");
        match field {
            "feed" => tool.feed_mm_min = None,
            "plunge" => tool.plunge_mm_min = None,
            _ => tool.rpm = None,
        }
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(built.programs.is_empty(), "{field}: a program was written");
        assert!(
            built
                .findings
                .errors
                .iter()
                .any(|e| e.message.contains(said)),
            "{field}: {:?}",
            built.findings.errors
        );
    }
}

/// The relief with a rectangle `id` of `width_mm` × `height_mm` at
/// (`x`, `y`): a Pocket's shape.
fn with_rect(project: &mut dc_project::Project, id: &str, at: (f64, f64), size: (f64, f64)) {
    use dc_geometry::{Point, Polyline, Transform};
    let definition = dc_project::FeatureDefinition {
        id: dc_project::DefinitionId::new(format!("d-{id}")),
        name: id.to_owned(),
        shape: None,
        profiles: vec![Polyline::rect(Point::new(0.0, 0.0), size.0, size.1)],
        model: None,
    };
    project.instances.push(dc_project::FeatureInstance {
        id: dc_project::InstanceId::new(id),
        definition: definition.id.clone(),
        transform: Transform::translate(at.0, at.1),
        name: id.to_owned(),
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

fn surface_rough(project: &mut dc_project::Project) -> &mut dc_project::SurfaceRoughOp {
    project
        .operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceRough(rough) => Some(rough),
            _ => None,
        })
        .expect("a rough")
}

fn surface_finish(project: &mut dc_project::Project) -> &mut dc_project::SurfaceFinishOp {
    project
        .operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceFinish(finish) => Some(finish),
            _ => None,
        })
        .expect("a finish")
}

/// The `surface_finish_outside_rough` warnings of `project`, as `build`
/// reports them.
fn outside_rough(project: &dc_project::Project) -> Vec<Finding> {
    dc_job::build(project, ProgramSplit::ProjectDefault, DATE)
        .findings
        .warnings
        .into_iter()
        .filter(|w| w.code.as_deref() == Some(dc_job::FINISH_OUTSIDE_ROUGH_CODE))
        .collect()
}

/// Phase 7, slice 12 (`docs/specs/phase-7/design.md`, "The safety pass";
/// functional spec, capability 148): a Surface Finish whose cutter can
/// be where no Surface Rough before it has cleared is warned of, on the
/// finish, with how far past the rough it reaches, which rough, and how
/// deep the stock it would meet is. The relief's rough goes round its
/// models (their outlines grown by twice its 3.175 mm radius and its
/// 0.5 mm skin, 7.35 mm); its finish over the whole stock reaches the
/// stock's far corner at (100, 0), which is 53.85 mm from the terrain's
/// corner at (80, 50), so 46.5 mm past the ring; 46.47 as the message
/// rounds it since the terrain's surface continues beside it (the
/// maintainer's decision of 2026-12-02), its sections reaching over the
/// whole area and the ring grown by what thinning them moves them.
#[test]
fn a_finish_past_its_rough_is_warned() {
    let mut project = relief_project();
    surface_finish(&mut project).boundary = dc_project::Boundary::WholeStock;
    let [typed] = &dc_job::finish_outside_rough(&project)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&project));
    };
    assert_eq!(typed.finish, OperationId::new("o3"));
    assert_eq!(typed.roughs, [OperationId::new("o2")]);
    let past_mm = typed.past_mm.expect("something is cleared");
    let expected_mm = 20.0_f64.hypot(50.0) - 7.35;
    assert!((past_mm - expected_mm).abs() < 0.05, "{past_mm}");
    // How deep its tool goes there, and not the stock top above its
    // floor (4 mm: the stock is 6 mm thick and the block stands on
    // 2 mm): beside the terrain the surface continues at the terrain's
    // edge, 3 mm up, over the whole stock, so the finish is nowhere
    // deeper than 3 mm, which is what it is told (2026-12-06).
    assert!((typed.depth_mm - 3.0).abs() < 1e-9, "{}", typed.depth_mm);
    let (finish_path, _) =
        dc_cam::generate_surface_finish(&project, surface_finish(&mut project.clone())).unwrap();
    let lowest = finish_path
        .moves
        .iter()
        .filter(|mv| mv.feed_mm_min.is_some())
        .map(|mv| mv.to.z)
        .fold(f64::INFINITY, f64::min);
    assert!((6.0 - lowest - typed.depth_mm).abs() < 1e-6, "{lowest}");

    let [warning] = &outside_rough(&project)[..] else {
        panic!("{:?}", outside_rough(&project));
    };
    assert_eq!(warning.tier, Tier::Warning);
    assert_eq!(warning.op.as_ref(), Some(&OperationId::new("o3")));
    assert_eq!(
        warning.message,
        "operation `o3`: its tool reaches 46.47 mm past what operation `o2` clears, where it would meet uncut stock up to 3 mm deep; widen the rough's boundary or narrow this operation's"
    );
    // The app raises it too, from the half of the pipeline it runs when
    // an operation failed.
    let checks = dc_job::project_checks(&project, &[]);
    assert!(
        checks
            .warnings
            .iter()
            .any(|w| w.code.as_deref() == Some(dc_job::FINISH_OUTSIDE_ROUGH_CODE)),
        "{checks:?}"
    );
}

/// A finish with no rough before it would meet the stock as deep as it
/// cuts (3 mm: the surface continues at the terrain's edge beside the
/// models), and is told so: none at all, a rough that is switched off, a
/// rough after it in the list, and a rough of another model are all no
/// rough.
#[test]
fn a_finish_with_no_rough_before_it_is_warned() {
    let none = "operation `o3`: no Surface Rough before it cuts its models, so its tool would meet uncut stock up to 3 mm deep; add a Surface Rough of the same models above it in the list";
    let message = |project: &dc_project::Project| {
        let [warning] = &outside_rough(project)[..] else {
            panic!("{:?}", outside_rough(project));
        };
        warning.message.clone()
    };

    let mut removed = relief_project();
    removed
        .operations
        .retain(|op| !matches!(op, Operation::SurfaceRough(_)));
    assert_eq!(message(&removed), none);

    let mut off = relief_project();
    surface_rough(&mut off).enabled = false;
    assert_eq!(message(&off), none);

    let mut after = relief_project();
    let last = after.operations.len() - 1;
    after.operations.swap(last - 1, last);
    assert_eq!(message(&after), none);

    // The rough cuts the block alone, the finish the terrain alone.
    let mut other = relief_project();
    surface_rough(&mut other).targets = vec![dc_project::InstanceId::new("i2")];
    surface_finish(&mut other).targets = vec![dc_project::InstanceId::new("i3")];
    assert!(message(&other).starts_with("operation `o3`: no Surface Rough before it"));

    // A finish that is switched off is not cut, and not warned of.
    let mut unticked = removed;
    surface_finish(&mut unticked).enabled = false;
    assert!(outside_rough(&unticked).is_empty());
}

/// A finish inside what its rough cleared is not warned of: the relief
/// as it is (a rough round the models leaves the ring a finish of no
/// larger a tool needs); the same with one tool for both and no skin,
/// where the ring is a thousandth wider than the finish's reach; both
/// over the whole stock; both inside one shape with one tool, where the
/// rough's cutter reaches the shape's edge as the finish's does (a
/// smaller finish tool reaches into the corners the rough left round,
/// and is told how far); and two roughs that clear it between them.
#[test]
fn a_finish_inside_its_rough_is_not_warned() {
    let relief = relief_project();
    assert!(
        outside_rough(&relief).is_empty(),
        "{:?}",
        outside_rough(&relief)
    );

    let mut same_tool = relief_project();
    surface_finish(&mut same_tool).tool = ToolId::new("t1");
    let rough = surface_rough(&mut same_tool);
    rough.leave_radial_mm = 0.0;
    rough.leave_axial_mm = 0.0;
    assert!(
        outside_rough(&same_tool).is_empty(),
        "{:?}",
        outside_rough(&same_tool)
    );

    let mut whole = relief_project();
    surface_rough(&mut whole).boundary = dc_project::Boundary::WholeStock;
    surface_finish(&mut whole).boundary = dc_project::Boundary::WholeStock;
    assert!(
        outside_rough(&whole).is_empty(),
        "{:?}",
        outside_rough(&whole)
    );

    let mut shaped = relief_project();
    with_rect(&mut shaped, "bed", (5.0, 40.0), (85.0, 40.0));
    let bed = dc_project::Boundary::Shapes {
        within: vec![dc_project::InstanceId::new("bed")],
        keep_out: Vec::new(),
    };
    surface_rough(&mut shaped).boundary = bed.clone();
    surface_finish(&mut shaped).boundary = bed;
    surface_finish(&mut shaped).tool = ToolId::new("t1");
    assert!(
        outside_rough(&shaped).is_empty(),
        "{:?}",
        outside_rough(&shaped)
    );
    // With the 3.175 mm ball the finish reaches into the shape's
    // corners, which the rough's 6.35 mm cutter left round: by the
    // difference of the radii times (√2 − 1), 0.66 mm, and it is told.
    surface_finish(&mut shaped).tool = ToolId::new("t2");
    let [corner] = &dc_job::finish_outside_rough(&shaped)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&shaped));
    };
    let expected_mm = (3.175 - 1.5875) * (2.0_f64.sqrt() - 1.0);
    let past_mm = corner.past_mm.expect("the rough cleared the bed");
    assert!((past_mm - expected_mm).abs() < 0.02, "{past_mm}");

    // A rough of each model, and a finish of both.
    let mut two = relief_project();
    surface_rough(&mut two).targets = vec![dc_project::InstanceId::new("i2")];
    let mut second = surface_rough(&mut two).clone();
    second.id = OperationId::new("o4");
    second.name = "Rough the terrain".into();
    second.targets = vec![dc_project::InstanceId::new("i3")];
    let at = two.operations.len() - 1;
    two.operations.insert(at, Operation::SurfaceRough(second));
    assert!(outside_rough(&two).is_empty(), "{:?}", outside_rough(&two));
    // Without the second, the finish reaches the terrain's ring, which
    // the first does not clear: both roughs that share a target are
    // named when there are two.
    surface_rough(&mut two).boundary = dc_project::Boundary::AroundModel;
    surface_finish(&mut two).boundary = dc_project::Boundary::WholeStock;
    let [warning] = &outside_rough(&two)[..] else {
        panic!("{:?}", outside_rough(&two));
    };
    assert!(
        warning
            .message
            .contains("past what operation `o2` and operation `o4` clear, where"),
        "{}",
        warning.message
    );
}

/// "A finish past its rough" with the boundary *To the model's edge*
/// (the maintainer's decision of 2026-12-06). A rough to the model's
/// edge leaves the stock outside the outline standing at the model's
/// rim. A finish that stops there too meets nothing, and is not warned
/// of, with either boundary on the rough. A finish *Around the model,
/// down to its base* after a rough to the edge goes on down the ring
/// the rough left whole: it is warned of, by the ball's diameter, the
/// ring its cutter needs round the outline.
#[test]
fn a_finish_down_to_the_base_after_a_rough_to_the_edge_is_warned() {
    use dc_project::Boundary::{AroundModel, ToModelEdge};
    let with = |rough: dc_project::Boundary, finish: dc_project::Boundary| {
        let mut project = relief_project();
        // The block a millimetre under the stock top, so that a rough
        // to its edge has a level: the stock over it and round it.
        let block = project
            .instances
            .iter_mut()
            .find(|i| i.id.as_str() == "i2")
            .expect("the block");
        (block.z_bottom_mm, block.z_top_mm) = (Some(1.0), Some(5.0));
        surface_rough(&mut project).targets = vec![dc_project::InstanceId::new("i2")];
        surface_rough(&mut project).boundary = rough;
        surface_finish(&mut project).targets = vec![dc_project::InstanceId::new("i2")];
        surface_finish(&mut project).boundary = finish;
        project
    };
    for (rough, finish) in [
        (ToModelEdge, ToModelEdge),
        (AroundModel, ToModelEdge),
        (AroundModel, AroundModel),
    ] {
        let project = with(rough.clone(), finish.clone());
        assert!(
            outside_rough(&project).is_empty(),
            "{rough:?} then {finish:?}: {:?}",
            outside_rough(&project)
        );
    }
    let project = with(ToModelEdge, AroundModel);
    let [warning] = &dc_job::finish_outside_rough(&project)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&project));
    };
    assert_eq!(warning.roughs, [OperationId::new("o2")]);
    let past_mm = warning.past_mm.expect("the rough cleared the outline");
    // The ring is the ball's diameter wide, and farthest at its corners.
    assert!((past_mm - 3.175 * 2.0_f64.sqrt()).abs() < 0.1, "{past_mm}");
}

/// What a Pocket cleared counts as cleared down to the Pocket's floor
/// (`dc_job::build`'s rule): a finish with no rough, round a block that
/// stands in a Pocket's recess, is not warned of when the recess is
/// wide enough for its cutter. In a tight recess the finish keeps the
/// recess's walls (functional 145: its cutter's edge stops at them), so
/// it is no longer warned of for passing them, which it does not; it is
/// told only of the corners the Pocket's larger cutter left round, and
/// of nothing at all with a cutter no smaller than the Pocket's. The
/// block is 20 × 10 at (10, 50); the ball's 1.5875 mm radius, round the
/// model, takes its cutter 3.175 mm past the outline where nothing
/// stops it.
#[test]
fn a_finish_in_a_tight_pocket_is_warned() {
    let in_recess = |at: (f64, f64), size: (f64, f64), depth_mm: f64| {
        let mut project = relief_project();
        project
            .operations
            .retain(|op| !matches!(op, Operation::SurfaceRough(_) | Operation::Profile(_)));
        with_rect(&mut project, "recess", at, size);
        project.operations.insert(
            0,
            Operation::Pocket(dc_project::PocketOp {
                id: OperationId::new("p1"),
                name: "Recess".into(),
                targets: vec![dc_project::InstanceId::new("recess")],
                depth: Some(Depth::Mm(depth_mm)),
                ..dc_project::test_support::sample_pocket()
            }),
        );
        surface_finish(&mut project).targets = vec![dc_project::InstanceId::new("i2")];
        project
    };
    // Walls 6 mm from the block all round, the recess 2 mm deep: the
    // finish's floor is the recess's, 4 mm, and everything its cutter
    // can be over was cleared to there.
    let roomy = in_recess((4.0, 44.0), (32.0, 22.0), 2.0);
    assert!(
        outside_rough(&roomy).is_empty(),
        "{:?}",
        outside_rough(&roomy)
    );

    // Walls 2 mm from the block, nearer than the cutter's 3.175 mm
    // reach: the finish stops at them. With the Pocket's own 6.35 mm
    // end mill it is over nothing the Pocket did not clear.
    let mut tight = in_recess((8.0, 48.0), (24.0, 14.0), 2.0);
    surface_finish(&mut tight).tool = ToolId::new("t1");
    assert!(
        outside_rough(&tight).is_empty(),
        "{:?}",
        outside_rough(&tight)
    );
    // Nor with a rough round the block before it, which the recess
    // bounds as it bounds the finish.
    let mut roughed = tight.clone();
    let mut rough = surface_rough(&mut relief_project()).clone();
    rough.targets = vec![dc_project::InstanceId::new("i2")];
    roughed.operations.insert(1, Operation::SurfaceRough(rough));
    assert!(
        outside_rough(&roughed).is_empty(),
        "{:?}",
        outside_rough(&roughed)
    );
    // With the 3.175 mm ball its cutter reaches into the recess's
    // corners, which the Pocket's 6.35 mm cutter left round: by the
    // difference of the radii times (√2 − 1), 0.66 mm, and no farther:
    // before the walls were kept it was 1.175 mm past them and more.
    surface_finish(&mut tight).tool = ToolId::new("t2");
    let [typed] = &dc_job::finish_outside_rough(&tight)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&tight));
    };
    assert!(typed.roughs.is_empty());
    let past_mm = typed.past_mm.expect("the Pocket cleared something");
    let expected_mm = (3.175 - 1.5875) * (2.0_f64.sqrt() - 1.0);
    assert!((past_mm - expected_mm).abs() < 0.02, "{past_mm}");
    // As deep as the ball goes in those corners, which is hardly at
    // all: its centre keeps its radius from both walls, 2 mm from the
    // block, so it rests on the block's top corner (2 − r)√2 from its
    // axis, r − √(r² − 2(2 − r)²) = 0.111 mm down. (The recess's
    // depth, 2 mm, was said until 2026-12-06.)
    let radius_mm = 1.5875_f64;
    let resting_mm = radius_mm - (radius_mm * radius_mm - 2.0 * (2.0 - radius_mm).powi(2)).sqrt();
    assert!(
        typed.depth_mm <= resting_mm + 1e-6 && typed.depth_mm > resting_mm - 0.03,
        "{} mm, where the ball rests {resting_mm} mm down",
        typed.depth_mm
    );
    let [warning] = &outside_rough(&tight)[..] else {
        panic!("{:?}", outside_rough(&tight));
    };
    assert!(
        warning.message.starts_with(
            "operation `o3`: no Surface Rough before it cuts its models, and its tool reaches 0.66"
        ) && warning
            .message
            .contains(" mm past what the Pockets before it clear, where it would meet uncut stock up to 0.1 mm deep"),
        "{}",
        warning.message
    );

    // A Pocket after the finish has cleared nothing when the finish
    // runs, and one that is switched off never does.
    let mut late = in_recess((4.0, 44.0), (32.0, 22.0), 2.0);
    let pocket = late.operations.remove(0);
    late.operations.push(pocket);
    assert_eq!(dc_job::finish_outside_rough(&late).len(), 1);
    assert_eq!(dc_job::finish_outside_rough(&late)[0].past_mm, None);
}
