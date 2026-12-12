// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! S37 in the safety pass (`docs/specs/phase-7/rest-rough.md`, S37 and
//! acceptance 253 and 254): a rest rough's program moves below the stock
//! top only inside what it cuts. The fixture is three blocks in a row
//! with a 4 mm slot between the first two, which the 6.35 mm rough
//! cannot enter and its 3.175 mm rest can. A good program passes on
//! three post-processors; one block of it changed to cross stock the
//! rough cleared, at a level, by a rapid or by a falling feed, is
//! refused.

use super::*;

/// The blocks' bottom and the stock's thickness, mm.
const BOTTOM_MM: f64 = 6.0;
const THICKNESS_MM: f64 = 18.0;

/// Three blocks 10 × 30 mm from (10, 10), 4 and 2.5 mm apart, from 6 mm
/// to the stock's top, on a 70 × 50 mm stock; the rough `rough` with
/// the 6.35 mm end mill and its rest `rest` with a 3.175 mm one (`t5`),
/// 0.3 mm left each way.
fn slotted() -> Project {
    let xs = [0.0, 14.0, 26.5];
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    for x in xs {
        let block = shapes::block(
            Point3::new(x, 0.0, 0.0),
            Point3::new(x + 10.0, 30.0, THICKNESS_MM - BOTTOM_MM),
        );
        let base = u32::try_from(positions.len()).unwrap();
        positions.extend_from_slice(block.positions());
        triangles.extend(
            block
                .triangles()
                .iter()
                .map(|[a, b, c]| [a + base, b + base, c + base]),
        );
    }
    let mesh = TriMesh::new(positions, triangles).unwrap();
    let mut project = bare(70.0, 50.0, THICKNESS_MM);
    project.tools.push(Tool {
        id: dc_project::ToolId::new("t5"),
        name: "3.175 mm end mill".into(),
        diameter_mm: 3.175,
        ..tool_6_35_upcut()
    });
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "s",
        Some("m1"),
        Polyline::rect(Point::new(0.0, 0.0), 36.5, 30.0),
        (10.0, 10.0),
        Some((BOTTOM_MM, THICKNESS_MM)),
    );
    let big = SurfaceRoughOp {
        id: OperationId::new("rough"),
        ..rough(&["s"], 0.3)
    };
    let rest = SurfaceRoughOp {
        id: OperationId::new("rest"),
        name: "Rest".into(),
        tool: dc_project::ToolId::new("t5"),
        rest_of: Some(OperationId::new("rough")),
        ..big.clone()
    };
    project.operations = vec![Operation::SurfaceRough(big), Operation::SurfaceRough(rest)];
    project
}

/// The rest's own program on `post` in millimeters, as written and read
/// back.
fn written(post: &str) -> Written {
    static CUT: OnceLock<(Project, Vec<EmitOp>)> = OnceLock::new();
    let (project, ops) = CUT.get_or_init(|| {
        let project = slotted();
        let ops = generated(&project);
        (project, ops)
    });
    let project = on_post(project, post, Units::Mm);
    let one: Vec<EmitOp> = ops
        .iter()
        .filter(|o| o.op.id().as_str() == "rest")
        .cloned()
        .collect();
    let entry = one.first().expect("the rest").clone();
    let (programs, _) = emit_programs(&project, &one, ProgramSplit::ProjectDefault, DATE)
        .unwrap_or_else(|e| panic!("the rest on {post}: {e}"));
    let [program] = &programs[..] else {
        panic!("{} programs for one operation", programs.len());
    };
    let definition = project.post_processor.resolve().unwrap();
    let transform = MachineTransform::new(&project, &definition).unwrap();
    let model = CycleModel {
        units: transform.output_units(),
        ..CycleModel::of(&definition)
    };
    let blocks = parse_program_with(&program.text, &model).unwrap();
    Written {
        project,
        op: entry.op,
        tool: entry.tool,
        text: program.text.clone(),
        blocks,
        transform,
    }
}

/// The text of `written` with `line` added after line `after`.
fn with_line_after(written: &Written, after: usize, line: &str) -> String {
    let mut out = String::new();
    for (index, text) in written.text.lines().enumerate() {
        out.push_str(text);
        out.push('\n');
        if index + 1 == after {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// A level cut in the slot below the stock top, its line and its end:
/// the one ending deepest into the slot.
fn in_slot(written: &Written) -> (usize, Point3) {
    let (line, _, to) = written.pick(|from, to| {
        ((from.z - to.z).abs() < 1e-6
            && (to.x - 22.0).abs() < 0.2
            && (10.0..42.0).contains(&to.y)
            && to.z < THICKNESS_MM - 1.0)
            .then_some(to.y)
    });
    (line, to)
}

/// `to` in machine words: `G<code> X Y Z`, with a feed for a cut.
fn words(written: &Written, code: u8, to: Point3) -> String {
    let m = written.transform.to_machine(to);
    let feed = if code == 0 { "" } else { " F500" };
    format!("G{code} X{:.4} Y{:.4} Z{:.4}{feed}", m.x, m.y, m.z)
}

/// Acceptance 253: the rough's and the rest's programs pass the whole
/// safety pass (S23 to S27 and S37) on GRBL, LinuxCNC and Mach3.
#[test]
fn a_rest_rough_passes_on_three_posts() {
    let project = slotted();
    let ops = generated(&project);
    for post in ["grbl", "linuxcnc", "mach3"] {
        let on = on_post(&project, post, Units::Mm);
        emit_programs(&on, &ops, ProgramSplit::ProjectDefault, DATE)
            .unwrap_or_else(|e| panic!("{post}: {e}"));
    }
}

/// S37, sabotaged. From a level cut in the slot, a feed at that level
/// out of the slot's mouth to where the rough's ring runs (the rest's
/// own area, 1.8875 mm past the blocks, more than its radius from what
/// the rough left), a rapid there, and a feed falling there, are each
/// refused with `RestOutsideItsAreas` on that line; the program itself
/// passes.
#[test]
fn s37_refuses_a_move_through_stock_the_rough_cleared() {
    for post in ["grbl", "linuxcnc", "mach3"] {
        let written = written(post);
        written.held(&written.text).unwrap();
        let (line, to) = in_slot(&written);
        let out = Point3::new(22.0, 40.0 + 1.8875, to.z);
        for (code, end) in [
            (1, out),
            (0, out),
            (1, Point3::new(out.x, out.y, to.z - 0.5)),
        ] {
            let text = with_line_after(&written, line, &words(&written, code, end));
            let result = written.held(&text);
            assert!(
                matches!(
                    &result,
                    Err(ExportError::RestOutsideItsAreas { op, line: at, .. })
                        if op.as_str() == "rest" && *at == line + 1
                ),
                "{post}, G{code} to {end:?} after line {line}: {result:?}"
            );
        }
    }
}
