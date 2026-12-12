// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tabs on drawn shapes in a two-sided project
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 232–235;
//! slice 65): a model tab on a drawn shape, how each side's view holds
//! it, its default thickness, and how Profile tabs become such tabs and
//! back when a file is read or the project is turned over.

use super::*;
use crate::model::{ModelTab, TabShape};
use crate::test_support::sample_model_tab;
use crate::{
    InstanceId, MigrationNote, Problem, SHAPE_TAB_THICKNESS_MM, Severity, TabId,
    shape_tab_thickness_mm,
};

/// The sample's rectangle, `i1`, in 12 mm stock cut from two sides, cut
/// out by the sample's Profile with no tab request, with a 3 mm model tab
/// `tab1` on its bottom edge.
fn drawn_two_sided() -> Project {
    let mut project = sample_project();
    project.stock.thickness_mm = Some(12.0);
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    if let Some(Operation::Profile(profile)) = project.operations.first_mut() {
        profile.tabs = None;
    }
    project.model_tabs = vec![ModelTab {
        width_mm: 8.0,
        thickness_mm: 3.0,
        shape: TabShape::Smooth,
        ..sample_model_tab("tab1", 25.0, 0.0)
    }];
    project
}

/// Capabilities 232 and 233: each side's view holds a drawn shape's tab
/// as a Profile tab of that side whose top is the tab's top face seen
/// from it, half the stock and half the tab above its own bed; its
/// place, width and shape are the tab's.
#[test]
fn a_drawn_shapes_tab_stands_mid_stock_in_both_views() {
    let project = drawn_two_sided();
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).unwrap();
        let [tab] = view.tabs.as_slice() else {
            panic!("{face:?}: one tab in the view: {:?}", view.tabs);
        };
        assert_eq!(tab.id, TabId::new("tab1"), "{face:?}");
        assert_eq!(tab.instance, InstanceId::new("i1"), "{face:?}");
        assert_eq!((tab.x_mm, tab.y_mm), (25.0, 0.0), "{face:?}");
        assert_eq!(tab.width_mm, 8.0, "{face:?}");
        assert_eq!(tab.height_mm, 7.5, "{face:?}");
        assert_eq!(tab.shape, TabShape::Smooth, "{face:?}");
        assert_eq!(tab.face, Face::Top, "{face:?}: on the view's top");
        assert_eq!(view.model_tabs, project.model_tabs, "{face:?}");
    }
    // The project itself is not changed by its views.
    assert!(project.tabs.is_empty());
}

/// A model's tab is left to the surface operations, as before: no view
/// makes a Profile tab of it.
#[test]
fn a_models_tab_is_not_a_profiles_in_either_view() {
    let project = two_sided_project();
    assert!(!project.model_tabs.is_empty());
    for face in [Face::Top, Face::Bottom] {
        assert!(project.on_side(face).unwrap().tabs.is_empty(), "{face:?}");
    }
}

/// Capability 232: a new tab is 3 mm thick, or a third of thinner stock;
/// 3 mm with no thickness set.
#[test]
fn a_new_tab_is_three_mm_or_a_third_of_thin_stock() {
    let mut stock = sample_project().stock;
    for (thickness_mm, tab_mm) in [(Some(12.0), 3.0), (Some(18.0), 3.0), (Some(6.0), 2.0)] {
        stock.thickness_mm = thickness_mm;
        assert_eq!(shape_tab_thickness_mm(&stock), tab_mm, "{thickness_mm:?}");
    }
    stock.thickness_mm = Some(4.5);
    assert!((shape_tab_thickness_mm(&stock) - 1.5).abs() < 1e-12);
    stock.thickness_mm = None;
    assert_eq!(shape_tab_thickness_mm(&stock), SHAPE_TAB_THICKNESS_MM);
}

/// Capability 235: Profile tabs on drawn shapes become the shapes' tabs,
/// Height becoming Thickness, and back; a Profile tab on a model and a
/// model's tab are left as they are; two → one → two is exact.
#[test]
fn profile_tabs_become_the_shapes_and_back() {
    let mut one = sample_project();
    one.stock.thickness_mm = Some(12.0);
    one.tabs = vec![
        PlacedTab {
            shape: TabShape::Smooth,
            height_mm: 4.0,
            ..sample_tab("tab3", 25.0, 0.0)
        },
        sample_tab("tab4", 0.0, 15.0),
    ];
    let (two, count) = one.tabs_made_two_sided();
    assert_eq!(count, 2);
    assert!(two.tabs.is_empty());
    assert_eq!(
        two.model_tabs,
        vec![
            ModelTab {
                id: TabId::new("tab3"),
                instance: InstanceId::new("i1"),
                profile: 0,
                x_mm: 25.0,
                y_mm: 0.0,
                width_mm: 6.0,
                thickness_mm: 4.0,
                shape: TabShape::Smooth,
            },
            ModelTab {
                id: TabId::new("tab4"),
                instance: InstanceId::new("i1"),
                profile: 0,
                x_mm: 0.0,
                y_mm: 15.0,
                width_mm: 6.0,
                thickness_mm: 2.0,
                shape: TabShape::Rect,
            },
        ]
    );
    let (back, count) = two.tabs_made_one_sided();
    assert_eq!(count, 2);
    assert!(back.model_tabs.is_empty());
    assert_eq!(back.tabs, one.tabs);
    assert_eq!(back.tabs_made_two_sided().0, two);

    // A model's tabs, and a Profile tab on a model, are not the shapes'.
    let mut model = two_sided_project();
    model.tabs = vec![sample_tab("tab9", 0.0, 10.0)];
    assert_eq!(model.tabs_made_two_sided(), (model.clone(), 0));
    assert_eq!(model.tabs_made_one_sided(), (model.clone(), 0));
}

