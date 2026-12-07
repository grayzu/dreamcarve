// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What two-sided machining added to validation
//! (`docs/specs/phase-7/two-sided-design.md`, "Data model → dc-project
//! (format 33)", "Validation"; two-sided functional spec, capabilities
//! 155, 158, 160, 162 and 163): one test a [`Problem`], each from the
//! two-sided project, which has none, or from a project with one side.

use super::super::*;
use super::only_located;
use crate::model::{ModelTab, Operation};
use crate::side::{Face, Flip, Sides};
use crate::test_support::{
    photo_project, relief_project, sample_model_tab, sample_project, sample_tab, tool_tbn_ultra,
    two_sided_project,
};

/// The two-sided project's Surface Finish on `face`.
fn finish_mut(p: &mut Project, face: Face) -> &mut SurfaceFinishOp {
    p.operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceFinish(op) if op.face == face => Some(op),
            _ => None,
        })
        .expect("the two-sided project has a Surface Finish a side")
}

fn ball_tab(p: &mut Project) -> &mut ModelTab {
    p.model_tabs.first_mut().expect("the ball has four tabs")
}

/// The problems of `p` with the code `code`.
fn coded(p: &Project, code: &str) -> Vec<Problem> {
    validate(p)
        .into_iter()
        .filter(|problem| problem.code() == code)
        .collect()
}

/// The two-sided project itself has nothing for validation to say: two
/// sides, a model centred in the thickness, tabs on it, a rough and a
/// finish a side.
#[test]
fn the_two_sided_project_is_valid() {
    assert_eq!(validate(&two_sided_project()), vec![]);
}

/// Capabilities 155 and 169: in a project with one side, an operation on
/// the bottom, a *Past the edge line*, a Profile's tab on the bottom and
/// a tab on a model are each an error, located at the thing itself. A
/// project with several has one finding, for the first in file order:
/// the operations, then the tabs, then the model tabs.
#[test]
fn a_one_sided_project_holds_nothing_of_the_bottom_side() {
    let code = "bottom_side_in_one_sided";

    let mut bottom_op = sample_project();
    bottom_op.operations = bottom_op
        .operations
        .into_iter()
        .map(|op| op.with_face(Face::Bottom))
        .collect();
    let problems = validate(&bottom_op);
    let message = only_located(&bottom_op, &problems, Severity::Error);
    assert_eq!(problems[0].code(), code);
    assert_eq!(problems[0].field().as_deref(), Some("operations[o1].face"));
    assert_eq!(
        message,
        "the project has one side, but operation `Cut out` (`o1`) is on the bottom side; move it to the top side, or set stock.sides to two sides"
    );

    let mut past_edge = relief_project();
    for op in &mut past_edge.operations {
        if let Operation::SurfaceFinish(finish) = op {
            finish.boundary = Boundary::ToModelEdge;
            finish.past_edge_mm = 1.0;
        }
    }
    let problems = validate(&past_edge);
    only_located(&past_edge, &problems, Severity::Error);
    assert_eq!(
        problems,
        vec![Problem::BottomSideInOneSided {
            first: TwoSidedOnly::PastEdge {
                operation: OperationId::new("o3"),
                name: "Finish".into(),
                past_edge_mm: 1.0,
            }
        }]
    );
    assert_eq!(
        problems[0].field().as_deref(),
        Some("operations[o3].past_edge_mm")
    );

    let mut bottom_tab = sample_project();
    bottom_tab.tabs = vec![
        sample_tab("tab1", 25.0, 0.0),
        PlacedTab {
            face: Face::Bottom,
            ..sample_tab("tab2", 0.0, 15.0)
        },
    ];
    let problems = validate(&bottom_tab);
    only_located(&bottom_tab, &problems, Severity::Error);
    assert_eq!(
        problems,
        vec![Problem::BottomSideInOneSided {
            first: TwoSidedOnly::BottomTab {
                tab: TabId::new("tab2")
            }
        }]
    );
    assert_eq!(problems[0].field().as_deref(), Some("tabs[tab2].face"));

    let mut model_tab = relief_project();
    model_tab.model_tabs = vec![ModelTab {
        instance: InstanceId::new("i2"),
        thickness_mm: 2.0,
        ..sample_model_tab("tab5", 10.0, 0.0)
    }];
    let problems = validate(&model_tab);
    only_located(&model_tab, &problems, Severity::Error);
    assert_eq!(
        problems,
        vec![Problem::BottomSideInOneSided {
            first: TwoSidedOnly::ModelTab {
                tab: TabId::new("tab5")
            }
        }]
    );
    assert_eq!(problems[0].field().as_deref(), Some("model_tabs[tab5]"));

    // All of them at once: one finding, the first operation's.
    let mut all = two_sided_project();
    all.stock.sides = Sides::One;
    all.tabs = bottom_tab.tabs;
    assert_eq!(
        coded(&all, code),
        vec![Problem::BottomSideInOneSided {
            first: TwoSidedOnly::PastEdge {
                operation: OperationId::new("o3"),
                name: "Finish the top".into(),
                past_edge_mm: 1.0,
            }
        }]
    );
    // Either flip makes them all right again.
    all.stock.sides = Sides::Two {
        flip: Flip::FrontToBack,
    };
    assert_eq!(coded(&all, code), vec![]);
}

