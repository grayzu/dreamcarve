// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 236 in the generator (carved-inlay addendum, slice 56):
//! the male of the star inlaid into the generated lens follows the
//! carved surface. Its board is worked out; a thin or small one is
//! refused by name; its plug's face is `K − C` through `W`, cell for
//! cell; its runs keep to S35 on the face; the clean-up pass lowers only
//! the floor; and moving the star and the lens together changes no
//! move. The simulated boards and the fit are in
//! `dc-job/tests/carved_male.rs`.

use super::*;
use crate::carved::male::{AREA_ID, FACE_ID, male_of};
use dc_geometry::Rect;
use dc_project::{InlayCutOut, ToolKind};

/// The male board's thickness the tests set, mm: the lens's stock.
const BOARD_MM: f64 = 19.0;

/// The lens, the star, and an Inlay of it on the surface with its male
/// board `BOARD_MM` thick; the Inlay is the project's last operation.
fn lens_inlay() -> (Project, InlayOp) {
    let (mut project, carve) = lens_star();
    project.operations.pop();
    let mut inlay = inlay_like(&carve);
    inlay.male_board.thickness_mm = Some(BOARD_MM);
    project.operations.push(Operation::Inlay(inlay.clone()));
    (project, inlay)
}

/// [`lens_inlay`] with its Inlay changed by `edit`.
fn edited(edit: impl FnOnce(&mut InlayOp)) -> (Project, InlayOp) {
    let (mut project, mut inlay) = lens_inlay();
    edit(&mut inlay);
    if let Some(Operation::Inlay(last)) = project.operations.last_mut() {
        *last = inlay.clone();
    }
    (project, inlay)
}

/// The male's runs.
fn male_runs(project: &Project, inlay: &InlayOp) -> (Vec<ToolRun>, Vec<Warning>) {
    generate_inlay_board(project, inlay, Board::Male).unwrap()
}

/// The star's box, mm: its points on a circle of 15 mm, one up.
fn star_box() -> Rect {
    let r = 15.0;
    let x = r * 18.0_f64.to_radians().cos();
    let low = -r * 54.0_f64.to_radians().sin();
    Rect {
        min: Point::new(MIDDLE.x - x, MIDDLE.y + low),
        max: Point::new(MIDDLE.x + x, MIDDLE.y + r),
    }
}

/// Capability 209: an unset male board is the area's box (the star's box
/// grown by the margin, 5 mm, and the Surface margin, the 3.175 mm
/// finish cutter's diameter) grown by the finish cutter's diameter (no
/// cut-out) and 5 mm a side, rounded up to the millimetre; and as thick
/// as `Raise + (D − G) + P` and the lens's rise over the area, which a
/// sphere's own heights give to the mesh's facets.
#[test]
fn male_board_size_computed() {
    let (project, inlay) = lens_inlay();
    let male = male_of(&project, &inlay).unwrap();
    let star = star_box();
    let side = 5.0 + 3.175 + 3.175 + 5.0;
    let want_w = (star.width_mm() + 2.0 * side).ceil();
    let want_h = (star.height_mm() + 2.0 * side).ceil();
    assert_approx_eq!(male.board.needed_width_mm, want_w, 1e-9);
    assert_approx_eq!(male.board.needed_height_mm, want_h, 1e-9);
    assert_approx_eq!(male.project.stock.width_mm, want_w, 1e-9);
    assert_approx_eq!(male.project.stock.height_mm, want_h, 1e-9);
    // The area reaches the star's points grown by 5 + 3.175 mm, about
    // the lens's middle: the lens there is a sphere of radius `R` and
    // height 8 mm scaled from 30.
    let reach = 15.0 + 5.0 + 3.175;
    let sphere = |r: f64| LENS_HEIGHT_MM * (1.0 - (r / RADIUS_MM).powi(2)).sqrt();
    let rise = sphere(0.0) - sphere(reach);
    let want_t = InlaySurface::RAISE_MM + (D_MM - 0.5) + 3.0 + rise;
    assert!(
        (male.needed_thickness_mm - want_t).abs() < 0.1,
        "{} against {want_t}",
        male.needed_thickness_mm
    );
    // A board set smaller than the area needs is refused, naming both.
    let (project, inlay) = edited(|i| i.male_board.width_mm = Some(want_w - 1.0));
    let err = generate_inlay_board(&project, &inlay, Board::Male).unwrap_err();
    assert!(
        matches!(err, CamError::InlayMaleBoardSmall { needed_x_mm, board_x_mm, .. }
            if (needed_x_mm - want_w).abs() < 1e-9 && (board_x_mm - (want_w - 1.0)).abs() < 1e-9),
        "{err:?}"
    );
}

