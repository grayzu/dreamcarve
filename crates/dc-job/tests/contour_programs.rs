// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A contour heightmap's programs on all six post-processors (contour
//! heightmap addendum, acceptance 218, S23–S27 and S31): the generated
//! pond roughed with a 1/4 in end mill, going up and going down, with a
//! Band margin and with each Rest, every program through the export
//! safety pass, and its written moves read back: none below the model's
//! bottom, a floor at every layer's height, nothing outside the stock,
//! and no move's tip below the model's surface where it stands.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::DATE;
use dc_geometry::Point;
use dc_import::contour::pond::{self, Habit, PageUnits, Pond};
use dc_import::contour::read_regions;
use dc_job::ProgramSplit;
use dc_job::model::{ContourChoice, ContourFile, add, footprint_outline, place_contour};
use dc_project::test_support::{sample_project, sample_surface_rough};
use dc_project::{
    Boundary, ModelShape, Operation, PostProcessorRef, Project, RestLevel, SurfaceRoughOp, ToolId,
};

/// Every post-processor DreamCarve ships.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

const THICKNESS_MM: f64 = 18.0;

/// The pond's Depth: six levels 1.5 mm apart.
const DEPTH_MM: f64 = 7.5;

/// How near a written floor is to its layer's height: the programs are
/// written to three decimals in millimetres.
const WRITTEN_MM: f64 = 1e-3;

/// One way of reading and cutting the pond.
struct Case {
    what: &'static str,
    habit: Habit,
    inverted: bool,
    margin_mm: f64,
    rest: Option<RestLevel>,
    /// Whether the page's own region is left out, so the drawing has
    /// something round it.
    page_left_out: bool,
    boundary: Boundary,
}

const CASES: [Case; 4] = [
    Case {
        what: "stacked sheets going up",
        habit: Habit::Stacked,
        inverted: false,
        margin_mm: 0.0,
        rest: None,
        page_left_out: false,
        boundary: Boundary::ToModelEdge,
    },
    Case {
        what: "nested shapes going down, the Rest at the Top",
        habit: Habit::Nested,
        inverted: true,
        margin_mm: 0.0,
        rest: None,
        page_left_out: false,
        boundary: Boundary::ToModelEdge,
    },
    Case {
        what: "a mountain going up, Band margin 3 mm, the Rest cleared",
        habit: Habit::Nested,
        inverted: false,
        margin_mm: 3.0,
        rest: Some(RestLevel::Bottom),
        page_left_out: true,
        boundary: Boundary::WholeStock,
    },
    Case {
        what: "a lake going down, Band margin 3 mm, the Rest cleared",
        habit: Habit::Nested,
        inverted: true,
        margin_mm: 3.0,
        rest: Some(RestLevel::Bottom),
        page_left_out: true,
        boundary: Boundary::WholeStock,
    },
];

fn stock() -> Project {
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(THICKNESS_MM);
    project
}

/// The pond added and roughed as `case` says.
fn roughed(case: &Case) -> Project {
    let text = pond::pond_svg(&Pond {
        habit: case.habit,
        units: PageUnits::Mm,
    });
    let (read, _) = read_regions(text.as_bytes(), 0).unwrap();
    let project = stock();
    let mut placed = place_contour(
        &project,
        &[ContourFile {
            name: "pond.svg".into(),
            read,
            source: None,
        }],
        &ContourChoice {
            name: "Pond".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: DEPTH_MM,
            inverted: case.inverted,
            margin_mm: case.margin_mm,
            rest: case.rest,
            width_mm: None,
        },
    )
    .unwrap();
    if case.page_left_out {
        let ModelShape::Contour(contour) = &mut placed.models[0].shape else {
            panic!("not a contour heightmap");
        };
        contour.rows[0].include = false;
        placed.definitions[0].profiles = footprint_outline(contour).unwrap();
    }
    let mut project = add(&project, &placed).unwrap();
    let target = project.instances.last().unwrap().id.clone();
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            targets: vec![target],
            tool: ToolId::new("t1"),
            leave_radial_mm: 0.0,
            leave_axial_mm: 0.0,
            boundary: case.boundary.clone(),
            ..sample_surface_rough()
        }));
    project
}

fn placed_terraces(project: &Project) -> dc_geometry::terrace::Terraces {
    let model = project.models.last().unwrap();
    let inst = project.instances.last().unwrap();
    let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
    model
        .local_terraces()
        .unwrap()
        .unwrap()
        .placed(inst.transform, |f| bottom + f * (top - bottom))
        .unwrap()
}

/// One move as written: its motion word and where it ends, work
/// coordinates in mm.
#[derive(Debug, Clone, Copy)]
struct Move {
    motion: u8,
    to: [f64; 3],
}

