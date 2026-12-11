// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of where a surface operation cuts and how low
//! (`docs/specs/phase-7/design.md`, "Test plan → The surface and the
//! drop"; functional acceptance 184 and 186). All on the wedge standing
//! at (20, 30) on 100 × 80 × 20 mm stock: its outline is the rectangle
//! from (20, 30) to (50, 50), its bottom at 5 mm and its top at 15.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use crate::surface::tests::{
    finish_of, mesh_model, place, rect, rough_of, wedge, wedge_at_20_30, within,
};
use crate::surface::{Surface, drop_tip_mm};
use crate::{CamError, WarningCode};
use dc_geometry::{Point, Point3, Polyline, Transform, Vertex, assert_approx_eq};
use dc_project::Depth;
use dc_project::test_support::{sample_pocket, sample_project, sample_tab};
use dc_project::{
    Boundary, InstanceId, Operation, OperationId, PocketOp, ProfileOp, Project, Side,
    SurfaceFinishOp, ToolId,
};

/// The 6.35 mm end mill's radius, and the 3.175 mm ball nose's.
const FLAT: f64 = 3.175;
const BALL: f64 = 1.5875;

/// A Pocket `id` of `targets`, `depth_mm` deep.
fn pocket(id: &str, targets: &[&str], depth_mm: f64) -> Operation {
    Operation::Pocket(PocketOp {
        id: OperationId::new(id),
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        depth: Some(Depth::Mm(depth_mm)),
        ..sample_pocket()
    })
}

/// An enabled Profile on `side` of `targets` with the 6.35 mm end mill.
fn profile(targets: &[&str], side: Side) -> ProfileOp {
    let Some(Operation::Profile(sample)) = sample_project().operations.into_iter().next() else {
        panic!("the sample project starts with a Profile");
    };
    ProfileOp {
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        side,
        tabs: None,
        ..sample
    }
}

/// Adds a plain rectangle `instance` from (`x`, `y`), `w` by `h`.
fn add_rect(project: &mut Project, instance: &str, x: f64, y: f64, w: f64, h: f64) {
    place(
        project,
        instance,
        None,
        vec![rect(w, h)],
        Transform::translate(x, y),
        None,
    );
}

fn shapes(within: &[&str], keep_out: &[&str]) -> Boundary {
    let ids = |names: &[&str]| names.iter().map(|n| InstanceId::new(*n)).collect();
    Boundary::Shapes {
        within: ids(within),
        keep_out: ids(keep_out),
    }
}

/// Acceptance 184, *Around the model*. A finish's domain is the outline
/// grown by the cutter's radius, so the cutter's far side reaches a
/// diameter past the outline and no farther, and it is grown round the
/// corners, not squared. A rough's is grown by `2 · (R + leave) +
/// 0.001`: the ring one pass wide, the cutter's radius and its stock to
/// leave from the outline, that a finish with no larger a tool needs.
#[test]
fn around_the_model_reaches_one_diameter() {
    let project = wedge_at_20_30();
    let finish = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    let domain = finish.domain();
    assert!(within(domain, Point::new(50.0 + BALL - 0.01, 40.0)));
    assert!(!within(domain, Point::new(50.0 + BALL + 0.01, 40.0)));
    assert!(within(domain, Point::new(35.0, 30.0 - BALL + 0.01)));
    assert!(!within(domain, Point::new(35.0, 30.0 - BALL - 0.01)));
    // Round the corner at (50, 50): a radius from it, on the diagonal.
    let diagonal = |d: f64| Point::new(50.0 + d * 0.5_f64.sqrt(), 50.0 + d * 0.5_f64.sqrt());
    assert!(within(domain, diagonal(BALL - 0.01)));
    assert!(!within(domain, diagonal(BALL + 0.01)));
    // The model itself is in it.
    assert!(within(domain, Point::new(35.0, 40.0)));
    // The cutter's far side: a diameter past the outline, which is as
    // far as any grid of the surface goes.
    let area = finish.area();
    assert_approx_eq!(area.min.x, 20.0 - 2.0 * BALL, 1e-6);
    assert_approx_eq!(area.max.x, 50.0 + 2.0 * BALL, 1e-6);
    assert_approx_eq!(area.min.y, 30.0 - 2.0 * BALL, 1e-6);
    assert_approx_eq!(area.max.y, 50.0 + 2.0 * BALL, 1e-6);

    let mut op = rough_of(&["w"]);
    op.leave_radial_mm = 0.5;
    let rough = Surface::of_rough(&project, &op).unwrap();
    let ring_mm = 2.0 * (FLAT + 0.5) + 0.001;
    assert!(within(
        rough.domain(),
        Point::new(50.0 + ring_mm - 0.01, 40.0)
    ));
    assert!(!within(
        rough.domain(),
        Point::new(50.0 + ring_mm + 0.01, 40.0)
    ));
    // The one pass round the model, a radius and the leave from the
    // outline, is inside it with a radius and a leave to spare.
    assert!(within(rough.domain(), Point::new(50.0 + FLAT + 0.5, 40.0)));
    // A finish with the same tool reaches no farther than the rough
    // cleared: its domain grown by its radius is the rough's cutter's
    // far side, less the leave.
    assert!(ring_mm + FLAT >= 2.0 * FLAT);
}