/// Capability 209 and 214: a male board 1 mm thinner than the plug
/// needs is refused, not cut, naming the thickness needed and the
/// board's.
#[test]
fn male_board_too_thin_names_both_figures() {
    let (project, inlay) = lens_inlay();
    let needed = male_of(&project, &inlay).unwrap().needed_thickness_mm;
    let (project, inlay) = edited(|i| i.male_board.thickness_mm = Some(needed - 1.0));
    let err = generate_inlay_board(&project, &inlay, Board::Male).unwrap_err();
    let CamError::InlayMaleBoardTooThin {
        needed_mm,
        board_mm,
        ..
    } = &err
    else {
        panic!("{err:?}")
    };
    assert_approx_eq!(*needed_mm, needed, 1e-9);
    assert_approx_eq!(*board_mm, needed - 1.0, 1e-9);
    let message = err.to_string();
    assert!(message.contains(&format!("{needed:.2}")), "{message}");
    assert!(
        message.contains(&format!("{:.2}", needed - 1.0)),
        "{message}"
    );
    // Exactly as thick as it needs is cut.
    let (project, inlay) = edited(|i| i.male_board.thickness_mm = Some(needed));
    assert!(generate_inlay_board(&project, &inlay, Board::Male).is_ok());
}

/// Capability 209: the plug's face, as the male's project holds it (its
/// heightmap read at each pixel's middle), is `K − C(W⁻¹(q))` within the
/// 16-bit step and a thousandth's slope, on the female's own cells: its
/// pixel middles are the lattice's cell middles on the male board. Its
/// highest point is the board's top.
#[test]
fn male_face_is_inverse_surface_through_w() {
    let (project, inlay) = lens_inlay();
    let male = male_of(&project, &inlay).unwrap();
    let finish = male
        .project
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::SurfaceFinish(f) => Some(f.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(finish.targets, vec![InstanceId::new(FACE_ID)]);
    assert_eq!(
        finish.boundary,
        dc_project::Boundary::Shapes {
            within: vec![InstanceId::new(AREA_ID)],
            keep_out: Vec::new(),
        }
    );
    let surface = Surface::of_finish(&male.project, &finish).unwrap();
    let c = FINE_CELL_MM;
    let middle = male.board.w(MIDDLE);
    let mut checked = 0;
    let mut highest = f64::NEG_INFINITY;
    for dj in -150..=150 {
        for di in -150..=150 {
            if (di + dj) % 7 != 0 {
                continue;
            }
            // A cell middle of the lattice on the male board.
            let q = Point::new(
                ((middle.x / c).floor() + 0.5 + f64::from(di)) * c,
                ((middle.y / c).floor() + 0.5 + f64::from(dj)) * c,
            );
            if !male
                .area
                .iter()
                .any(|r| r.contains_point(male.board.w_inverse(q)))
            {
                continue;
            }
            let tiny = Rect {
                min: Point::new(q.x - 0.0005, q.y - 0.0005),
                max: Point::new(q.x + 0.0005, q.y + 0.0005),
            };
            let held = surface.heights_over(tiny, 0.001).unwrap();
            let read = held.z_mm(0, 0).unwrap();
            let want = male.face_at(q).unwrap();
            highest = highest.max(want);
            assert!((read - want).abs() < 0.002, "{q:?}: {read} against {want}");
            checked += 1;
        }
    }
    assert!(checked > 1000, "{checked}");
    assert!(highest <= BOARD_MM + 1e-9, "{highest}");
    // The face's highest point, over the lowest of the surface, is the
    // board's top.
    assert_approx_eq!(male.k_mm - male.c_range_mm.0, BOARD_MM, 1e-9);
}

/// Capability 210 and S35 on the male: the relief's rough and finish are
/// cut again over the face, each its own run, then the clearing pass and
/// the V-bit, and no run of the carve puts its tool below the face less
/// `D − G` outside the plug's surround, nor below the floor inside it.
#[test]
fn male_runs_follow_the_face_within_s35() {
    let (project, inlay) = lens_inlay();
    let (runs, _) = male_runs(&project, &inlay);
    let labels: Vec<&RunLabel> = runs.iter().map(|r| &r.label).collect();
    assert_eq!(
        labels,
        vec![
            &RunLabel::Surface(OperationId::new("rough")),
            &RunLabel::Surface(OperationId::new("finish")),
            &RunLabel::Clearing(ToolId::new("t5")),
            &RunLabel::Main,
        ]
    );
    assert!(runs.iter().all(|r| r.board == Board::Male));
    let male = male_of(&project, &inlay).unwrap();
    let on = OnSurface::on_board(&male.project, &Operation::Inlay(inlay.clone()), Board::Male)
        .unwrap()
        .unwrap();
    assert_approx_eq!(on.below_mm, D_MM - 0.5, 1e-12);
    for run in runs
        .iter()
        .filter(|r| !matches!(r.label, RunLabel::Surface(_)))
    {
        let tip = tip_of(&project, run.tool.as_str());
        let found = check_in_design(&run.toolpath, &tip, &on.rule(), 0.0).unwrap();
        assert_eq!(found, None, "{:?}", run.label);
    }
}

/// Capability 210: the clean-up pass is the clearing pass again, its
/// floor `c` lower: move for move the clearing run's, every move below
/// the board's top `c` lower and every other where it was. The other
/// runs are unchanged by it.
#[test]
fn clean_up_lowers_only_the_floor() {
    let c_mm = 0.5;
    let (project, inlay) = lens_inlay();
    let (plain, _) = male_runs(&project, &inlay);
    let (project, inlay) = edited(|i| {
        if let Some(s) = i.surface.as_mut() {
            s.clean_up_mm = Some(c_mm);
        }
    });
    let (cleaned, _) = male_runs(&project, &inlay);
    assert_eq!(cleaned.len(), plain.len() + 1);
    let clean_up = cleaned
        .iter()
        .position(|r| matches!(r.label, RunLabel::CleanUp(_)))
        .expect("a clean-up run");
    let main = cleaned
        .iter()
        .position(|r| r.label == RunLabel::Main)
        .unwrap();
    assert_eq!(clean_up, main + 1, "after the V-bit");
    let others: Vec<&ToolRun> = cleaned
        .iter()
        .filter(|r| !matches!(r.label, RunLabel::CleanUp(_)))
        .collect();
    for (a, b) in others.iter().zip(&plain) {
        assert_eq!(&a.toolpath, &b.toolpath, "{:?}", a.label);
    }
    let clearing = plain
        .iter()
        .find(|r| matches!(r.label, RunLabel::Clearing(_)))
        .unwrap();
    let again = &cleaned[clean_up];
    assert_eq!(again.tool, clearing.tool);
    let top = BOARD_MM;
    let mut lowered = 0;
    let (mut a, mut b) = (clearing.toolpath.moves.iter(), again.toolpath.moves.iter());
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) => {
                assert!(x.to.xy().distance_to(y.to.xy()) < 1e-9, "{x:?} {y:?}");
                if x.to.z < top - EPS_MM && y.to.z < top - EPS_MM {
                    assert_approx_eq!(x.to.z - y.to.z, c_mm, 1e-9);
                    lowered += 1;
                } else {
                    assert!(y.to.z <= x.to.z + 1e-9, "{x:?} {y:?}");
                }
            }
            (None, None) => break,
            (x, y) => panic!("the runs differ in length at {x:?} {y:?}"),
        }
    }
    assert!(lowered > 100, "{lowered}");
    // And no lower than the floor and `c` (S35 with the clean-up).
    let male = male_of(&project, &inlay).unwrap();
    let on = OnSurface::on_board(&male.project, &Operation::Inlay(inlay.clone()), Board::Male)
        .unwrap()
        .unwrap();
    assert_approx_eq!(on.floor_mm, 3.0 + c_mm, 1e-12);
    let tip = tip_of(&project, again.tool.as_str());
    assert_eq!(
        check_in_design(&again.toolpath, &tip, &on.rule(), 0.0).unwrap(),
        None
    );
}

