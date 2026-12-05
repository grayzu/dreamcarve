// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Shapes and pictures selected together (phase 4, functional capability
//! 58b; added 2026-11-29, after the maintainer's testing: "Shapes and
//! pictures cannot be selected together. A user should be able to select
//! them all and modify them together."). Shift and Ctrl add and toggle
//! across the two kinds, a marquee takes both, Select All takes the
//! visible shapes and the visible, unlocked pictures; a move, a delete
//! and a typed X or Y act on all of them as one undo step; W and H are
//! read-only; the turns are disabled and Centre on stock and Align act on
//! the joint box.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::arrange::{self, Action as Arrange, Align, Disabled};
use dc_app::import::{PictureImport, Purpose};
use dc_app::origin::Origin;
use dc_app::properties::{self, Field};
use dc_app::test_support::Harness;
use dc_app::tree::MenuItem;
use dc_app::viewport::pick;
use dc_app::{ClickMode, Command, CommandError, Hit, Selection, items};
use dc_geometry::{Point, Rect};
use dc_import::ImageFormat;
use dc_project::{Bitmap, BitmapId, InstanceId, Units};

use common::{fixture, plaque, read};

fn b(id: &str) -> BitmapId {
    BitmapId::new(id)
}

fn i(id: &str) -> InstanceId {
    InstanceId::new(id)
}

/// The Add picture sheet over `tests/fixtures/photo/<name>`, `width_mm`
/// wide.
fn sheet(name: &str, width_mm: f64) -> PictureImport {
    let file = fixture(&format!("photo/{name}"));
    let format = file
        .extension()
        .and_then(|e| ImageFormat::from_extension(&e.to_string_lossy()))
        .expect("a picture's extension");
    let mut sheet = PictureImport::open(format, name, &read(&file), Purpose::Import);
    sheet.set_width_mm(width_mm);
    sheet
}

/// The plaque (shapes `i1` to `i10`, none grouped or locked) with the
/// colour picture added: bitmap `b1`, “colour”, 20 × 20 mm at the
/// origin. Nothing is selected.
fn plaque_and_picture() -> Harness {
    let mut harness = Harness::from_project(plaque());
    harness
        .app
        .import_picture(&sheet("colour.jpg", 20.0))
        .expect("the colour picture imports");
    harness.app.select(Selection::Nothing);
    harness
}

fn bitmap(harness: &Harness, id: &str) -> Bitmap {
    harness
        .app
        .project()
        .bitmaps
        .iter()
        .find(|b| b.id.as_str() == id)
        .cloned()
        .unwrap_or_else(|| panic!("no bitmap {id}"))
}

fn steps(harness: &Harness) -> usize {
    harness.app.history().undo_labels().count()
}