/// Acceptance 184, *The whole stock*: a finish's centre goes to the
/// stock's edges, and a rough's a radius past them, so its cutter
/// clears the edge.
#[test]
fn the_whole_stock_reaches_the_stocks_edges() {
    let project = wedge_at_20_30();
    let mut op = finish_of(&["w"], "t2");
    op.boundary = Boundary::WholeStock;
    let finish = Surface::of_finish(&project, &op).unwrap();
    for (p, inside) in [
        (Point::new(0.01, 0.01), true),
        (Point::new(99.99, 79.99), true),
        (Point::new(-0.01, 40.0), false),
        (Point::new(50.0, 80.01), false),
    ] {
        assert_eq!(within(finish.domain(), p), inside, "{p:?}");
    }
    let mut op = rough_of(&["w"]);
    op.boundary = Boundary::WholeStock;
    let rough = Surface::of_rough(&project, &op).unwrap();
    assert!(within(rough.domain(), Point::new(-FLAT + 0.01, 40.0)));
    assert!(!within(rough.domain(), Point::new(-FLAT - 0.01, 40.0)));
    assert!(within(
        rough.domain(),
        Point::new(100.0 + FLAT - 0.01, 40.0)
    ));
}

/// Acceptance 184, *Inside shapes* (S25): a shape to cut within bounds
/// every cutting point by the cutter's radius, so the cutter stays
/// inside it, and a shape to keep out of by the radius and the leave.
/// The frame is the rectangle from (15, 25) to (60, 60) round the
/// wedge; the island from (52, 45) to (58, 51) beside it. What is
/// outside the frame, and the island, is kept material to the stock
/// top, and at every point of the domain the cutter's body is clear of
/// it at any depth.
#[test]
fn inside_shapes_keeps_the_cutter_inside() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "frame", 15.0, 25.0, 45.0, 35.0);
    add_rect(&mut project, "island", 52.0, 45.0, 6.0, 6.0);
    let mut op = finish_of(&["w"], "t2");
    op.boundary = shapes(&["frame"], &["island"]);
    let surface = Surface::of_finish(&project, &op).unwrap();
    let domain = surface.domain();
    for (p, inside) in [
        (Point::new(15.0 + BALL + 0.01, 40.0), true),
        (Point::new(15.0 + BALL - 0.01, 40.0), false),
        (Point::new(40.0, 60.0 - BALL - 0.01), true),
        (Point::new(40.0, 60.0 - BALL + 0.01), false),
        (Point::new(52.0 - BALL - 0.01, 48.0), true),
        (Point::new(52.0 - BALL + 0.01, 48.0), false),
        (Point::new(55.0, 48.0), false),
    ] {
        assert_eq!(within(domain, p), inside, "{p:?}");
    }
    let kept = surface.kept();
    assert!(kept.holds(Point::new(14.0, 40.0)));
    assert!(kept.holds(Point::new(55.0, 48.0)));
    assert!(!kept.holds(Point::new(40.0, 40.0)));
    assert_approx_eq!(kept.top_z_mm(), 20.0, 1e-12);
    // Every point of the domain keeps the whole cutter out of what is
    // kept, however deep; a point outside it by more than the contact
    // tolerance does not.
    let mut inside_points = 0;
    for a in 0..=110 {
        for b in 0..=90 {
            let p = Point::new(10.0 + 0.5 * f64::from(a), 20.0 + 0.5 * f64::from(b));
            if within(domain, p) {
                inside_points += 1;
                assert!(kept.clear_at(Point3::new(p.x, p.y, 0.0)), "{p:?}");
            }
        }
    }
    assert!(inside_points > 4000, "{inside_points}");
    assert!(!kept.clear_at(Point3::new(15.0 + BALL - 0.01, 40.0, 0.0)));
    assert!(!kept.clear_at(Point3::new(52.0 - BALL + 0.01, 48.0, 0.0)));

    // With a leave, what is kept out of is cleared by the leave as
    // well; the shape to cut within still by the radius alone.
    op.leave_mm = 0.4;
    let left = Surface::of_finish(&project, &op).unwrap();
    assert!(within(left.domain(), Point::new(15.0 + BALL + 0.01, 40.0)));
    assert!(!within(left.domain(), Point::new(52.0 - BALL - 0.3, 48.0)));
    assert!(within(left.domain(), Point::new(52.0 - BALL - 0.41, 48.0)));
}