/// `project` with every instance moved by `(dx, dy)`, or only the star's
/// when `star_only`.
fn moved(project: &Project, dx: f64, dy: f64, star_only: bool) -> Project {
    let mut out = project.clone();
    for instance in &mut out.instances {
        if !star_only || instance.id.as_str() == "star" {
            instance.transform = instance.transform.then(Transform::translate(dx, dy));
        }
    }
    out
}

/// Capability 209 and acceptance 236: the male is the female's taken
/// through one transform, so moving the star and the lens together by
/// (17, −9) mm changes no move of the male (to the last few digits of
/// a double); the written programs are compared byte for byte in
/// `dc-job/tests/carved_male.rs`.
#[test]
fn moving_star_and_lens_together_changes_no_male_byte() {
    let (project, inlay) = lens_inlay();
    let (here, _) = male_runs(&project, &inlay);
    let (there, _) = male_runs(&moved(&project, 17.0, -9.0, false), &inlay);
    assert_eq!(here.len(), there.len());
    for (a, b) in here.iter().zip(&there) {
        assert_eq!(a.label, b.label);
        assert_eq!(
            a.toolpath.moves.len(),
            b.toolpath.moves.len(),
            "{:?}",
            a.label
        );
        for (x, y) in a.toolpath.moves.iter().zip(&b.toolpath.moves) {
            assert_eq!(x.is_rapid(), y.is_rapid());
            assert!(
                (x.to.x - y.to.x).abs() < 1e-6
                    && (x.to.y - y.to.y).abs() < 1e-6
                    && (x.to.z - y.to.z).abs() < 1e-6,
                "{:?}: {x:?} {y:?}",
                a.label
            );
            assert_eq!(x.feed_mm_min, y.feed_mm_min);
        }
    }
}