/// Capability 155: two sides need the stock's thickness, since the
/// stock is turned over about the middle of it. Reported beside the
/// thickness's own error, on the sides.
#[test]
fn two_sides_need_a_thickness() {
    let mut p = two_sided_project();
    p.stock.thickness_mm = None;
    let problems = validate(&p);
    assert!(
        problems.contains(&Problem::StockThicknessUnset),
        "{problems:?}"
    );
    let ours = coded(&p, "two_sided_needs_thickness");
    assert_eq!(ours, vec![Problem::TwoSidedNeedsThickness]);
    assert!(ours[0].is_error());
    assert_eq!(ours[0].field().as_deref(), Some("stock.sides"));
    let text = crate::save(&p).unwrap();
    let map = crate::SourceMap::parse(&text).unwrap();
    assert!(map.locate("stock.sides").is_some());

    // One side with no thickness has the thickness's error alone.
    let mut one = sample_project();
    one.stock.thickness_mm = None;
    assert_eq!(coded(&one, "two_sided_needs_thickness"), vec![]);
}

/// Capability 158: in a two-sided project a model that reaches above the
/// stock top or below its bottom is an error, in place of the two
/// warnings a project with one side has, since both faces are cut.
#[test]
fn a_model_outside_a_two_sided_stock_is_an_error() {
    let code = "model_outside_stock";
    let ball = |p: &mut Project, top: f64, bottom: f64| {
        let inst = p.instances.first_mut().expect("the ball's instance");
        inst.z_top_mm = Some(top);
        inst.z_bottom_mm = Some(bottom);
    };

    let mut above = two_sided_project();
    ball(&mut above, 27.5, 7.5);
    let problems = validate(&above);
    let message = only_located(&above, &problems, Severity::Error);
    assert_eq!(problems[0].code(), code);
    assert_eq!(
        problems[0].field().as_deref(),
        Some("instances[i1].z_top_mm")
    );
    assert_eq!(
        message,
        "`Ball 1` (`i1`) reaches from 7.5 mm to 27.5 mm, outside the stock, which is 26 mm thick, and both of its faces are cut. Move the model into the stock's thickness"
    );

    let mut below = two_sided_project();
    ball(&mut below, 18.5, -1.5);
    let problems = validate(&below);
    only_located(&below, &problems, Severity::Error);
    assert_eq!(problems[0].code(), code);
    assert_eq!(
        problems[0].field().as_deref(),
        Some("instances[i1].z_bottom_mm")
    );

    // Taller than the stock: one finding, which says so.
    let mut taller = two_sided_project();
    ball(&mut taller, 28.0, -2.0);
    let problems = validate(&taller);
    let message = only_located(&taller, &problems, Severity::Error);
    assert!(
        message.ends_with("Make the model shallower or the stock thicker"),
        "{message}"
    );

    // Flush with both faces is inside.
    let mut flush = two_sided_project();
    ball(&mut flush, 26.0, 0.0);
    assert_eq!(validate(&flush), vec![]);

    // With one side the same model has its two warnings, as before.
    let mut one = relief_project();
    let inst = one.instances.get_mut(1).expect("the block's instance");
    inst.z_top_mm = Some(8.0);
    inst.z_bottom_mm = Some(-1.5);
    let codes: Vec<&str> = validate(&one).iter().map(Problem::code).collect();
    assert_eq!(codes, vec!["model_above_stock", "model_below_stock"]);
}