/// What a boundary's shapes can get wrong: one that is not closed (the
/// cutter has no inside to stay in), one the project does not have,
/// and shapes that leave the tool no room.
#[test]
fn a_boundary_that_bounds_nothing_is_refused() {
    let mut project = wedge_at_20_30();
    let open = Polyline::new(
        vec![
            Vertex::line(0.0, 0.0),
            Vertex::line(40.0, 0.0),
            Vertex::line(40.0, 40.0),
        ],
        false,
    );
    place(
        &mut project,
        "open",
        None,
        vec![open],
        Transform::translate(15.0, 25.0),
        None,
    );
    add_rect(&mut project, "slot", 30.0, 35.0, 20.0, 2.0);
    let mut op = finish_of(&["w"], "t2");
    op.boundary = shapes(&["open"], &[]);
    assert!(matches!(
        Surface::of_finish(&project, &op),
        Err(CamError::InvalidTarget { .. })
    ));
    op.boundary = shapes(&["nobody"], &[]);
    assert!(matches!(
        Surface::of_finish(&project, &op),
        Err(CamError::UnknownInstance { .. })
    ));
    // A slot 2 mm wide has no room for a 3.175 mm cutter's centre.
    op.boundary = shapes(&["slot"], &[]);
    let refused = Surface::of_finish(&project, &op).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "operation `o3` has nowhere to cut: its boundary, less what it keeps out of, leaves no room for its tool; widen the boundary or use a smaller tool"
    );
    // Nothing named to cut within is nowhere to cut.
    op.boundary = shapes(&[], &[]);
    assert!(matches!(
        Surface::of_finish(&project, &op),
        Err(CamError::SurfaceEmptyBoundary { .. })
    ));
}

/// Functional 147 and acceptance 186: a model the operation does not
/// name is kept out of by its outline, grown by the cutter's radius and
/// the leave. A second wedge a millimetre beside the first cuts the
/// first's margin short; named too, it is part of the surface.
#[test]
fn a_neighbouring_model_is_kept_out_of() {
    let mut project = wedge_at_20_30();
    project.models.push(mesh_model("m2", wedge().mesh()));
    place(
        &mut project,
        "n",
        Some("m2"),
        vec![rect(30.0, 20.0)],
        Transform::translate(51.0, 30.0),
        Some((5.0, 15.0)),
    );
    let alone = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    // The neighbour's outline starts at X = 51.
    assert!(within(alone.domain(), Point::new(51.0 - BALL - 0.01, 40.0)));
    assert!(!within(
        alone.domain(),
        Point::new(51.0 - BALL + 0.01, 40.0)
    ));
    assert!(!within(alone.domain(), Point::new(60.0, 40.0)));
    // The neighbour is in no grid of the surface: it is kept out of, not
    // cut round.
    let (models, _) = alone.model_grid(0.25).unwrap();
    let off = models
        .cell_at(Point::new(52.0, 40.0))
        .and_then(|(i, j)| models.z_mm(i, j));
    assert_eq!(off, None);

    let both = Surface::of_finish(&project, &finish_of(&["w", "n"], "t2")).unwrap();
    assert!(within(both.domain(), Point::new(50.5, 40.0)));
    assert!(within(both.domain(), Point::new(60.0, 40.0)));
    assert_eq!(both.outline().len(), 2);
}