/// Capability 235: a two-sided file whose drawn shape has Profile tabs
/// (a Height and a side, as formats 33 and 34 wrote them before this
/// change) is read with them the shape's tabs, and the load says how
/// many; the same tabs in a one-sided file are read as they are.
#[test]
fn a_two_sided_file_reads_its_drawn_shapes_profile_tabs_as_its_tabs() {
    let mut legacy = sample_project();
    legacy.stock.thickness_mm = Some(12.0);
    legacy.stock.sides = Sides::Two {
        flip: Flip::FrontToBack,
    };
    legacy.tabs = vec![
        sample_tab("tab1", 25.0, 0.0),
        PlacedTab {
            face: Face::Bottom,
            height_mm: 3.0,
            ..sample_tab("tab2", 25.0, 30.0)
        },
    ];
    let loaded = load(save(&legacy).unwrap().as_bytes()).unwrap();
    assert!(loaded.project.tabs.is_empty());
    assert_eq!(
        loaded
            .project
            .model_tabs
            .iter()
            .map(|t| (t.id.as_str(), t.thickness_mm))
            .collect::<Vec<_>>(),
        [("tab1", 2.0), ("tab2", 3.0)]
    );
    assert_eq!(
        loaded.notes,
        vec![MigrationNote::TabsMadeTwoSided { count: 2 }]
    );
    let note = loaded.notes[0].to_string();
    assert!(note.contains("2 tabs"), "{note}");

    let mut one = legacy.clone();
    one.stock.sides = Sides::One;
    one.tabs[1].face = Face::Top;
    let loaded = load(save(&one).unwrap().as_bytes()).unwrap();
    assert_eq!(loaded.project, one);
    assert!(loaded.notes.is_empty());
}

/// Capability 232: a model tab writes its shape only when it is not
/// Rect, so a file of model tabs written before reads and writes the
/// same bytes.
#[test]
fn a_model_tab_writes_its_shape_only_when_smooth() {
    let project = two_sided_project();
    let text = save(&project).unwrap();
    assert!(!text.contains("\"shape\": \"rect\""), "{text}");
    let mut smooth = drawn_two_sided();
    smooth.model_tabs[0].shape = TabShape::Smooth;
    let text = save(&smooth).unwrap();
    assert!(
        text.contains("      \"thickness_mm\": 3.0,\n      \"shape\": \"smooth\"\n"),
        "{text}"
    );
    assert_eq!(load(text.as_bytes()).unwrap().project, smooth);
}

/// Capability 232: in a two-sided project a model tab on a drawn shape,
/// on its outline or a hole's, is no problem; one thicker than the stock
/// is `model_tab_size` at its thickness.
#[test]
fn validation_takes_a_drawn_shapes_tab_and_refuses_one_too_thick() {
    let project = drawn_two_sided();
    assert_eq!(validate(&project), Vec::<Problem>::new());
    let mut thick = project.clone();
    thick.model_tabs[0].thickness_mm = 12.5;
    let problems = validate(&thick);
    assert!(
        problems.iter().any(|p| p.code() == "model_tab_size"
            && p.field().as_deref() == Some("model_tabs[tab1].thickness_mm")),
        "{problems:?}"
    );
}

/// Capability 234: a Profile's tab request in a two-sided project is a
/// warning at the request, `tab_request_two_sided`; in a one-sided
/// project it is what it always was.
#[test]
fn a_tab_request_in_a_two_sided_project_is_a_warning_at_it() {
    let mut project = sample_project();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let problems = validate(&project);
    let found = problems
        .iter()
        .find(|p| p.code() == "tab_request_two_sided")
        .unwrap_or_else(|| panic!("{problems:?}"));
    assert_eq!(found.severity(), Severity::Warning);
    assert_eq!(found.field().as_deref(), Some("operations[o1].tabs"));
    let said = found.to_string();
    assert!(said.contains("Cut out"), "{said}");
    assert!(
        !validate(&sample_project())
            .iter()
            .any(|p| p.code() == "tab_request_two_sided")
    );
}