/// The joint box of `instances` and `bitmaps`, as Properties shows it.
fn joint(harness: &Harness, instances: &[InstanceId], bitmaps: &[BitmapId]) -> Rect {
    items::placement(harness.app.project(), instances, bitmaps)
        .expect("a joint placement")
        .bounds
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Capability 58b: on the Viewport and in the Design Tree, Shift adds and
/// Ctrl/⌘ toggles a picture in a selection of shapes and a shape in a
/// selection of pictures; a plain click selects the one thing alone. A
/// selection that loses its last picture or its last shape is of the
/// other kind alone again, and tabs are still selected alone.
#[test]
fn shift_and_ctrl_click_mix_shapes_and_pictures() {
    let shapes = Selection::Instances(vec![i("i1")]);
    let mixed = shapes.clicked(&Hit::Bitmap(b("b1")), ClickMode::Add);
    assert_eq!(
        mixed,
        Selection::Mixed {
            instances: vec![i("i1")],
            bitmaps: vec![b("b1")],
        }
    );
    assert_eq!(mixed.instances(), [i("i1")]);
    assert_eq!(mixed.bitmaps(), [b("b1")]);
    assert!(!mixed.is_empty());
    // Ctrl takes the picture out again, and a shape in.
    assert_eq!(
        mixed.clicked(&Hit::Bitmap(b("b1")), ClickMode::Toggle),
        Selection::Instances(vec![i("i1")])
    );
    assert_eq!(
        mixed.clicked(&Hit::Instance(i("i2")), ClickMode::Toggle),
        Selection::Mixed {
            instances: vec![i("i1"), i("i2")],
            bitmaps: vec![b("b1")],
        }
    );
    assert_eq!(
        mixed.clicked(&Hit::Instance(i("i1")), ClickMode::Toggle),
        Selection::Bitmaps(vec![b("b1")])
    );
    // The reverse: a shape added to pictures.
    let pictures = Selection::Bitmaps(vec![b("b1")]);
    assert_eq!(
        pictures.clicked(&Hit::Instance(i("i3")), ClickMode::Add),
        Selection::Mixed {
            instances: vec![i("i3")],
            bitmaps: vec![b("b1")],
        }
    );
    // A plain click is the one thing alone.
    assert_eq!(
        mixed.clicked(&Hit::Bitmap(b("b1")), ClickMode::Replace),
        Selection::Bitmaps(vec![b("b1")])
    );
    assert_eq!(
        mixed.clicked(&Hit::Instance(i("i1")), ClickMode::Replace),
        Selection::Instances(vec![i("i1")])
    );
    // Shift on nothing keeps it all; a plain click on nothing clears.
    assert_eq!(mixed.clicked(&Hit::Nothing, ClickMode::Add), mixed);
    assert_eq!(
        mixed.clicked(&Hit::Nothing, ClickMode::Replace),
        Selection::Nothing
    );
    // Of the items, the kind that has some: never an empty half.
    assert_eq!(
        Selection::of_items(vec![i("i1")], Vec::new()),
        Selection::Instances(vec![i("i1")])
    );
    assert_eq!(
        Selection::of_items(Vec::new(), vec![b("b1")]),
        Selection::Bitmaps(vec![b("b1")])
    );
    assert_eq!(
        Selection::of_items(Vec::new(), Vec::new()),
        Selection::Nothing
    );

    // Through the app, as a picture's row or the Viewport clicks it.
    let mut harness = plaque_and_picture();
    let before = steps(&harness);
    harness.app.select(Selection::Instances(vec![i("i4")]));
    harness.app.click_picture(&b("b1"), ClickMode::Add);
    assert_eq!(harness.app.selection().instances(), [i("i4")]);
    assert_eq!(harness.app.selected_pictures(), [b("b1")]);
    harness.app.click_picture(&b("b1"), ClickMode::Toggle);
    assert_eq!(
        harness.app.selection(),
        &Selection::Instances(vec![i("i4")])
    );
    harness.app.click_picture(&b("b1"), ClickMode::Toggle);
    harness.app.click_picture(&b("b1"), ClickMode::Replace);
    assert_eq!(harness.app.selection(), &Selection::Bitmaps(vec![b("b1")]));
    assert_eq!(steps(&harness), before, "selecting is no undo step");
    // A picture deleted leaves the shapes selected, alone.
    harness
        .app
        .select(Selection::of_items(vec![i("i4")], vec![b("b1")]));
    harness
        .run(Command::DeleteBitmaps(vec![b("b1")]))
        .expect("deletes");
    assert_eq!(
        harness.app.selection(),
        &Selection::Instances(vec![i("i4")])
    );
}

/// Capability 58b: a marquee takes the shapes and the visible, unlocked
/// pictures it touches together; Shift adds both and Ctrl toggles both.
#[test]
fn a_marquee_takes_shapes_and_pictures_together() {
    let mut harness = plaque_and_picture();
    let square = joint(&harness, &[i("i4")], &[]);
    // From the picture's middle to just inside the square's corner.
    let rect = Rect {
        min: Point::new(10.0, 10.0),
        max: Point::new(square.min.x + 1.0, square.min.y + 1.0),
    };
    let scene = harness.app.scene().clone();
    let shapes = pick::touching(&scene, rect);
    assert!(shapes.contains(&i("i4")), "{shapes:?}");
    let pictures = pick::pictures_touching(&scene, rect);
    assert_eq!(pictures, [b("b1")]);
    let project = harness.app.project().clone();
    let boxed = Selection::Nothing.boxed_items(&project, &shapes, &pictures, ClickMode::Replace);
    assert_eq!(
        boxed,
        Selection::Mixed {
            instances: shapes.clone(),
            bitmaps: vec![b("b1")],
        }
    );
    // Shift adds what it touches to what there is.
    let held = Selection::Instances(vec![i("i10")]);
    let added = held.boxed_items(&project, &shapes, &pictures, ClickMode::Add);
    assert_eq!(added.instances()[0], i("i10"));
    assert!(shapes.iter().all(|id| added.instances().contains(id)));
    assert_eq!(added.bitmaps(), [b("b1")]);
    // Ctrl toggles each: twice is where it began.
    let toggled = boxed.boxed_items(&project, &shapes, &pictures, ClickMode::Toggle);
    assert_eq!(toggled, Selection::Nothing);
    // A marquee over the picture alone takes the picture alone.
    let corner = Rect {
        min: Point::new(1.0, 1.0),
        max: Point::new(2.0, 2.0),
    };
    assert!(pick::touching(&scene, corner).is_empty());
    assert_eq!(
        Selection::Nothing.boxed_items(
            &project,
            &[],
            &pick::pictures_touching(&scene, corner),
            ClickMode::Replace
        ),
        Selection::Bitmaps(vec![b("b1")])
    );
    // Locked, the picture is a backdrop the marquee leaves alone.
    harness
        .run(Command::SetBitmapFlags {
            ids: vec![b("b1")],
            visible: None,
            locked: Some(true),
        })
        .expect("locks");
    assert!(pick::pictures_touching(harness.app.scene(), rect).is_empty());
}

/// Capability 58b: Select All takes every visible shape and every
/// visible picture that is not locked (a locked picture is a backdrop,
/// phase 5 capability 101).
#[test]
fn select_all_takes_visible_shapes_and_unlocked_pictures() {
    let mut harness = plaque_and_picture();
    let all: Vec<InstanceId> = harness
        .app
        .project()
        .instances
        .iter()
        .map(|i| i.id.clone())
        .collect();
    assert_eq!(
        items::select_all(harness.app.project()),
        Selection::Mixed {
            instances: all.clone(),
            bitmaps: vec![b("b1")],
        }
    );
    harness
        .run(Command::SetInstanceFlags {
            ids: vec![i("i10")],
            visible: Some(false),
            locked: None,
        })
        .expect("hides");
    harness
        .run(Command::SetBitmapFlags {
            ids: vec![b("b1")],
            visible: None,
            locked: Some(true),
        })
        .expect("locks");
    let visible: Vec<InstanceId> = all.iter().filter(|id| **id != i("i10")).cloned().collect();
    assert_eq!(
        items::select_all(harness.app.project()),
        Selection::Instances(visible)
    );
}

/// Capability 58b: a drag or a nudge of shapes and pictures together is
/// one `items::move_by`, one undo step named for both, which moves every
/// one by the same distance; undo puts them all back.
#[test]
fn a_joint_move_is_one_undo_step() {
    let mut harness = plaque_and_picture();
    let before = harness.app.project().clone();
    let square = joint(&harness, &[i("i4")], &[]);
    let count = steps(&harness);
    let command = items::move_by(harness.app.project(), &[i("i4")], &[b("b1")], 5.0, -3.0)
        .expect("a joint move");
    harness.run(command).expect("moves");
    assert_eq!(steps(&harness), count + 1, "one undo step");
    assert_eq!(harness.app.undo_label(), Some("Move “square” and “colour”"));
    let picture = bitmap(&harness, "b1");
    assert!(near(picture.x_mm, 5.0) && near(picture.y_mm, -3.0));
    let moved = joint(&harness, &[i("i4")], &[]);
    assert!(near(moved.min.x, square.min.x + 5.0) && near(moved.min.y, square.min.y - 3.0));
    // Several of each are counted.
    let command = items::move_by(
        harness.app.project(),
        &[i("i4"), i("i3")],
        &[b("b1")],
        1.0,
        0.0,
    )
    .expect("a joint move");
    harness.run(command).expect("moves");
    assert_eq!(harness.app.undo_label(), Some("Move 2 shapes and “colour”"));
    harness.app.undo();
    harness.app.undo();
    assert_eq!(harness.app.project(), &before, "undo puts both back");
    // No distance is no step.
    assert!(matches!(
        items::move_by(harness.app.project(), &[i("i4")], &[b("b1")], 0.0, 0.0),
        Err(CommandError::NothingToDo)
    ));
    // One kind alone is that kind's own command, as before.
    assert!(matches!(
        items::move_by(harness.app.project(), &[], &[b("b1")], 1.0, 0.0),
        Ok(Command::MoveBitmaps { .. })
    ));
    assert!(matches!(
        items::move_by(harness.app.project(), &[i("i4")], &[], 1.0, 0.0),
        Ok(Command::TransformInstances { .. })
    ));
}

/// Capability 58b: a locked shape or picture refuses the joint move, and
/// the refusal names it; nothing moves.
#[test]
fn a_locked_item_refuses_the_joint_move() {
    let mut harness = plaque_and_picture();
    assert!(items::refusal(harness.app.project(), &[i("i4")], &[b("b1")]).is_none());
    harness
        .run(Command::SetBitmapFlags {
            ids: vec![b("b1")],
            visible: None,
            locked: Some(true),
        })
        .expect("locks");
    let picture = items::move_by(harness.app.project(), &[i("i4")], &[b("b1")], 5.0, 0.0);
    assert!(
        matches!(&picture, Err(CommandError::PictureLocked { names }) if names == &["colour"]),
        "{picture:?}"
    );
    assert!(items::refusal(harness.app.project(), &[i("i4")], &[b("b1")]).is_some());
    harness
        .run(Command::SetInstanceFlags {
            ids: vec![i("i4")],
            visible: None,
            locked: Some(true),
        })
        .expect("locks");
    let shape = items::move_by(harness.app.project(), &[i("i4")], &[b("b1")], 5.0, 0.0);
    assert!(
        matches!(&shape, Err(CommandError::Locked { names }) if names == &["square"]),
        "{shape:?}"
    );
}

/// Capability 58b: Delete, Hide and Lock act on the shapes and the
/// pictures together, each one undo step; undo brings them all back.
#[test]
fn a_joint_delete_is_one_undo_step() {
    let mut harness = plaque_and_picture();
    let before = harness.app.project().clone();
    harness
        .app
        .select(Selection::of_items(vec![i("i4")], vec![b("b1")]));
    let count = steps(&harness);
    let delete = items::menu_command(
        harness.app.project(),
        MenuItem::Delete,
        &[i("i4")],
        &[b("b1")],
    )
    .expect("Delete for both");
    harness.run(delete).expect("deletes");
    assert_eq!(steps(&harness), count + 1, "one undo step");
    assert_eq!(
        harness.app.undo_label(),
        Some("Delete “square” and “colour”")
    );
    let project = harness.app.project();
    assert!(project.bitmaps.is_empty());
    assert!(!project.instances.iter().any(|x| x.id == i("i4")));
    assert_eq!(harness.app.selection(), &Selection::Nothing);
    harness.app.undo();
    assert_eq!(harness.app.project(), &before, "undo brings both back");

    let hide = items::menu_command(
        harness.app.project(),
        MenuItem::Hide,
        &[i("i4")],
        &[b("b1")],
    )
    .expect("Hide for both");
    harness.run(hide).expect("hides");
    assert!(!bitmap(&harness, "b1").visible);
    assert!(
        !common::instance_of(harness.app.project(), "i4").visible,
        "the shape is hidden too"
    );
    assert_eq!(steps(&harness), count + 1, "one step, after the undo");
    let lock =
        items::toggle_locked(harness.app.project(), &[i("i4")], &[b("b1")]).expect("Lock for both");
    harness.run(lock).expect("locks");
    assert!(bitmap(&harness, "b1").locked);
    assert!(common::instance_of(harness.app.project(), "i4").locked);
    let unlock = items::toggle_locked(harness.app.project(), &[i("i4")], &[b("b1")])
        .expect("Unlock for both");
    harness.run(unlock).expect("unlocks");
    assert!(!bitmap(&harness, "b1").locked);
}

/// Capability 58b: Properties shows the joint box; a typed X or Y places
/// the chosen Origin's point of it and moves everything as one undo step;
/// W and H are read-only and refused with the reason.
#[test]
fn joint_x_and_y_typed_move_everything() {
    let mut harness = plaque_and_picture();
    let (shapes, pictures) = (vec![i("i4")], vec![b("b1")]);
    let square = joint(&harness, &shapes, &[]);
    let placement =
        items::placement(harness.app.project(), &shapes, &pictures).expect("a placement");
    // The picture's footprint is from the origin, the square's box past it.
    assert!(near(placement.bounds.min.x, 0.0) && near(placement.bounds.min.y, 0.0));
    assert!(near(placement.bounds.max.x, square.max.x));
    assert!(near(placement.bounds.max.y, square.max.y));
    assert_eq!(placement.count, 2);
    assert!(!placement.any_locked);
    assert!(!items::read_only(&placement, Field::X));
    assert!(!items::read_only(&placement, Field::Y));
    assert!(items::read_only(&placement, Field::W));
    assert!(items::read_only(&placement, Field::H));

    // X with the bottom-left chosen: the box's left edge goes there.
    let count = steps(&harness);
    let edit = properties::parse(&placement, Field::X, "30", Units::Mm, true).expect("parses");
    let command = items::edit(
        harness.app.project(),
        &shapes,
        &pictures,
        edit,
        Origin::BottomLeft,
    )
    .expect("a move");
    harness.run(command).expect("moves");
    assert_eq!(steps(&harness), count + 1);
    assert_eq!(harness.app.undo_label(), Some("Move “square” and “colour”"));
    assert!(near(bitmap(&harness, "b1").x_mm, 30.0));
    assert!(near(joint(&harness, &shapes, &pictures).min.x, 30.0));
    // Y with the centre chosen: the box's centre goes there.
    let placement = items::placement(harness.app.project(), &shapes, &pictures).unwrap();
    let edit = properties::parse(&placement, Field::Y, "60", Units::Mm, true).expect("parses");
    let command = items::edit(
        harness.app.project(),
        &shapes,
        &pictures,
        edit,
        Origin::Centre,
    )
    .expect("a move");
    harness.run(command).expect("moves");
    let after = joint(&harness, &shapes, &pictures);
    assert!(near((after.min.y + after.max.y) / 2.0, 60.0), "{after:?}");
    assert!(
        near(after.width_mm(), placement.bounds.width_mm()),
        "a move keeps the size"
    );
    // W is refused, with the reason.
    let placement = items::placement(harness.app.project(), &shapes, &pictures).unwrap();
    let edit = properties::parse(&placement, Field::W, "50", Units::Mm, true).expect("parses");
    let refused = items::edit(
        harness.app.project(),
        &shapes,
        &pictures,
        edit,
        Origin::Centre,
    );
    assert!(
        matches!(&refused, Err(CommandError::FieldRefused { field, .. }) if field == "width"),
        "{refused:?}"
    );
    // Locked, every field is read-only.
    harness
        .run(Command::SetBitmapFlags {
            ids: pictures.clone(),
            visible: None,
            locked: Some(true),
        })
        .expect("locks");
    let placement = items::placement(harness.app.project(), &shapes, &pictures).unwrap();
    assert!(placement.any_locked);
    assert!(items::read_only(&placement, Field::X));
}

/// Capability 58b: with pictures among the shapes the turns are disabled
/// with the reason; Centre on stock centres the joint box, and Align
/// moves each item by its own box, each one undo step.
#[test]
fn turns_are_disabled_and_arrange_acts_on_the_joint_box() {
    let mut harness = plaque_and_picture();
    let (shapes, pictures) = (vec![i("i4")], vec![b("b1")]);
    let project = harness.app.project().clone();
    for turn in [
        Arrange::RotateClockwise,
        Arrange::RotateAnticlockwise,
        Arrange::Rotate { angle_deg: 30.0 },
        Arrange::FlipHorizontal,
        Arrange::FlipVertical,
    ] {
        assert_eq!(
            arrange::disabled_for(&project, &shapes, &pictures, turn),
            Some(Disabled::WithPictures),
            "{turn:?}"
        );
        assert_eq!(
            arrange::arrange_items(&project, &shapes, &pictures, turn, Origin::Centre),
            Err(Disabled::WithPictures)
        );
    }
    assert_eq!(
        arrange::disabled(&project, &shapes, pictures.len()),
        Some(Disabled::WithPictures),
        "the Arrange group's turns"
    );
    assert_eq!(
        arrange::disabled_for(&project, &shapes, &pictures, Arrange::CentreOnStock),
        None
    );

    // Centre on stock: the joint box's centre at the stock's.
    let count = steps(&harness);
    let centred = arrange::arrange_items(
        &project,
        &shapes,
        &pictures,
        Arrange::CentreOnStock,
        Origin::Centre,
    )
    .expect("centres");
    harness.run(centred.command).expect("runs");
    assert_eq!(steps(&harness), count + 1);
    let stock = &harness.app.project().stock;
    let (cx, cy) = (stock.width_mm / 2.0, stock.height_mm / 2.0);
    let box_now = joint(&harness, &shapes, &pictures);
    assert!(
        near((box_now.min.x + box_now.max.x) / 2.0, cx),
        "{box_now:?}"
    );
    assert!(
        near((box_now.min.y + box_now.max.y) / 2.0, cy),
        "{box_now:?}"
    );

    // Align left: each one's left edge at the joint box's.
    let project = harness.app.project().clone();
    let left = box_now.min.x;
    let aligned = arrange::arrange_items(
        &project,
        &shapes,
        &pictures,
        Arrange::Align {
            side: Align::Left,
            to_stock: false,
        },
        Origin::Centre,
    )
    .expect("aligns");
    harness.run(aligned.command).expect("runs");
    assert!(near(bitmap(&harness, "b1").x_mm, left));
    assert!(near(joint(&harness, &shapes, &[]).min.x, left));
    assert_eq!(
        harness.app.undo_label(),
        Some("Align “square” and “colour”")
    );

    // A locked picture stays, is named, and still counts toward the box:
    // the square, moved off to the right, comes back to it.
    harness
        .run(Command::TransformInstances {
            ids: shapes.clone(),
            delta: dc_geometry::Transform::translate(30.0, 0.0),
        })
        .expect("moves the square");
    harness
        .run(Command::SetBitmapFlags {
            ids: pictures.clone(),
            visible: None,
            locked: Some(true),
        })
        .expect("locks");
    let project = harness.app.project().clone();
    let picture = bitmap(&harness, "b1");
    let left = joint(&harness, &shapes, &pictures).min.x;
    assert!(near(left, picture.x_mm));
    let aligned = arrange::arrange_items(
        &project,
        &shapes,
        &pictures,
        Arrange::Align {
            side: Align::Left,
            to_stock: false,
        },
        Origin::Centre,
    )
    .expect("aligns the unlocked");
    assert_eq!(aligned.locked, ["colour"]);
    harness.run(aligned.command).expect("runs");
    assert_eq!(bitmap(&harness, "b1"), picture, "the locked picture stays");
    assert!(near(joint(&harness, &shapes, &[]).min.x, left));
}