/// Acceptance 186 and functional 147: a relief can sit in a recess a
/// Pocket cut first. The floor is the models' bottom, raised to the
/// floor of the deepest enabled Pocket whose area contains the models'
/// outline, and for a rough by what it leaves above. On 20 mm stock a
/// Pocket 12 mm deep round the wedge has its floor at 8, above the
/// wedge's bottom at 5; a second, 14 mm deep, takes the floor to 6;
/// one 18 mm deep is below the model's bottom, which is then the
/// floor. No cell of the surface, and so no drop, is below it.
#[test]
fn a_pocket_round_the_model_raises_the_floor() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "recess", 15.0, 25.0, 45.0, 35.0);
    let finish = finish_of(&["w"], "t2");
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        5.0,
        1e-12
    );

    project.operations.push(pocket("p1", &["recess"], 12.0));
    let surface = Surface::of_finish(&project, &finish).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 8.0, 1e-12);
    assert_approx_eq!(surface.floor_at(Point::new(18.0, 40.0)), 8.0, 1e-12);
    let (grid, _) = surface.grid(0.25).unwrap();
    for step in 0..120 {
        let p = Point::new(17.0 + 0.3 * f64::from(step), 28.5 + 0.19 * f64::from(step));
        let tip_mm = drop_tip_mm(&grid, surface.tip(), p).unwrap();
        assert!(
            tip_mm >= 8.0,
            "at {p:?} the tip is at {tip_mm}, below the Pocket's floor"
        );
    }
    // Where the ramp is below the Pocket's floor the floor is the
    // surface: the ramp passes 8 mm at X = 29.
    assert_approx_eq!(
        drop_tip_mm(&grid, surface.tip(), Point::new(24.0, 40.0)).unwrap(),
        8.0,
        1e-12
    );
    // A rough's floor is that and what it leaves above.
    let mut rough = rough_of(&["w"]);
    rough.leave_axial_mm = 0.5;
    assert_approx_eq!(
        Surface::of_rough(&project, &rough).unwrap().floor_z_mm(),
        8.5,
        1e-12
    );

    // The deepest of the Pockets that contain it.
    project.operations.push(pocket("p2", &["recess"], 14.0));
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        6.0,
        1e-12
    );
    // One deeper than the model's bottom: the model's bottom.
    project.operations.push(pocket("p3", &["recess"], 18.0));
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        5.0,
        1e-12
    );
    // A Pocket that is not enabled cuts nothing.
    for operation in &mut project.operations {
        if let Operation::Pocket(p) = operation {
            p.enabled = p.id.as_str() == "p1";
        }
    }
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        8.0,
        1e-12
    );
    // Through the stock, with a model that reaches below it: the stock
    // bottom, never under it (S23).
    project.instances[0].z_bottom_mm = Some(-3.0);
    project.operations = vec![pocket("p4", &["recess"], 25.0)];
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        0.0,
        1e-12
    );
}

/// Design, "Floor": a Pocket that contains only part of the models'
/// outline does not count: the rest of the model stands on stock the
/// Pocket did not cut. Nor does a Pocket that cuts round the model as
/// an island, whose area does not hold the model at all.
#[test]
fn a_pocket_under_part_of_it_does_not() {
    let mut project = wedge_at_20_30();
    // From X = 15 to X = 40: under the wedge's low two thirds.
    add_rect(&mut project, "half", 15.0, 25.0, 25.0, 35.0);
    add_rect(&mut project, "recess", 15.0, 25.0, 45.0, 35.0);
    let finish = finish_of(&["w"], "t2");
    project.operations.push(pocket("p1", &["half"], 12.0));
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        5.0,
        1e-12
    );
    // The wedge's own outline named with the recess is the Pocket's
    // island: the Pocket clears round the model, not under it.
    project.operations = vec![pocket("p2", &["recess", "w"], 12.0)];
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        5.0,
        1e-12
    );
    // Two models, one of them outside the recess: not every target is
    // in it.
    project.models.push(mesh_model("m2", wedge().mesh()));
    place(
        &mut project,
        "far",
        Some("m2"),
        vec![rect(30.0, 20.0)],
        Transform::translate(65.0, 55.0),
        Some((5.0, 15.0)),
    );
    project.operations = vec![pocket("p3", &["recess"], 12.0)];
    assert_approx_eq!(
        Surface::of_finish(&project, &finish_of(&["w", "far"], "t2"))
            .unwrap()
            .floor_z_mm(),
        5.0,
        1e-12
    );
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        8.0,
        1e-12
    );
    // A Pocket with no depth yet cuts nothing.
    let Operation::Pocket(no_depth) = &mut project.operations[0] else {
        panic!("a Pocket");
    };
    no_depth.depth = None;
    assert_approx_eq!(
        Surface::of_finish(&project, &finish).unwrap().floor_z_mm(),
        5.0,
        1e-12
    );
}