/// Capability 162: *Past the edge line* is read with the boundary *To
/// the model's edge* alone; with another it is an error unless 0.
#[test]
fn past_the_edge_line_needs_the_boundary_to_the_models_edge() {
    for boundary in [Boundary::AroundModel, Boundary::WholeStock] {
        let mut p = two_sided_project();
        finish_mut(&mut p, Face::Bottom).boundary = boundary.clone();
        let problems = validate(&p);
        only_located(&p, &problems, Severity::Error);
        assert_eq!(
            problems,
            vec![Problem::PastEdgeNeedsModelEdge {
                operation: OperationId::new("o5"),
                name: "Finish the bottom".into(),
                past_edge_mm: 1.0,
            }],
            "{boundary:?}"
        );
        assert_eq!(
            problems[0].field().as_deref(),
            Some("operations[o5].past_edge_mm")
        );
        finish_mut(&mut p, Face::Bottom).past_edge_mm = 0.0;
        assert_eq!(validate(&p), vec![], "{boundary:?}");
    }
}

/// Capability 162: *Past the edge line* goes no further than the tool
/// cuts or the stock is thick: at most the flute length of a tool that
/// records one (a tapered ball nose), at most the stock's thickness
/// otherwise, and at least minus the thickness. It must be a number.
#[test]
fn past_the_edge_line_is_held_to_the_flute_and_the_thickness() {
    let code = "past_edge_out_of_range";
    let with = |past_edge_mm: f64| {
        let mut p = two_sided_project();
        finish_mut(&mut p, Face::Top).past_edge_mm = past_edge_mm;
        p
    };
    // A ball nose records no flute length: the 26 mm thickness bounds it.
    for inside in [26.0, 0.0, -26.0] {
        assert_eq!(validate(&with(inside)), vec![], "{inside}");
    }
    for (outside, text) in [(26.5, "26.5"), (-27.0, "-27")] {
        let p = with(outside);
        let problems = validate(&p);
        let message = only_located(&p, &problems, Severity::Error);
        assert_eq!(
            problems,
            vec![Problem::PastEdgeOutOfRange {
                operation: OperationId::new("o3"),
                name: "Finish the top".into(),
                past_edge_mm: outside,
                most_mm: 26.0,
                flute: false,
                thickness_mm: 26.0,
            }]
        );
        assert_eq!(problems[0].code(), code);
        assert_eq!(
            message,
            format!(
                "operation `Finish the top` (`o3`) has Past the edge line set to {text} mm; it must be from -26 to 26 mm, no further than the stock is thick"
            )
        );
    }

    // The tapered ball nose has 19.05 mm of flute.
    let tapered = |past_edge_mm: f64| {
        let mut p = with(past_edge_mm);
        p.tools[1] = tool_tbn_ultra();
        p
    };
    assert_eq!(coded(&tapered(19.05), code), vec![]);
    assert_eq!(
        coded(&tapered(20.0), code),
        vec![Problem::PastEdgeOutOfRange {
            operation: OperationId::new("o3"),
            name: "Finish the top".into(),
            past_edge_mm: 20.0,
            most_mm: 19.05,
            flute: true,
            thickness_mm: 26.0,
        }]
    );

    let p = with(f64::NAN);
    let problems = validate(&p);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].code(), "non_finite");
    assert_eq!(
        problems[0].field().as_deref(),
        Some("operations[o3].past_edge_mm")
    );
}

/// Capability 163: a model tab is on the outline of an instance of a
/// model. One whose instance does not exist, places a shape, or has no
/// such profile is an error.
#[test]
fn a_model_tab_must_be_on_a_models_outline() {
    let code = "model_tab_not_on_model";

    let mut missing = two_sided_project();
    ball_tab(&mut missing).instance = InstanceId::new("nope");
    let problems = validate(&missing);
    let message = only_located(&missing, &problems, Severity::Error);
    assert_eq!(problems[0].code(), code);
    assert_eq!(
        problems[0].field().as_deref(),
        Some("model_tabs[tab1].instance")
    );
    assert_eq!(
        message,
        "model tab `tab1` is on instance `nope`, which does not exist"
    );

    let mut on_shape = two_sided_project();
    ball_tab(&mut on_shape).instance = InstanceId::new("i2");
    let problems = validate(&on_shape);
    only_located(&on_shape, &problems, Severity::Error);
    assert_eq!(
        problems,
        vec![Problem::ModelTabNotOnModel {
            tab: TabId::new("tab1"),
            why: NotOnModel::Shape {
                instance: InstanceId::new("i2"),
                name: "Alignment hole 1".into(),
            },
        }]
    );

    let mut no_profile = two_sided_project();
    ball_tab(&mut no_profile).profile = 3;
    let problems = validate(&no_profile);
    only_located(&no_profile, &problems, Severity::Error);
    assert_eq!(
        problems,
        vec![Problem::ModelTabNotOnModel {
            tab: TabId::new("tab1"),
            why: NotOnModel::NoProfile {
                instance: InstanceId::new("i1"),
                profile: 3,
                count: 1,
            },
        }]
    );
    assert_eq!(
        problems[0].field().as_deref(),
        Some("model_tabs[tab1].profile")
    );
}