/// Capability 209: moving the star alone moves the face with it: the
/// face is the lens under the star's new place, `K' − C`, and it is not
/// the face it was.
#[test]
fn moving_star_alone_moves_the_face() {
    let (project, inlay) = lens_inlay();
    let before = male_of(&project, &inlay).unwrap();
    let after = male_of(&moved(&project, 4.0, 3.0, true), &inlay).unwrap();
    let moved_star = Point::new(MIDDLE.x + 4.0, MIDDLE.y + 3.0);
    // The male board's middle is over the star's middle both times.
    let (q_before, q_after) = (before.board.w(MIDDLE), after.board.w(moved_star));
    assert!(q_before.distance_to(q_after) < 2.0 * FINE_CELL_MM);
    let mut differs = 0.0_f64;
    for (dx, dy) in [
        (0.0, 0.0),
        (8.0, 0.0),
        (-8.0, 4.0),
        (0.0, -10.0),
        (6.0, 9.0),
    ] {
        let p = Point::new(moved_star.x + dx, moved_star.y + dy);
        let q = after.board.w(p);
        let want = after.k_mm - after.carved.at_mm(p).unwrap();
        assert_approx_eq!(after.face_at(q).unwrap(), want, 1e-9);
        let was = before.face_at(q).unwrap();
        differs = differs.max((was - want).abs());
    }
    assert!(differs > 0.1, "the face did not move: {differs}");
}