/// `surface_frees_model`: a model standing on the stock's bottom is cut
/// free by a finish *Around the model, down to its base*, and held by
/// one tab of a Profile round it, which the finish rides over: a
/// stretch of the outline is then left joined to the stock. A tab no
/// enabled Profile cuts stands for nothing and holds nothing.
#[test]
fn a_tab_holds_a_model_that_would_be_cut_free() {
    let mut project = wedge_at_20_30();
    project.instances[0].z_bottom_mm = Some(0.0);
    project.instances[0].z_top_mm = Some(10.0);
    let finish = finish_of(&["w"], "t2");
    let frees = |project: &Project| Surface::of_finish(project, &finish).unwrap().frees();
    let [freed] = &frees(&project)[..] else {
        panic!("{:?}", frees(&project));
    };
    assert_eq!(freed.code(), WarningCode::SurfaceFreesModel);

    let mut tab = sample_tab("tab1", 15.0, 0.0);
    tab.instance = InstanceId::new("w");
    tab.height_mm = 3.0;
    project.tabs.push(tab);
    assert_eq!(
        frees(&project).len(),
        1,
        "no Profile cuts the tab's outline"
    );
    project
        .operations
        .push(Operation::Profile(profile(&["w"], Side::Outside)));
    assert!(frees(&project).is_empty(), "{:?}", frees(&project));
}

/// Design, "Floor": under a point the floor also rises to a placed
/// tab's top, inside the tab's footprint grown by the cutter's radius,
/// for a tab of a Profile that names a target. The tab is on the
/// wedge's low edge at (35, 30), 6 mm long, its top at 9 mm; the
/// Profile cuts outside the outline with a 6.35 mm end mill, so the tab
/// stands in the kerf below the edge.
#[test]
fn a_tab_raises_the_floor_in_its_footprint() {
    let mut project = wedge_at_20_30();
    let mut tab = sample_tab("tab1", 15.0, 0.0);
    tab.instance = InstanceId::new("w");
    tab.height_mm = 9.0;
    project.tabs.push(tab);
    let finish = finish_of(&["w"], "t2");
    // No Profile cuts the outline: no tab stands.
    let none = Surface::of_finish(&project, &finish).unwrap();
    assert_approx_eq!(none.floor_at(Point::new(35.0, 28.0)), 5.0, 1e-12);

    project
        .operations
        .push(Operation::Profile(profile(&["w"], Side::Outside)));
    let surface = Surface::of_finish(&project, &finish).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 5.0, 1e-12);
    for (p, floor_mm) in [
        // In the kerf, across its width, and a cutter's radius past it.
        (Point::new(35.0, 29.0), 9.0),
        (Point::new(35.0, 30.0 - 6.35), 9.0),
        (Point::new(35.0, 30.0 - 6.35 - BALL + 0.05), 9.0),
        (Point::new(35.0, 30.0 - 6.35 - BALL - 0.05), 5.0),
        // On the model's side of the outline: a cutter's radius, no
        // more.
        (Point::new(35.0, 30.0 + BALL - 0.05), 9.0),
        (Point::new(35.0, 30.0 + BALL + 0.05), 5.0),
        // Along the outline, past the tab and the Profile's cutter.
        (Point::new(35.0 + 3.0 + 3.175 + BALL + 0.3, 29.99), 5.0),
        (Point::new(35.0 + 3.0, 29.0), 9.0),
        (Point::new(48.0, 40.0), 5.0),
    ] {
        assert_approx_eq!(surface.floor_at(p), floor_mm, 1e-12);
    }
    // The surface a strategy sees holds the tab: a cutter over it comes
    // down on its top.
    let (grid, _) = surface.grid(0.2).unwrap();
    let over = drop_tip_mm(&grid, surface.tip(), Point::new(35.0, 28.0)).unwrap();
    assert_approx_eq!(over, 9.0, 1e-12);
    let (i, j) = grid.cell_at(Point::new(35.0, 28.0)).unwrap();
    assert_approx_eq!(grid.z_mm(i, j).unwrap(), 9.0, 1e-12);

    // A tab lower than the floor changes nothing, nor one of a Profile
    // that is not enabled, nor one on another instance's outline.
    let mut low = project.clone();
    low.tabs[0].height_mm = 3.0;
    let surface = Surface::of_finish(&low, &finish).unwrap();
    assert_approx_eq!(surface.floor_at(Point::new(35.0, 29.0)), 5.0, 1e-12);
    let mut disabled = project.clone();
    let Operation::Profile(p) = &mut disabled.operations[0] else {
        panic!("a Profile");
    };
    p.enabled = false;
    let surface = Surface::of_finish(&disabled, &finish).unwrap();
    assert_approx_eq!(surface.floor_at(Point::new(35.0, 29.0)), 5.0, 1e-12);
    let mut elsewhere = project;
    add_rect(&mut elsewhere, "other", 20.0, 30.0, 30.0, 20.0);
    elsewhere.tabs[0].instance = InstanceId::new("other");
    let surface = Surface::of_finish(&elsewhere, &finish).unwrap();
    assert_approx_eq!(surface.floor_at(Point::new(35.0, 29.0)), 5.0, 1e-12);
    // The tool the Profile names is the one whose kerf it is.
    assert_eq!(profile(&["w"], Side::Outside).tool, ToolId::new("t1"));
}

