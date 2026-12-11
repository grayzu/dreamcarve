// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve simulate` (phase 6 functional spec, capability 125;
//! acceptance 131, 153): the report and the picture of the committed
//! projects, the files it will and will not write over, what it refuses,
//! `--until`, `--board` and `--cell`; and, for a project with a model,
//! its gouges and `--gouge-over` (phase 7 functional spec, capability
//! 153; acceptance 193). For a two-sided project (two-sided functional
//! spec, capabilities 166 and 168): the report a side with the turn
//! between and what is left between the faces, a picture a face, and
//! `--side`.

use super::*;

/// A committed project of `tests/fixtures/`.
fn project(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

/// What `simulate` is expected to say of `name`, and its picture.
fn expected(name: &str) -> (String, PathBuf) {
    let dir = project("simulate");
    let text = std::fs::read_to_string(dir.join(format!("{name}.txt"))).expect("the report");
    (text, dir.join(format!("{name}.png")))
}

/// A 16-bit grayscale PNG's size and samples.
fn gray16(path: &Path) -> ((u32, u32), Vec<u16>) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("a PNG");
    let info = reader.info();
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    assert_eq!(info.bit_depth, png::BitDepth::Sixteen);
    let size = (info.width, info.height);
    let mut buffer = vec![0; reader.output_buffer_size().expect("a size")];
    reader.next_frame(&mut buffer).expect("the pixels");
    let (pairs, _) = buffer.as_chunks::<2>();
    let samples = pairs.iter().map(|pair| u16::from_be_bytes(*pair)).collect();
    (size, samples)
}

/// The report, less the line that names the picture's path, and that
/// line.
fn split_report(out: &Output) -> (String, Option<String>) {
    let text = stdout(out);
    let wrote = text
        .lines()
        .find(|l| l.starts_with("Wrote heightmap "))
        .map(str::to_owned);
    let rest: String = text
        .lines()
        .filter(|l| !l.starts_with("Wrote heightmap "))
        .map(|l| format!("{l}\n"))
        .collect();
    (rest, wrote)
}