/// Capability 163: a model tab's width and thickness are above 0, its
/// thickness at most the stock's, and its point a finite coordinate
/// within the limit.
#[test]
fn a_model_tabs_size_and_point_are_checked() {
    let code = "model_tab_size";
    for (field, value_mm, inside) in [
        ("width_mm", 0.0, false),
        ("width_mm", -2.0, false),
        ("thickness_mm", 0.0, false),
        ("thickness_mm", 26.5, false),
        ("thickness_mm", 26.0, true),
        ("width_mm", 0.5, true),
    ] {
        let mut p = two_sided_project();
        let tab = ball_tab(&mut p);
        match field {
            "width_mm" => tab.width_mm = value_mm,
            _ => tab.thickness_mm = value_mm,
        }
        let problems = validate(&p);
        if inside {
            assert_eq!(problems, vec![], "{field} {value_mm}");
            continue;
        }
        only_located(&p, &problems, Severity::Error);
        assert_eq!(
            problems,
            vec![Problem::ModelTabSize {
                tab: TabId::new("tab1"),
                field,
                value_mm,
                thickness_mm: Some(26.0),
                outline_mm: None,
            }],
            "{field} {value_mm}"
        );
        assert_eq!(problems[0].code(), code);
        assert_eq!(
            problems[0].field(),
            Some(format!("model_tabs[tab1].{field}"))
        );
    }

    let mut p = two_sided_project();
    ball_tab(&mut p).thickness_mm = 26.5;
    assert_eq!(
        validate(&p)[0].to_string(),
        "model tab `tab1` has thickness_mm 26.5 mm; it must be greater than 0 and at most the stock's thickness, 26 mm"
    );

    let mut p = two_sided_project();
    ball_tab(&mut p).x_mm = f64::INFINITY;
    ball_tab(&mut p).width_mm = f64::NAN;
    let fields: Vec<_> = validate(&p)
        .iter()
        .map(|problem| (problem.code(), problem.field()))
        .collect();
    assert_eq!(
        fields,
        vec![
            ("non_finite", Some("model_tabs[tab1].x_mm".to_owned())),
            ("non_finite", Some("model_tabs[tab1].width_mm".to_owned())),
        ]
    );
}

/// A tab's id is its own among the tabs of both lists: a model tab with
/// the id of a Profile's tab, or of another model tab, is a duplicate.
#[test]
fn a_tab_id_is_one_of_either_list() {
    let mut p = two_sided_project();
    // The ball's outline holds a Profile's tab too, as any outline may.
    p.tabs = vec![PlacedTab {
        height_mm: 4.0,
        ..sample_tab("tab1", 5.0, 5.0)
    }];
    assert_eq!(
        validate(&p),
        vec![Problem::DuplicateTabId {
            id: TabId::new("tab1")
        }]
    );

    let mut p = two_sided_project();
    ball_tab(&mut p).id = TabId::new("tab4");
    assert_eq!(
        validate(&p),
        vec![Problem::DuplicateTabId {
            id: TabId::new("tab4")
        }]
    );
}

