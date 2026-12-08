// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The test part of sub-phase 7.7 (`docs/specs/phase-7/two-sided.md`,
//! "Test part"; design, "Test plan → The test part and the pictures"):
//! DreamCarve's generated spoon, 250 × 60 × 22 mm, centred in 25 mm
//! stock turned over left to right, with four alignment holes and their
//! Drill, a Surface Rough with the 1/4 in end mill and a Parallel
//! Surface Finish with the 1/8 in ball nose *To the model's edge* on each
//! side (*Past the edge line* 2 mm), and four model tabs. The project is
//! `tests/fixtures/book/spoon.dcv`, which the quick start's command-line
//! steps make and `quick_start.rs` holds to them; its tools' feeds,
//! plunge rates and speeds are the quick start's stated examples.
//!
//! Its programs are generated once and written by each of the six
//! post-processors, in millimetres and in inches, with its own split,
//! and in millimetres with the other split it has (`dc-gcode`'s
//! `the_ball_and_the_spoon_pass_on_six_posts_and_both_splits` writes
//! the spoon alone with every split). `tests/expected/spoon/digests` holds a digest of
//! each case's programs, and `tests/expected/spoon/` the grblHAL
//! programs in millimetres, the chapter's, in full. To write them again
//! after a change that is meant to change them, and say why in the
//! commit:
//!
//! ```sh
//! DC_BLESS=1 cargo test -p dc-job --test sides spoon
//! ```

use dc_job::{EstimateConfig, ProgramSplit};
use dc_project::{Face, PostProcessorRef, Project, ToolChangeMode, Units};

use crate::common::{load_dcv, repo_root};

/// The date the programs are written with.
const DATE: &str = "2026-12-07";

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// FNV-1a, 64 bits, over `parts`, each followed by a separator no text
/// holds (as `one_sided.rs` digests).
fn digest<'a>(parts: impl IntoIterator<Item = &'a str>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |byte: u8| {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for part in parts {
        part.bytes().for_each(&mut eat);
        eat(0xff);
    }
    hash
}

/// The test part's project.
fn spoon_project() -> Project {
    load_dcv(&repo_root().join("tests/fixtures/book/spoon.dcv"))
}

/// The splits written for `project`'s post-processor: its own, and the
/// other where it differs: a program a tool where it changes tools in a
/// program, one program where it has `M6` but writes a program a tool.
/// (Asking a post-processor for its own split again writes the same
/// programs, so it is not asked twice.)
fn splits(project: &Project) -> Vec<(ProgramSplit, &'static str)> {
    let post = project.post_processor.resolve().expect("a bundled post");
    let mut splits = vec![(ProgramSplit::ProjectDefault, "default")];
    match post.tool_change.mode {
        ToolChangeMode::M6 => splits.push((ProgramSplit::ProgramPerTool, "per-tool")),
        ToolChangeMode::SeparatePrograms if post.tool_change.has_m6() => {
            splits.push((ProgramSplit::OneProgram, "one-program"));
        }
        ToolChangeMode::SeparatePrograms => {}
    }
    splits
}

/// One case of [`the_spoon_exports_on_six_posts_and_both_splits`]:
/// `generated` written by `project`'s post-processor with `split`, each
/// program checked; its digest line, and each program's name and text.
fn written(
    project: &Project,
    generated: &[dc_job::EmitOp],
    split: ProgramSplit,
    case: &str,
    thickness_mm: f64,
) -> (String, Vec<(String, String)>) {
    let finished = dc_job::finish(project, generated, split, DATE, &EstimateConfig::default());
    assert!(
        finished.findings.errors.is_empty(),
        "{case}: {:?}",
        finished.findings.errors
    );
    assert!(finished.programs.len() >= 2, "{case}: one side's programs");
    let mut parts: Vec<&str> = Vec::new();
    let mut seen_bottom = false;
    for row in &finished.programs {
        let program = &row.program;
        let face = program.face.unwrap_or_else(|| panic!("{case}: no side"));
        // Top first, then bottom: never back.
        assert!(
            !(seen_bottom && face == Face::Top),
            "{case}: a top program after the bottom's"
        );
        seen_bottom |= face == Face::Bottom;
        let name = &row.name;
        assert!(
            name.starts_with(&format!("spoon-{}-", face.as_str())),
            "{case}: {name}"
        );
        // S28: the header names its side, and only its own.
        let (own, other) = match face {
            Face::Top => ("Side 1 of 2: top", "Side 2 of 2: bottom"),
            Face::Bottom => ("Side 2 of 2: bottom", "Side 1 of 2: top"),
        };
        let header: Vec<&str> = program.text.lines().take(8).collect();
        assert!(
            header.iter().any(|l| l.contains(own)),
            "{case}, {name}: {header:?}"
        );
        assert!(
            !program.text.lines().any(|l| l.contains(other)),
            "{case}, {name} names both sides"
        );
        if face == Face::Bottom {
            assert!(
                header
                    .iter()
                    .any(|l| l.contains("Stock turned over left to right")),
                "{case}, {name}: {header:?}"
            );
        }
        // S23 from what was written: nothing below the bed but the
        // written rounding (the Drill goes to the bed exactly, 0.98425 in,
        // written -0.9843).
        let deepest = program.extents.z.expect("it moves in Z").min;
        let (bed, rounding) = match program.extents.units {
            Units::Mm => (-thickness_mm, 0.0005),
            Units::Inch => (-thickness_mm / 25.4, 0.000_05),
        };
        assert!(
            deepest >= bed - rounding - 1e-9,
            "{case}, {name}: Z {deepest}"
        );
        parts.push(name);
        parts.push(&program.text);
    }
    assert!(seen_bottom, "{case}: no bottom program");
    let line = format!(
        "{case} {} {:016x}\n",
        finished.programs.len(),
        digest(parts)
    );
    let programs = finished
        .programs
        .iter()
        .map(|row| (row.name.clone(), row.program.text.clone()))
        .collect();
    (line, programs)
}