/// Slice 12, functional 145 and 147: the margin of *Around the model*
/// is of the recess the model stands in. A Pocket from (18, 28) to
/// (52, 52), 12 mm deep, is 2 mm wider than the wedge all round, less
/// than the ball's diameter: the stock beside it is not the finish's
/// to cut. The cutter's centre stays its radius inside the walls, its
/// body is kept out of them as out of a shape, and a point the outline
/// alone would allow is refused. With no Pocket, and for a rough, which
/// holds each of its levels to the Pockets itself, nothing changes;
/// *The whole stock* is the user's word for cutting past the walls.
#[test]
fn a_finish_round_a_model_keeps_the_walls_of_its_recess() {
    let mut project = wedge_at_20_30();
    let finish = finish_of(&["w"], "t2");
    let open = Surface::of_finish(&project, &finish).unwrap();
    let past_the_wall = Point::new(19.0, 40.0);
    assert!(open.domain_holds(past_the_wall, 0.0));
    assert!(open.kept().is_empty());

    add_rect(&mut project, "recess", 18.0, 28.0, 34.0, 24.0);
    project.operations.push(pocket("p1", &["recess"], 12.0));
    let surface = Surface::of_finish(&project, &finish).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 8.0, 1e-12);
    // A radius inside the wall at X = 18, and no nearer.
    assert!(surface.domain_holds(Point::new(18.0 + BALL + 0.01, 40.0), 0.0));
    assert!(!surface.domain_holds(Point::new(18.0 + BALL - 0.01, 40.0), 0.0));
    assert!(!surface.domain_holds(past_the_wall, 0.0));
    // The slack is the caller's: a hundredth past the edge is held with
    // two hundredths of it.
    assert!(surface.domain_holds(Point::new(18.0 + BALL - 0.01, 40.0), 0.02));
    // The ball's side is in the wall with its tip at 10 mm; over the
    // stock top it is clear, as over any kept shape.
    assert!(!surface.kept().clear_at(Point3::new(19.0, 40.0, 10.0)));
    assert!(surface.kept().clear_at(Point3::new(19.0, 40.0, 20.0)));
    assert!(
        surface
            .kept()
            .clear_at(Point3::new(18.0 + BALL + 0.01, 40.0, 10.0))
    );

    // The deepest of two Pockets is the recess: a wider, shallower one
    // round it does not take the walls away.
    add_rect(&mut project, "wide", 10.0, 20.0, 60.0, 40.0);
    project.operations.push(pocket("p2", &["wide"], 4.0));
    let surface = Surface::of_finish(&project, &finish).unwrap();
    assert!(!surface.domain_holds(past_the_wall, 0.0));

    // A rough is as it was: no walls of its own, its levels bounded.
    let rough = Surface::of_rough(&project, &rough_of(&["w"])).unwrap();
    assert!(rough.kept().is_empty());
    // The whole stock is the whole stock.
    let whole = SurfaceFinishOp {
        boundary: Boundary::WholeStock,
        ..finish.clone()
    };
    let surface = Surface::of_finish(&project, &whole).unwrap();
    assert!(surface.domain_holds(Point::new(5.0, 5.0), 0.0));
    assert!(surface.kept().is_empty());
}