/// Acceptance 153: for the plaque and the sign at Standard, and the
/// lettered inlay's male board at Draft, the report is the committed
/// text and every pixel of the picture is within one level of the
/// committed one (a tool's angle goes through the platform's `tan`, so a
/// height may differ in its last bit from one platform to another).
#[test]
fn the_report_and_the_picture_of_each_fixture() {
    let dir = work_dir("simulate_report_and_picture");
    for (name, dcv, extra) in [
        ("plaque", "plaque.dcv", &[][..]),
        ("sign", "sign.dcv", &[][..]),
        (
            "dc-male",
            "dc.dcv",
            &["--board", "male", "--quality", "draft"][..],
        ),
    ] {
        let picture = dir.join(format!("{name}.png"));
        let mut args = vec![
            "simulate".to_owned(),
            project(dcv).to_string_lossy().into_owned(),
            "--out".to_owned(),
            picture.to_string_lossy().into_owned(),
        ];
        args.extend(extra.iter().map(|a| (*a).to_owned()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run(&dir, &args);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", stderr(&out));
        let (report, wrote) = split_report(&out);
        let (want, want_picture) = expected(name);
        assert_eq!(report, want, "{name}");
        let wrote = wrote.unwrap_or_else(|| panic!("{name}: no picture line"));
        assert!(
            wrote.contains("16-bit: white is the board's top, black its bottom"),
            "{wrote}"
        );

        let (size, got) = gray16(&picture);
        let (want_size, want) = gray16(&want_picture);
        assert_eq!(size, want_size, "{name}");
        let worst = got
            .iter()
            .zip(&want)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .expect("pixels");
        assert!(worst <= 1, "{name}: a pixel is {worst} levels off");
        // White is the top and black the bottom: an uncut corner of the
        // stock, and a cell the outline cut through.
        assert_eq!(got[0], u16::MAX, "{name}: the top-left corner is uncut");
        assert!(got.contains(&0), "{name}: something is cut through");
    }
}

/// `--out` writes over nothing, or over a picture `simulate` wrote
/// before, and over no other file; it must name a `.png`, and not the
/// project.
#[test]
fn a_file_that_is_not_its_picture_is_kept() {
    let dir = work_dir("simulate_out_path");
    let dcv = project("plaque.dcv");
    let dcv = dcv.to_string_lossy();
    let simulate = |out: &str| {
        run(
            &dir,
            &["simulate", &dcv, "--quality", "draft", "--out", out],
        )
    };

    // Someone's own picture, and a file that is no picture at all.
    std::fs::copy(project("photo").join("gradient.png"), dir.join("mine.png")).ok();
    if !dir.join("mine.png").exists() {
        std::fs::write(dir.join("mine.png"), b"not a png at all").expect("written");
    }
    std::fs::write(dir.join("notes.png"), b"not a png at all").expect("written");
    for kept in ["mine.png", "notes.png"] {
        let before = std::fs::read(dir.join(kept)).expect("read");
        let out = simulate(kept);
        assert_eq!(out.status.code(), Some(1), "{kept}");
        assert!(
            stderr(&out).contains("exists and is not a DreamCarve heightmap"),
            "{}",
            stderr(&out)
        );
        assert_eq!(
            std::fs::read(dir.join(kept)).expect("read"),
            before,
            "{kept} was changed"
        );
    }
    // A new file is written, and written over by the next run.
    let out = simulate("stock.png");
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let first = std::fs::read(dir.join("stock.png")).expect("the picture");
    let out = run(
        &dir,
        &[
            "simulate",
            &dcv,
            "--quality",
            "draft",
            "--until",
            "op3",
            "--out",
            "stock.png",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_ne!(
        std::fs::read(dir.join("stock.png")).expect("the picture"),
        first
    );
    // Not a .png; the project itself.
    let out = simulate("stock.tiff");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("--out must name a .png file"),
        "{}",
        stderr(&out)
    );
    std::fs::copy(project("plaque.dcv"), dir.join("copy.png")).expect("copied");
    let out = run(&dir, &["simulate", "copy.png", "--out", "copy.png"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("is the project file"),
        "{}",
        stderr(&out)
    );
}

/// A project `check` refuses is refused by `simulate` with `check`'s
/// error lines, and nothing is written.
#[test]
fn a_refused_project_is_refused_as_check_refuses_it() {
    let dir = work_dir("simulate_refused");
    let text = std::fs::read_to_string(project("plaque.dcv")).expect("the plaque");
    // The stock's thickness unset: the first thing a new project lacks.
    let unset = text.replacen("\"thickness_mm\": 11.8", "\"thickness_mm\": null", 1);
    assert_ne!(unset, text);
    std::fs::write(dir.join("plaque.dcv"), unset).expect("written");

    let check = run(&dir, &["check", "plaque.dcv"]);
    let errors: Vec<String> = stdout(&check)
        .lines()
        .filter(|l| l.contains(": error: "))
        .map(str::to_owned)
        .collect();
    assert!(!errors.is_empty(), "{}", stdout(&check));

    let out = run(&dir, &["simulate", "plaque.dcv", "--out", "stock.png"]);
    assert_eq!(out.status.code(), Some(1));
    let printed = stdout(&out);
    for error in &errors {
        assert!(
            printed.contains(error.as_str()),
            "missing `{error}` in {printed}"
        );
    }
    assert!(
        stderr(&out).contains("nothing was simulated"),
        "{}",
        stderr(&out)
    );
    assert!(!dir.join("stock.png").exists());
}

/// `--until` stops after the operation named: the report counts the
/// runs so far and says the rest are left out, the deepest cut is that
/// of the operations so far, and the check for uncut material is not
/// made. An id no enabled operation has is an error.
#[test]
fn until_stops_after_the_operation() {
    let dir = work_dir("simulate_until");
    let dcv = project("plaque.dcv");
    let dcv = dcv.to_string_lossy();
    // The plaque cuts op3, op5, op1, op2, op4: after op1, three runs.
    let out = run(
        &dir,
        &["simulate", &dcv, "--quality", "draft", "--until", "op1"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("3 operations in 3 tool runs"), "{text}");
    assert!(
        text.contains("The 2 tool runs after them are left out (--until)."),
        "{text}"
    );
    assert!(
        text.contains("Deepest cut: 11.800 mm by `Screw holes` (op3)."),
        "{text}"
    );
    assert!(!text.contains("ncut material"), "{text}");

    let out = run(&dir, &["simulate", &dcv, "--until", "op9"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("--until op9: no enabled operation"),
        "{}",
        stderr(&out)
    );
}

/// The boards are simulated apart (acceptance 150): the inlay's stock
/// by default, its male board with `--board male`; a project with no
/// male board has none to simulate.
#[test]
fn the_male_board_is_its_own_picture() {
    let dir = work_dir("simulate_boards");
    let dc = project("dc.dcv");
    let dc = dc.to_string_lossy();
    let female = stdout(&run(&dir, &["simulate", &dc, "--quality", "draft"]));
    let male = stdout(&run(
        &dir,
        &["simulate", &dc, "--quality", "draft", "--board", "male"],
    ));
    assert!(female.starts_with("Simulated the stock, "), "{female}");
    assert!(female.contains("Not cut through anywhere."), "{female}");
    assert!(male.starts_with("Simulated the male board, "), "{male}");
    assert!(male.contains("Cut through: "), "{male}");
    // Nothing is asked of the male board, so no check is printed for it.
    assert!(!male.contains("ncut material"), "{male}");

    let plaque = project("plaque.dcv");
    let out = run(
        &dir,
        &["simulate", &plaque.to_string_lossy(), "--board", "male"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("cuts no male board"),
        "{}",
        stderr(&out)
    );
}

/// Two-sided capability 168 (slice 31's unverified line): the male board
/// of an Inlay is never turned over, so `--side` with `--board male` is
/// refused by name and writes nothing, while `--board male` alone
/// simulates it; the female board of the same two-sided project takes
/// `--side`.
#[test]
fn side_with_the_male_board_is_refused() {
    let dir = work_dir("simulate_side_male");
    let bytes = std::fs::read(project("dc.dcv")).expect("dc.dcv");
    let mut two = dc_project::load(&bytes).expect("it loads").project;
    two.stock.sides = dc_project::Sides::Two {
        flip: dc_project::Flip::LeftToRight,
    };
    std::fs::write(
        dir.join("dc.dcv"),
        dc_project::save(&two).expect("it saves"),
    )
    .expect("written");
    let simulate = |extra: &[&str]| {
        let mut args = vec!["simulate", "dc.dcv", "--quality", "draft"];
        args.extend_from_slice(extra);
        run(&dir, &args)
    };
    for side in ["top", "bottom"] {
        let out = simulate(&["--side", side, "--board", "male", "--out", "dc.png"]);
        assert_eq!(out.status.code(), Some(1), "{side}: {}", stdout(&out));
        assert!(
            stderr(&out).contains(&format!(
                "--side {side}: the male board is not turned over, so it has no side to choose: leave --side out"
            )),
            "{side}: {}",
            stderr(&out)
        );
        let pictures: Vec<_> = std::fs::read_dir(&dir)
            .expect("the folder")
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .collect();
        assert!(pictures.is_empty(), "{side}: {pictures:?}");
    }
    let male = simulate(&["--board", "male"]);
    assert_eq!(male.status.code(), Some(0), "{}", stderr(&male));
    assert!(
        stdout(&male).starts_with("Simulated the male board, "),
        "{}",
        stdout(&male)
    );
    let top = simulate(&["--side", "top"]);
    assert_eq!(top.status.code(), Some(0), "{}", stderr(&top));
    assert!(
        stdout(&top).contains("Top side, the stock as set up:"),
        "{}",
        stdout(&top)
    );
}

/// Acceptance 131: a cell too small for the board is refused with the
/// smallest that fits; one under the least cell, and a threshold out of
/// its range, are refused too; `--cell` and `--quality` do not go
/// together.
#[test]
fn a_cell_too_small_is_refused() {
    let dir = work_dir("simulate_cells");
    let text = std::fs::read_to_string(project("plaque.dcv")).expect("the plaque");
    // A full sheet, 1220 × 610 mm.
    let sheet = text
        .replacen("\"width_mm\": 170.0", "\"width_mm\": 1220.0", 1)
        .replacen("\"height_mm\": 120.0", "\"height_mm\": 610.0", 1);
    assert_ne!(sheet, text);
    std::fs::write(dir.join("sheet.dcv"), sheet).expect("written");
    let out = run(&dir, &["simulate", "sheet.dcv", "--cell", "0.02"]);
    assert_eq!(out.status.code(), Some(1));
    let message = stderr(&out);
    assert!(
        message.contains("more than the 16777216 a simulation holds"),
        "{message}"
    );
    assert!(
        message.contains("the smallest cell that fits is 0.211 mm"),
        "{message}"
    );
    // The cell it names is taken.
    let out = run(
        &dir,
        &["simulate", "sheet.dcv", "--cell", "0.211", "--until", "op3"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("cells of 0.211 mm"),
        "{}",
        stdout(&out)
    );

    let dcv = project("plaque.dcv");
    let dcv = dcv.to_string_lossy();
    let out = run(&dir, &["simulate", &dcv, "--cell", "0.001"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("a cell must be at least 0.02 mm"),
        "{}",
        stderr(&out)
    );
    let out = run(&dir, &["simulate", &dcv, "--uncut-over", "9"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("--uncut-over must be from 0.05 to 5 mm"),
        "{}",
        stderr(&out)
    );
    let out = run(
        &dir,
        &["simulate", &dcv, "--cell", "0.5", "--quality", "fine"],
    );
    assert_eq!(out.status.code(), Some(2), "a usage error");
}

/// Capability 120 through the command: the plaque as committed has no
/// uncut material; with its Square recess's corner relief turned off,
/// the four corners are listed under the Pocket, with the note on what
/// the grid cannot find.
#[test]
fn uncut_material_is_listed_by_operation() {
    let dir = work_dir("simulate_uncut");
    let text = std::fs::read_to_string(project("plaque.dcv")).expect("the plaque");
    let plain = text.replacen(
        "\"corner_relief\": \"dogbone\"",
        "\"corner_relief\": \"none\"",
        1,
    );
    assert_ne!(plain, text);
    std::fs::write(dir.join("plain.dcv"), plain).expect("written");
    let out = run(&dir, &["simulate", "plain.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let report = stdout(&out);
    assert!(
        report.contains("Uncut material, more than 0.300 mm above what the shapes ask for:"),
        "{report}"
    );
    let line = report
        .lines()
        .find(|l| l.contains("`Square recess` (op2): 4 places, "))
        .unwrap_or_else(|| panic!("no line for the recess: {report}"));
    assert!(line.ends_with("up to 6.000 mm"), "{line}");
    assert!(
        report.contains("A place narrower than about two cells (0.332 mm) is not found."),
        "{report}"
    );
}

/// Acceptance 193 (phase 7, capabilities 152 and 153): `--gouge-over`
/// changes the report and not the picture. `wedge-pocket.dcv` has a
/// wedge and a Pocket 1.5 mm deep drawn across it: at the 0.1 mm the
/// check starts with the report is the committed text, which lists the
/// gouge under the Pocket; at 1 mm it lists less of it, and at 2 mm,
/// above the Pocket's depth, none. Whatever it finds the command exits
/// 0, the lines before the gouges are the same, and the picture is the
/// same file byte for byte. A threshold out of range is refused.
#[test]
fn gouge_over_changes_the_report_and_not_the_picture() {
    let dir = work_dir("simulate_gouge_over");
    let dcv = project("wedge-pocket.dcv");
    let dcv = dcv.to_string_lossy();
    let simulate = |name: &str, extra: &[&str]| {
        let mut args = vec!["simulate", &*dcv, "--out", name];
        args.extend_from_slice(extra);
        let out = run(&dir, &args);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", stderr(&out));
        let (report, wrote) = split_report(&out);
        assert!(wrote.is_some(), "{name}: no picture line");
        let picture = std::fs::read(dir.join(name)).expect("the picture");
        (report, picture)
    };
    let (report, picture) = simulate("default.png", &[]);
    let (want, _) = expected("wedge-pocket");
    assert_eq!(report, want);
    assert!(
        report.contains(
            "Gouges, more than 0.100 mm below what must stay:\n  `Across` (o1): 1 place, 166.7 mm², up to 1.480 mm\n"
        ),
        "{report}"
    );
    // The same threshold named is the same report.
    assert_eq!(simulate("named.png", &["--gouge-over", "0.1"]).0, report);

    let before_gouges = |report: &str| -> String {
        report
            .lines()
            .take_while(|l| !l.starts_with("Gouges") && !l.starts_with("No gouges"))
            .map(|l| format!("{l}\n"))
            .collect()
    };
    let (looser, looser_picture) = simulate("looser.png", &["--gouge-over", "1"]);
    assert_ne!(looser, report);
    assert_eq!(before_gouges(&looser), before_gouges(&report));
    assert!(
        looser.ends_with(
            "Gouges, more than 1.000 mm below what must stay:\n  `Across` (o1): 1 place, 57.9 mm², up to 1.480 mm\n"
        ),
        "{looser}"
    );
    let (none, none_picture) = simulate("none.png", &["--gouge-over", "2"]);
    assert_eq!(before_gouges(&none), before_gouges(&report));
    assert!(
        none.ends_with(
            "No gouges: nowhere is the stock more than 2.000 mm below what must stay.\n"
        ),
        "{none}"
    );
    assert_eq!(looser_picture, picture, "the picture at 1 mm");
    assert_eq!(none_picture, picture, "the picture at 2 mm");
    // The threshold for uncut material is its own: the gouges' lines
    // are the same with it changed.
    let (uncut, uncut_picture) = simulate("uncut.png", &["--uncut-over", "2"]);
    assert!(
        uncut.contains("No uncut material: nowhere is the stock more than 2.000 mm"),
        "{uncut}"
    );
    assert!(uncut.ends_with("up to 1.480 mm\n"), "{uncut}");
    assert_eq!(uncut_picture, picture);

    for bad in ["0.01", "2.5", "-1", "nan"] {
        let out = run(&dir, &["simulate", &*dcv, &format!("--gouge-over={bad}")]);
        assert_eq!(out.status.code(), Some(1), "{bad}");
        assert!(
            stderr(&out).contains("--gouge-over must be from 0.02 to 2 mm"),
            "{bad}: {}",
            stderr(&out)
        );
        assert_eq!(stdout(&out), "", "{bad}: nothing is reported");
    }
}

/// A project with no model is reported as it was before there were
/// models (phase 7, S22): no line about gouges, with or without
/// `--gouge-over`; the committed reports of the phase 6 fixtures, which
/// `the_report_and_the_picture_of_each_fixture` holds byte for byte,
/// have none. A model that nothing cuts into is *No gouges*.
#[test]
fn gouges_are_reported_only_of_a_project_with_a_model() {
    let dir = work_dir("simulate_gouges_only_with_a_model");
    for name in ["plaque", "sign", "dc-male"] {
        let (want, _) = expected(name);
        assert!(!want.to_lowercase().contains("gouge"), "{name}: {want}");
    }
    let plaque = project("plaque.dcv");
    let plaque = plaque.to_string_lossy();
    let plain = run(&dir, &["simulate", &*plaque, "--quality", "draft"]);
    let fussy = run(
        &dir,
        &[
            "simulate",
            &*plaque,
            "--quality",
            "draft",
            "--gouge-over",
            "0.02",
        ],
    );
    assert_eq!(plain.status.code(), Some(0), "{}", stderr(&plain));
    assert_eq!(stdout(&fussy), stdout(&plain));
    assert!(!stdout(&plain).to_lowercase().contains("gouge"));

    // The relief: a model with an Outside Profile round it.
    let relief = project("relief.dcv");
    let out = run(
        &dir,
        &["simulate", &relief.to_string_lossy(), "--quality", "draft"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).ends_with(
            "No gouges: nowhere is the stock more than 0.100 mm below what must stay.\n"
        ),
        "{}",
        stdout(&out)
    );
}

/// The level of the pixel over the point (`x_mm`, `y_mm`) of a picture
/// of a 100 mm square board, `size` pixels: its first row is the
/// highest Y.
fn level_at(size: (u32, u32), samples: &[u16], x_mm: f64, y_mm: f64) -> u16 {
    let cell_mm = 100.0 / f64::from(size.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a place on the board"
    )]
    let (i, j) = ((x_mm / cell_mm) as u32, (y_mm / cell_mm) as u32);
    *samples
        .get(((size.1 - 1 - j) * size.0 + i) as usize)
        .expect("a pixel of the picture")
}

/// Two-sided capabilities 166 and 168: `simulate` of a two-sided project
/// cuts each side's runs into its own face. The report has the stock,
/// the top side, the turn's instruction, the bottom side, and then what
/// is left between them; every depth under a side's heading is from the
/// face that is up. `--out plaque.png` writes `plaque-top.png` and
/// `plaque-bottom.png` and no `plaque.png`: each face as the machine
/// sees it, so the bottom's pocket is at its mirror image, at its depth
/// below the face that is up.
///
/// The numbers, by hand: the top's Profile cuts a trench 6.35 mm wide
/// round the 50 × 30 mm rectangle through the 6 mm stock, less its four
/// tabs, which stand 4 mm, above the Pocket (twins-and-through S36), so
/// the Pocket's floor, 3 mm, is the thinnest left. The bottom's Pocket is
/// the rectangle 3 mm deep, 4.5 cm³ less its four round corners, which
/// are its uncut material. The trench is outside the rectangle and the
/// pocket inside it, so nothing is removed twice and the two sides'
/// volumes add up to the whole.
#[test]
fn a_two_sided_project_is_reported_and_pictured_a_side() {
    let dir = work_dir("simulate_two_sided");
    super::sides::two_sided(&dir);
    let out = run(
        &dir,
        &[
            "simulate",
            "plaque.dcv",
            "--quality",
            "draft",
            "--out",
            "plaque.png",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let report = stdout(&out);
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(
        lines,
        [
            "Simulated the stock, 100.000 mm × 100.000 mm × 6.000 mm, cut from both sides, as 512 × 512 cells of 0.195 mm a face.",
            "Top side, the stock as set up:",
            "1 operation in 1 tool run, 43 s of moves.",
            "Deepest cut: 6.000 mm by `Cut out` (o1).",
            "Cut through: 947.5 mm² by `Cut out` (o1).",
            "Removed: 6.05 cm³.",
            "No uncut material: nowhere is the stock more than 0.300 mm above what the shapes ask for.",
            "Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.",
            "Bottom side, the stock turned over left to right:",
            "1 operation in 1 tool run, 59 s of moves.",
            "Deepest cut: 3.000 mm by `Pocket` (o2).",
            "Not cut through anywhere.",
            "Removed: 4.48 cm³.",
            "Uncut material, more than 0.300 mm above what the shapes ask for:",
            "  `Pocket` (o2): 4 places, 5.2 mm², up to 3.000 mm",
            "A place narrower than about two cells (0.391 mm) is not found.",
            "Both sides together:",
            "Open through the stock: 947.5 mm².",
            "Thinnest left between the two sides: 3.000 mm.",
            "Removed from both sides, counted once: 10.54 cm³.",
            "Wrote heightmap plaque-top.png (512 × 512 px, 16-bit, the top side as the machine sees it: white is the face that is up, black the bed).",
            "Wrote heightmap plaque-bottom.png (512 × 512 px, 16-bit, the bottom side as the machine sees it: white is the face that is up, black the bed).",
        ],
        "{report}"
    );
    assert!(!dir.join("plaque.png").exists());

    // The rectangle is x 10 to 60, y 10 to 40. In the top's picture its
    // middle is uncut and the trench round it is black; in the bottom's
    // the pocket is where the stock turned over has it, x 40 to 90,
    // half the thickness down.
    let (size, top) = gray16(&dir.join("plaque-top.png"));
    assert_eq!(size, (512, 512));
    assert_eq!(level_at(size, &top, 35.0, 25.0), u16::MAX);
    assert_eq!(level_at(size, &top, 35.0, 43.0), 0, "the trench");
    let (size, bottom) = gray16(&dir.join("plaque-bottom.png"));
    assert_eq!(size, (512, 512));
    assert_eq!(level_at(size, &bottom, 85.0, 25.0), 32_768, "the pocket");
    assert_eq!(level_at(size, &bottom, 65.0, 25.0), 32_768);
    assert_eq!(level_at(size, &bottom, 15.0, 25.0), u16::MAX);
    assert_eq!(level_at(size, &bottom, 65.0, 43.0), u16::MAX, "no trench");
}

/// Two-sided capability 168: `simulate --side` reports and writes one
/// face. Its picture is the bytes the whole run writes for that side,
/// the other side's is not written, and the report has that side's
/// heading and lines, no turn and nothing of both sides. `--until`
/// names a run of either side: stopped in the top, the bottom is
/// uncut. A side of a project with one side is refused, and a picture
/// that is someone else's is kept.
#[test]
fn side_writes_one_faces_picture() {
    let whole = work_dir("simulate_side_whole");
    let dcv = super::sides::two_sided(&whole);
    let simulate = |dir: &Path, extra: &[&str]| {
        let mut args = vec!["simulate", "plaque.dcv", "--quality", "draft"];
        args.extend_from_slice(extra);
        run(dir, &args)
    };
    let out = simulate(&whole, &["--out", "plaque.png"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let both = stdout(&out);

    for (side, other) in [("top", "bottom"), ("bottom", "top")] {
        let dir = work_dir(&format!("simulate_side_{side}"));
        std::fs::copy(&dcv, dir.join("plaque.dcv")).expect("copied");
        let out = simulate(&dir, &["--side", side, "--out", "plaque.png"]);
        assert_eq!(out.status.code(), Some(0), "{side}: {}", stderr(&out));
        let name = format!("plaque-{side}.png");
        assert_eq!(
            std::fs::read(dir.join(&name)).expect("the side's picture"),
            std::fs::read(whole.join(&name)).expect("the whole run's"),
            "{side}"
        );
        assert!(!dir.join(format!("plaque-{other}.png")).exists(), "{side}");
        assert!(!dir.join("plaque.png").exists(), "{side}");

        let report = stdout(&out);
        let lines: Vec<&str> = report.lines().collect();
        let heading = match side {
            "top" => "Top side, the stock as set up:",
            _ => "Bottom side, the stock turned over left to right:",
        };
        assert_eq!(lines[0], both.lines().next().expect("a line"), "{side}");
        assert_eq!(lines[1], heading, "{side}: {report}");
        assert!(
            lines
                .last()
                .expect("a line")
                .starts_with(&format!("Wrote heightmap {name} ")),
            "{report}"
        );
        // Its lines are the whole report's for that side.
        let of_side: Vec<&str> = both
            .lines()
            .skip_while(|line| *line != heading)
            .take_while(|line| {
                !line.starts_with("Turn the stock over")
                    && *line != "Both sides together:"
                    && !line.starts_with("Wrote heightmap")
            })
            .collect();
        assert_eq!(lines[1..lines.len() - 1], of_side, "{side}: {report}");
        for absent in ["Turn the stock over", "Both sides together", other] {
            assert!(
                !report.to_lowercase().contains(&absent.to_lowercase()),
                "{side}: `{absent}` in {report}"
            );
        }
    }

    // Stopped after the top's operation, the bottom is uncut, and no
    // check is made of either face.
    let out = simulate(&whole, &["--until", "o1"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let report = stdout(&out);
    let bottom: Vec<&str> = report
        .lines()
        .skip_while(|line| !line.starts_with("Bottom side"))
        .collect();
    assert_eq!(
        bottom[..4],
        [
            "Bottom side, the stock turned over left to right:",
            "0 operations in 0 tool runs, 0 s of moves.",
            "The 1 tool run after them are left out (--until).",
            "Nothing is cut.",
        ],
        "{report}"
    );
    assert!(!report.contains("ncut material"), "{report}");
    // An operation of the bottom is one to stop after, too.
    let out = simulate(&whole, &["--until", "o2", "--side", "bottom"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stdout(&out).contains("Deepest cut: 3.000 mm by `Pocket` (o2)."));

    // A picture that is not this command's is kept, and nothing is
    // written for the other side either.
    let dir = work_dir("simulate_side_kept");
    std::fs::copy(&dcv, dir.join("plaque.dcv")).expect("copied");
    std::fs::write(dir.join("plaque-bottom.png"), b"mine").expect("written");
    let out = simulate(&dir, &["--out", "plaque.png"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("plaque-bottom.png exists and is not a DreamCarve heightmap"),
        "{}",
        stderr(&out)
    );
    assert_eq!(
        std::fs::read(dir.join("plaque-bottom.png")).expect("read"),
        b"mine"
    );
    assert!(!dir.join("plaque-top.png").exists());

    // A project with one side has no side to choose.
    let out = run(
        &dir,
        &[
            "simulate",
            &project("plaque.dcv").to_string_lossy(),
            "--side",
            "bottom",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("the project is cut from one side, so there is no side to choose"),
        "{}",
        stderr(&out)
    );
}