/// Acceptance 204 (S28) on the test part, through the pipeline: the
/// project checks clean (the never-loose check holds it by its four
/// tabs); on every post-processor, both units and every split, every
/// program has passed the safety pass, belongs to one side, says so in
/// its header (and how the stock lies for the bottom), comes in the
/// order top then bottom, is named by its side, and goes no deeper than
/// the stock (the Drill's through cut has no allowance). Each case is
/// its committed digest, and the chapter's grblHAL programs their
/// committed files.
#[test]
fn the_spoon_exports_on_six_posts_and_both_splits() {
    let project = spoon_project();
    assert!(project.stock.sides.is_two());
    assert_eq!(project.model_tabs.len(), 4);
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty() && built.findings.warnings.is_empty(),
        "{:?}",
        built.findings
    );
    let generated = built.generated.expect("every operation generates");
    let thickness_mm = project.stock.thickness_mm.expect("a thickness");

    let dir = repo_root().join("crates/dc-job/tests/expected/spoon");
    let bless = std::env::var_os("DC_BLESS").is_some();
    let mut cases = Vec::new();
    for post in POSTS {
        for units in [Units::Mm, Units::Inch] {
            let mut on_post = project.clone();
            on_post.post_processor = PostProcessorRef::latest(post).expect("a bundled post");
            on_post.display_units = units;
            for (split, split_name) in splits(&on_post) {
                if units == Units::Inch && split != ProgramSplit::ProjectDefault {
                    continue;
                }
                cases.push((
                    on_post.clone(),
                    split,
                    format!("{post} {units:?} {split_name}"),
                ));
            }
        }
    }
    // Each case's safety pass makes both sides' surfaces again, so the
    // cases are written side by side.
    let results: Vec<(String, Vec<(String, String)>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = cases
            .iter()
            .map(|(on_post, split, case)| {
                let generated = &generated;
                scope.spawn(move || written(on_post, generated, *split, case, thickness_mm))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e))
            })
            .collect()
    });

    let mut digests = String::new();
    let mut files = std::collections::BTreeSet::new();
    for ((_, split, case), (line, programs)) in cases.iter().zip(&results) {
        digests.push_str(line);
        if !(case.starts_with("grblhal Mm") && *split == ProgramSplit::ProjectDefault) {
            continue;
        }
        for (name, text) in programs {
            let path = dir.join(name);
            if bless {
                std::fs::create_dir_all(&dir).expect("the directory");
                std::fs::write(&path, text).expect("written");
            }
            let committed = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}; run with DC_BLESS=1", path.display()));
            assert!(
                &committed == text,
                "{name} is not tests/expected/spoon/{name}; if the change is meant, run with DC_BLESS=1"
            );
            files.insert(name.clone());
        }
    }
    let path = dir.join("digests");
    if bless {
        std::fs::write(&path, &digests).expect("written");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run with DC_BLESS=1", path.display()));
    assert!(
        committed == digests,
        "the spoon's programs are not tests/expected/spoon/digests; if the change is meant, run with DC_BLESS=1\nnow:\n{digests}"
    );
    files.insert("digests".to_owned());
    files.insert("README.md".to_owned());
    let on_disk: std::collections::BTreeSet<String> = std::fs::read_dir(&dir)
        .expect("tests/expected/spoon")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        on_disk, files,
        "no committed program is left that nothing writes"
    );
}