/// Capability 160, as amended on 2026-12-06: an enabled Photo V-Carve
/// on the bottom side is an error, a bitmap having no mirrored form. On
/// the top side, or disabled, it is not.
#[test]
fn a_photo_v_carve_on_the_bottom_side_is_an_error() {
    let code = "photo_on_bottom_side";
    let mut p = photo_project();
    p.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    assert_eq!(coded(&p, code), vec![], "on the top side");
    let before = validate(&p);

    let photo = p
        .operations
        .iter()
        .position(|op| matches!(op, Operation::PhotoVCarve(_)))
        .expect("the photo project has a Photo V-Carve");
    p.operations[photo] = p.operations[photo].clone().with_face(Face::Bottom);
    let ours = coded(&p, code);
    let id = p.operations[photo].id().clone();
    assert_eq!(
        ours,
        vec![Problem::PhotoOnBottomSide {
            operation: id.clone(),
            name: p.operations[photo].name().to_owned(),
        }]
    );
    assert!(ours[0].is_error());
    assert_eq!(ours[0].field(), Some(format!("operations[{id}].face")));
    let text = crate::save(&p).unwrap();
    let map = crate::SourceMap::parse(&text).unwrap();
    assert!(map.locate(&format!("operations[{id}].face")).is_some());
    assert_eq!(validate(&p).len(), before.len() + 1, "and nothing else");

    if let Operation::PhotoVCarve(op) = &mut p.operations[photo] {
        op.enabled = false;
    }
    assert_eq!(coded(&p, code), vec![], "disabled");
}

/// The two refusals that were the surface generators' alone (slice 29,
/// `CamError::SurfaceModelTab`), validation's since slice 34, so the
/// window shows them at the tab's field: a tab as wide as its whole
/// outline (a bridge needs stock either side of it; a skin is a negative
/// *Past the edge line*), on the edge of a hole in the model, or on a
/// heightmap, which has no edge line.
#[test]
fn a_model_tab_as_wide_as_its_outline_on_a_hole_or_on_a_heightmap_is_refused() {
    // The fixture's outline is a square on its corner, 10 mm from its
    // centre to each corner: 4 × √200 mm round.
    let around_mm = 4.0 * 200f64.sqrt();
    let mut wide = two_sided_project();
    ball_tab(&mut wide).width_mm = around_mm;
    let problems = validate(&wide);
    only_located(&wide, &problems, Severity::Error);
    let [
        Problem::ModelTabSize {
            field: "width_mm",
            outline_mm: Some(outline_mm),
            ..
        },
    ] = problems.as_slice()
    else {
        panic!("{problems:?}");
    };
    assert!((outline_mm - around_mm).abs() < 1e-9);
    assert_eq!(
        problems[0].field().as_deref(),
        Some("model_tabs[tab1].width_mm")
    );
    assert!(problems[0].to_string().contains("whole length"));
    let mut narrower = two_sided_project();
    ball_tab(&mut narrower).width_mm = around_mm - 0.01;
    assert_eq!(validate(&narrower), vec![]);

    // A hole in the ball: its edge is no place for a model's tab.
    let mut holed = two_sided_project();
    let of = holed.instances[0].definition.clone();
    holed
        .definitions
        .get_mut(&of)
        .unwrap()
        .profiles
        .push(dc_geometry::Polyline::new(
            vec![
                dc_geometry::Vertex::line(-2.0, -2.0),
                dc_geometry::Vertex::line(2.0, -2.0),
                dc_geometry::Vertex::line(2.0, 2.0),
                dc_geometry::Vertex::line(-2.0, 2.0),
            ],
            true,
        ));
    assert!(!holed.definitions[&of].is_hole(0));
    assert!(holed.definitions[&of].is_hole(1));
    assert_eq!(validate(&holed), vec![], "the outer edge holds its tabs");
    ball_tab(&mut holed).profile = 1;
    let problems = validate(&holed);
    only_located(&holed, &problems, Severity::Error);
    assert_eq!(
        problems,
        vec![Problem::ModelTabNotOnModel {
            tab: TabId::new("tab1"),
            why: NotOnModel::Hole {
                instance: InstanceId::new("i1"),
                name: holed.instances[0].name.clone(),
                profile: 1,
            },
        }]
    );
    assert_eq!(
        problems[0].field().as_deref(),
        Some("model_tabs[tab1].profile")
    );

    // A heightmap.
    let mut heightmap = two_sided_project();
    let relief = crate::test_support::relief_project();
    let picture = relief
        .models
        .iter()
        .find(|m| matches!(m.shape, crate::ModelShape::Heightmap(_)))
        .expect("the relief is a heightmap")
        .shape
        .clone();
    heightmap.models[0].shape = picture;
    let problems: Vec<Problem> = validate(&heightmap)
        .into_iter()
        .filter(|p| p.code() == "model_tab_not_on_model")
        .collect();
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(problems.iter().all(|p| matches!(
        p,
        Problem::ModelTabNotOnModel {
            why: NotOnModel::Heightmap { .. },
            ..
        }
    )));
    assert_eq!(
        problems[0].field().as_deref(),
        Some("model_tabs[tab1].instance")
    );
}