/// D-7 of slice 55 lifted: an Inlay on the surface with its male board
/// measured cuts its male, and a cut-out is cut last from the board's
/// top, as a flat male's.
#[test]
fn the_male_is_cut_with_its_cut_out_last() {
    let (project, inlay) = edited(|i| {
        i.cut_out = Some(InlayCutOut {
            tool: ToolId::new("t5"),
            tabs: None,
            through_cut_allowance_mm: 0.5,
        });
    });
    // The cut-out's 3.175 mm end mill, the clearing pass's.
    assert!(
        project
            .tools
            .iter()
            .any(|t| t.id.as_str() == "t5" && t.cutter == ToolKind::EndMill)
    );
    let (runs, _) = male_runs(&project, &inlay);
    assert!(
        matches!(runs.last().map(|r| &r.label), Some(RunLabel::CutOut(_))),
        "{:?}",
        runs.iter().map(|r| &r.label).collect::<Vec<_>>()
    );
}

/// The lowest any cutting point of `runs` puts its tool's underside over
/// `q`, mm, or `start` where none reaches: read along every cutting
/// move every 0.01 mm. A small simulation of its own.
fn underside_at(project: &Project, runs: &[&ToolRun], q: Point, start: f64) -> f64 {
    let mut lowest = start;
    for run in runs {
        let tip = tip_of(project, run.tool.as_str());
        let radius_mm = tip.radius_mm();
        let mut from: Option<Point3> = None;
        for mv in &run.toolpath.moves {
            let Some(a) = from.replace(mv.to) else {
                continue;
            };
            if !mv.is_cut() || segment_distance(q, a.xy(), mv.to.xy()) > radius_mm {
                continue;
            }
            let b = mv.to;
            let n = pieces(a.xy().distance_to(b.xy()) / 0.01);
            for k in 0..=n {
                let t = f64::from(k) / f64::from(n);
                let p = Point3::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * t,
                    a.z + (b.z - a.z) * t,
                );
                if let Some(h) = tip.height_mm(p.xy().distance_to(q)) {
                    lowest = lowest.min(p.z + h);
                }
            }
        }
    }
    lowest
}