/// Phase 7, slice 21's benchmark: a straight move is held to the domain
/// all along, not at its ends. The wedge's outline has a shallow inside
/// corner on its right side, at (49.9, 40), a tenth of a millimetre in
/// over two: grown by the ball's radius it is still an inside corner of
/// the domain's edge, about 0.09 mm deep. A move along that edge from
/// a point 0.0075 mm inside it to another passes outside it by most of
/// that, though both its ends are in; a move inside the corner is held.
/// And wherever the domain holds a move, it holds each point of it, read
/// every ten-thousandth of a millimetre.
#[test]
fn a_move_is_held_to_the_domain_all_along() {
    let mut project = bare_project_with_wedge_outline(vec![
        Vertex::line(0.0, 0.0),
        Vertex::line(30.0, 0.0),
        Vertex::line(30.0, 9.0),
        Vertex::line(29.9, 10.0),
        Vertex::line(30.0, 11.0),
        Vertex::line(30.0, 20.0),
        Vertex::line(0.0, 20.0),
    ]);
    project.operations.clear();
    let surface = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    let edge_x = 50.0 + BALL;
    let (from, to) = (
        Point::new(edge_x - 0.0075, 37.5),
        Point::new(edge_x - 0.0075, 42.5),
    );
    assert!(surface.domain_holds(from, 0.0) && surface.domain_holds(to, 0.0));
    assert!(!surface.domain_holds(Point::new(edge_x - 0.0075, 40.0), 0.005));
    assert!(!surface.domain_holds_along(from, to, 0.005));
    let inner = (
        Point::new(edge_x - 0.2, 37.5),
        Point::new(edge_x - 0.2, 42.5),
    );
    assert!(surface.domain_holds_along(inner.0, inner.1, 0.0));
    // A move wholly outside, and one that starts outside, are not held.
    assert!(!surface.domain_holds_along(
        Point::new(edge_x + 0.5, 37.5),
        Point::new(edge_x + 0.5, 42.5),
        0.005
    ));
    assert!(!surface.domain_holds_along(
        Point::new(edge_x + 0.01, 30.0),
        Point::new(edge_x - 1.0, 30.0),
        0.005
    ));

    // Moves about the corner, from a fixed sequence: every one the
    // domain holds is held at every point.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        #[allow(clippy::cast_precision_loss, reason = "a fraction from 53 bits")]
        let unit = (state >> 11) as f64 / (1_u64 << 53) as f64;
        unit
    };
    let mut held = 0;
    for _ in 0..400 {
        let a = Point::new(edge_x - 0.15 + 0.2 * next(), 38.0 + 4.0 * next());
        let b = Point::new(edge_x - 0.15 + 0.2 * next(), 38.0 + 4.0 * next());
        let slack_mm = 0.01 * next();
        if !surface.domain_holds_along(a, b, slack_mm) {
            continue;
        }
        held += 1;
        let steps = (a.distance_to(b) / 1e-4).ceil().max(1.0);
        let mut k = 0.0;
        while k <= steps {
            let t = k / steps;
            let p = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            assert!(surface.domain_holds(p, slack_mm), "{a:?} to {b:?}: {p:?}");
            k += 1.0;
        }
    }
    assert!(held > 50, "{held}");
}

/// The wedge at (20, 30) as `wedge_at_20_30` has it, with `outline` in
/// the place of its rectangle.
fn bare_project_with_wedge_outline(outline: Vec<Vertex>) -> Project {
    let mut project = crate::surface::tests::bare_project(100.0, 80.0, 20.0);
    project.models.push(mesh_model("m1", wedge().mesh()));
    place(
        &mut project,
        "w",
        Some("m1"),
        vec![Polyline::new(outline, true)],
        Transform::translate(20.0, 30.0),
        Some((5.0, 15.0)),
    );
    project
}