/// The moves of `text`, read with modal motion and coordinates: each
/// word a letter and a number, spaces or none between words; comments
/// in parentheses and after `;` skipped. A program in inches is refused.
fn moves(text: &str) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at = [0.0_f64; 3];
    let mut motion = 0_u8;
    for raw in text.lines() {
        let mut line = String::new();
        let mut depth = 0;
        for c in raw.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ';' if depth == 0 => break,
                _ if depth == 0 => line.push(c),
                _ => {}
            }
        }
        let chars: Vec<char> = line.chars().collect();
        let mut words: Vec<(char, f64)> = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let letter = chars[i].to_ascii_uppercase();
            if !letter.is_ascii_alphabetic() {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while j < chars.len()
                && (chars[j].is_ascii_digit()
                    || chars[j] == '.'
                    || chars[j] == '-'
                    || chars[j] == '+'
                    || chars[j] == ' ')
            {
                j += 1;
            }
            let number: String = chars[i + 1..j].iter().filter(|c| **c != ' ').collect();
            if let Ok(value) = number.parse::<f64>() {
                words.push((letter, value));
            }
            i = j;
        }
        let mut moved = false;
        for (letter, value) in &words {
            match letter {
                'G' if *value == 20.0 => panic!("a program in inches"),
                'G' if [0.0, 1.0, 2.0, 3.0].contains(value) => {
                    motion = *value as u8;
                }
                'X' => {
                    at[0] = *value;
                    moved = true;
                }
                'Y' => {
                    at[1] = *value;
                    moved = true;
                }
                'Z' => {
                    at[2] = *value;
                    moved = true;
                }
                _ => {}
            }
        }
        if moved {
            out.push(Move { motion, to: at });
        }
    }
    out
}

/// Acceptance 218 and S23–S27 on six post-processors: every case's
/// programs pass the export safety pass, and read back, every cutting
/// move is above the model's bottom, within the stock, and not below
/// the model's surface at its tip; and each layer's height is a floor.
#[test]
fn the_pond_rough_is_safe_on_six_posts_up_and_down_with_a_band_and_each_rest() {
    for case in &CASES {
        let project = roughed(case);
        let terraces = placed_terraces(&project);
        for post in POSTS {
            let what = format!("{}, {post}", case.what);
            let mut project = project.clone();
            project.post_processor = PostProcessorRef::latest(post).unwrap();
            let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
            assert!(
                built.findings.errors.is_empty(),
                "{what}: {:?}",
                built.findings.errors
            );
            assert!(!built.programs.is_empty(), "{what}");
            let mut floors: Vec<f64> = Vec::new();
            let mut cutting = 0;
            for program in &built.programs {
                for mv in moves(&program.text) {
                    let [x, y, z] = mv.to;
                    // Work zero at the stock's top, bottom-left corner.
                    assert!(
                        z >= -DEPTH_MM - WRITTEN_MM,
                        "{what}: {mv:?} below the model"
                    );
                    if mv.motion == 0 || z >= -WRITTEN_MM {
                        continue;
                    }
                    cutting += 1;
                    assert!(
                        (-WRITTEN_MM..=200.0 + WRITTEN_MM).contains(&x)
                            && (-WRITTEN_MM..=140.0 + WRITTEN_MM).contains(&y),
                        "{what}: {mv:?} outside the stock"
                    );
                    let surface = terraces.height_at(Point::new(x, y)) - THICKNESS_MM;
                    assert!(
                        z >= surface - WRITTEN_MM,
                        "{what}: {mv:?} below the surface at {surface}"
                    );
                    if !floors.iter().any(|f| (f - z).abs() <= WRITTEN_MM) {
                        floors.push(z);
                    }
                }
            }
            assert!(cutting > 1_000, "{what}: {cutting} cutting moves");
            for layer in 1..=5 {
                let z = -1.5 * f64::from(layer);
                assert!(
                    floors.iter().any(|f| (f - z).abs() <= WRITTEN_MM),
                    "{what}: no floor at {z}: {floors:?}"
                );
            }
        }
    }
}

/// S31 on six post-processors: a layer past the stock (a Top above it,
/// a Depth through its bottom) stops export, and no program is written.
#[test]
fn a_layer_past_the_stock_writes_no_program_on_six_posts() {
    for (top, bottom) in [(19.0, 11.5), (18.0, -1.0)] {
        let mut project = roughed(&CASES[0]);
        let inst = project.instances.last_mut().unwrap();
        inst.z_top_mm = Some(top);
        inst.z_bottom_mm = Some(bottom);
        for post in POSTS {
            project.post_processor = PostProcessorRef::latest(post).unwrap();
            let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
            assert!(built.programs.is_empty(), "{post}: {top} {bottom}");
            assert!(
                built
                    .findings
                    .errors
                    .iter()
                    .any(|e| e.code.as_deref() == Some("contour_depth_out_of_stock")
                        || e.message.contains("outside the stock")),
                "{post}: {:?}",
                built.findings.errors
            );
        }
    }
}