/// Acceptance 237, the fit: the female's pocket and the male's plug,
/// each as its own carve leaves the finished surface (`C` on the stock,
/// `K − C` on the male board), the plug turned over through `W` and
/// lowered onto the pocket until it touches. Sampled along a section
/// across each of the star's ten edges and over its floor:
///
/// - it touches on the walls, not the floor;
/// - its face stands above the pocket's floor by `G` less the female
///   floor's end-mill steps and no more than `G` and the seat lift;
/// - its walls meet the pocket's: where the pocket's wall stands, down
///   to `D − G` below the surface, the
///   plug's is never further than 0.05 mm above it, measured straight
///   up; and it seats no higher than the two boards' rise across the
///   bit's widest circle (`Δ_f + Δ_m`, "How well the plug fits").
///
/// The figures are printed for the record.
#[test]
fn plug_seats_on_walls_with_gap_g() {
    let (project, inlay) = lens_inlay();
    let glue_gap_mm = 0.5;
    let (female, _) = generate_inlay_board(&project, &inlay, Board::Female).unwrap();
    let (male_runs, _) = male_runs(&project, &inlay);
    let male = male_of(&project, &inlay).unwrap();
    let carved = &male.carved;
    let female: Vec<&ToolRun> = female.iter().collect();
    let male_carve: Vec<&ToolRun> = male_runs
        .iter()
        .filter(|r| !matches!(r.label, RunLabel::Surface(_)))
        .collect();
    // The pocket's floor and walls at `p`, and the plug's at `W(p)`.
    let f = |p: Point| underside_at(&project, &female, p, carved.at_mm(p).unwrap());
    let m = |p: Point| {
        let q = male.board.w(p);
        underside_at(&project, &male_carve, q, male.face_at(q).unwrap())
    };
    let design = design_of(&project, &lens_star().1);
    let outline = design[0].outer().polyline().clone();
    let vertices: Vec<Point> = outline.vertices().iter().map(|v| v.point()).collect();
    let half = 15.0_f64.to_radians().tan();
    let w_d = D_MM * half;
    // Sections across each edge's middle, from well inside to outside.
    let mut walls: Vec<(Point, f64, f64)> = Vec::new();
    for k in 0..vertices.len() {
        let (a, b) = (vertices[k], vertices[(k + 1) % vertices.len()]);
        let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        let out = Point::new(dy / len, -dx / len);
        let mut s = -(w_d + 0.6);
        while s <= 0.6 {
            let p = Point::new(mid.x + s * out.x, mid.y + s * out.y);
            walls.push((p, f(p), m(p)));
            s += 0.02;
        }
    }
    // The floor, well in from the walls.
    let floor_points = sample_points(&design, w_d + 3.175 / 2.0 + 0.3, 1.0);
    let floor: Vec<(Point, f64, f64)> = floor_points.iter().map(|&p| (p, f(p), m(p))).collect();
    assert!(floor.len() > 30, "{} floor points", floor.len());
    // Lowered until it touches: the seat is the highest f + m.
    let (contact, seat) = walls
        .iter()
        .chain(&floor)
        .map(|(p, f, m)| (*p, f + m))
        .fold((MIDDLE, f64::NEG_INFINITY), |best, (p, s)| {
            if s > best.1 { (p, s) } else { best }
        });
    let on_floor = floor_points.iter().any(|p| p.distance_to(contact) < 1e-9);
    let gaps: Vec<f64> = floor.iter().map(|(_, f, m)| seat - f - m).collect();
    let (least, most) = gaps
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), g| {
            (l.min(*g), h.max(*g))
        });
    // Seated as designed, the plug's face is G above C − D: f + m on the
    // floor is K − D, and the seat is K − D + G; above that, the lift.
    let lift = seat - (male.k_mm - D_MM + glue_gap_mm);
    // Where the pocket's wall stands (between its floor and the surface),
    // how far above it the seated plug's wall is.
    // The rise of the carved surface across the bit's widest circle,
    // `w(D)` round each wall point: the female's error and the male's.
    let rise_within = |p: Point, r: f64| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in -10..=10 {
            for j in -10..=10 {
                let q = Point::new(p.x + r * f64::from(i) / 10.0, p.y + r * f64::from(j) / 10.0);
                if q.distance_to(p) <= r {
                    let z = carved.at_mm(q).unwrap();
                    (lo, hi) = (lo.min(z), hi.max(z));
                }
            }
        }
        hi - lo
    };
    let mut delta = 0.0_f64;
    let mut wall_gap = 0.0_f64;
    let mut wall_points = 0;
    for (p, fz, mz) in &walls {
        let surface = carved.at_mm(*p).unwrap();
        // The plug's wall reaches `D − G` down the pocket's: below that
        // is the glue gap over the floor and the floor rings' ridges.
        if *fz < surface - 0.2 && *fz > surface - (D_MM - glue_gap_mm) + 0.2 {
            wall_gap = wall_gap.max(seat - fz - mz);
            delta = delta.max(rise_within(*p, w_d));
            wall_points += 1;
        }
    }
    eprintln!(
        "fit: contact at {contact:?} ({}), seat lift {lift:.4} mm, floor gap {least:.4} to {most:.4} mm over {} points, wall gap at most {wall_gap:.4} mm straight up ({:.4} mm across the 15° flank) over {wall_points} points, the rise across the widest circle {delta:.4} mm",
        if on_floor { "floor" } else { "wall" },
        gaps.len(),
        wall_gap * half,
    );
    assert!(!on_floor, "the plug lands on the floor at {contact:?}");
    assert!(lift >= -0.01, "the plug sinks below its seat: {lift}");
    // The female's floor stands up to its end mill's steps (step-over ×
    // slope, about 0.2 mm under the star) above C − D.
    assert!(least > 0.0, "the face touches the floor: {least}");
    assert!(least > glue_gap_mm - 0.25, "{least}");
    assert!(most <= glue_gap_mm + lift + 0.02, "{most} with lift {lift}");
    assert!(wall_points > 200, "{wall_points}");
    assert!(wall_gap < 0.05, "the walls stand {wall_gap} mm apart");
    assert!(lift <= 2.0 * delta + 0.02, "seat lift {lift} past {delta}");
}
