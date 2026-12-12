// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The mirror: a two-sided project as the machine sees it once the stock
//! is turned over (`docs/specs/phase-7/two-sided.md`, capabilities 156,
//! 157, 160 and 161, safety rule S30;
//! `docs/specs/phase-7/two-sided-design.md`, "Overview" and "Algorithms
//! → The side view and what the mirror changes").
//!
//! [`Turn`] is the one place the two formulas are written, and
//! [`Project::turned`] the one function that applies them to a project.
//! Everything that cuts, draws, simulates or checks the bottom side is
//! given [`Project::on_side`] of the project where it was given the
//! project, and learns nothing else about which face is up (S30).
//!
//! # The frames
//!
//! *Project space* is the top side's: the stock is `[0, W] × [0, H] ×
//! [0, T]`, Y-up, Z from the bed (ADR-0001). The stock is turned over
//! about one of its centre lines and put back on the same rectangle of
//! the table, which is what the alignment holes are for. The *bottom
//! side's frame* is the table's own, as the top's is: `(0, 0, 0)` is the
//! table under the stock's corner, Z 0 is the bed. A point of the stock
//! at `(x, y, z)` in project space is then at
//!
//! | [`Flip`] | [`Turn::point3`] | About |
//! | --- | --- | --- |
//! | left to right | `(W − x, y, T − z)` | the line `x = W/2, z = T/2`, parallel to Y |
//! | front to back | `(x, H − y, T − z)` | the line `y = H/2, z = T/2`, parallel to X |
//!
//! Each is a half turn in space (determinant +1: the part is the same
//! part, not its mirror image), a mirror in plan (determinant −1) and
//! its own inverse, so the one map takes project space to the bottom
//! side's frame and the bottom side's frame back to project space.
//!
//! # What the turn leaves alone
//!
//! - **The stock**: the same `W × H × T` on the same rectangle of the
//!   table, still two-sided.
//! - **Work zero** (capability 157): [`crate::MachineOrigin`] is a place
//!   of the table. Bottom-left is the machine's bottom-left on both
//!   sides, the centre is on both flip lines, and a custom zero is the
//!   same table point. So `origin.xy.point_mm(&stock)` is one point `o`
//!   in both views; the top's programs write a point `p` of project
//!   space as `p − o`, the bottom's as `M(p) − o`. Z zero is the
//!   project's choice on the face that is up: the view's stock top, or
//!   its bed.
//! - **Heights** (clearance, tool change, park), **tools** and
//!   **definitions**. A mirror is carried by an instance's transform, as
//!   the Mirror command's is, never by a definition.
//! - **Both lists of tabs**: a tab is a point of definition space and
//!   follows its instance. A Profile tab's `height_mm` is above the bed
//!   with the tab's own face up, and a model tab is centred on the edge
//!   line, so neither number changes.
//! - **Angles** (a raster's, a Parallel finish's, a Photo V-Carve's):
//!   read in the machine's frame of the side that cuts.
//! - **An Inlay's male board**: other stock, never turned over.
//!
//! # Handedness, with a worked example
//!
//! Stock 100 × 60 × 18 mm. No generator re-derives a rule for the bottom
//! side: it works in the view, a right-handed Y-up project with the
//! spindle turning clockwise seen from above, as always. What a mirror
//! in plan does shows only when the bottom's work is looked at in
//! project space. For slice 26, which checks each generator against
//! this:
//!
//! | | Left to right | Front to back |
//! | --- | --- | --- |
//! | The point (10, 20) on the top face, Z 18 | (90, 20) on the bed, Z 0 | (10, 40) on the bed, Z 0 |
//! | Written with zero at the centre (top: X−40 Y−10) | X40 Y−10 | X−40 Y10 |
//! | Written with zero bottom-left (top: X10 Y20) | X90 Y20 | X10 Y40 |
//! | The stock corner at the machine's bottom-left | the project's (100, 0) | the project's (0, 60) |
//!
//! - **A counter-clockwise outline.** [`Transform::apply_polyline`]
//!   under the mirrored transform keeps the vertex order and negates
//!   every bulge, so the placed polyline runs clockwise in the view;
//!   [`dc_geometry::Contour::new`] makes an outer counter-clockwise
//!   again by reversing it. The generator's outline is counter-clockwise
//!   in the view, which is clockwise in project space. A hole is the
//!   same with the senses swapped. A mirrored instance (the Mirror
//!   command) takes this path today.
//! - **Climb and conventional.** A climb Profile outside a part runs
//!   clockwise round it in the view, the part on the cutter's right, as
//!   on any project. Seen in project space the same cut runs
//!   counter-clockwise, the part on its left. It is still climb: seen
//!   from the top face, the spindle of a cutter that comes from below
//!   turns counter-clockwise.
//! - **G2 and G3.** A clockwise arc of a bottom program (G2) is a
//!   counter-clockwise arc in project space, with its centre and its
//!   ends at their [`Turn::point`]. `dc_job::sides::to_project` swaps
//!   the two when it brings a toolpath back for display, and nothing
//!   else does.
//! - **A raster's angle.** 30° is 30° counter-clockwise from the
//!   machine's +X on either side. In project space those lines lie at
//!   150° (−30°) under either flip: left to right negates the
//!   direction's X, front to back its Y, and as a line both are the
//!   angle negated. A directed pass differs: the first runs towards −X
//!   and +Y of project space, the second towards +X and −Y.
//! - **Left and right of an open path.** A path's first vertex stays
//!   its first, so the path runs between the same two places of the
//!   stock. *Left* is the left of that direction in the view, which is
//!   the right of the path as project space draws it: an operation moved
//!   to the other side keeps its setting and cuts the other side of the
//!   line.
//! - **A tab's place.** A placed tab is a point of definition space, so
//!   it stands at the same place of the stock. Places measured along a
//!   path from its first point as drawn ([`PathPoint::FromStart`], a
//!   fraction, an open path's end) are kept too, the vertex order being
//!   kept. What is laid out *along the direction of travel* on a closed
//!   outline (tabs a request spaces from the start, a lead's side) is
//!   laid out in the view's direction, the opposite way round in
//!   project space.
//! - **Text** drawn on the top reads mirrored on the bottom face: it is
//!   the same outline in the wood, seen from the other face.
//! - **A model** is the same solid turned over
//!   ([`crate::Model::seen_from`]): its underside is up, and its outline
//!   from below is its outline from above, mirrored.

use crate::model::{Bitmap, FeatureInstance, Operation, PathPoint, Project, StartAt, Stock};
use crate::side::{Face, Flip};
use dc_geometry::{Affine3, GeometryError, Point, Point3, Polyline, Transform};
use thiserror::Error;

/// Why a project has no bottom side to look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SideError {
    /// The stock is cut from one side ([`crate::Sides::One`]).
    #[error("the project has one side, so there is no bottom side: set Sides to Two first")]
    OneSided,
    /// The stock's thickness is not set, so where its bottom face is
    /// once turned over is not known.
    #[error("the stock has no thickness, so it cannot be turned over: set the thickness first")]
    NoThickness,
    /// The stock's width, height or thickness is not a finite length
    /// above 0, which validation reports.
    #[error("the stock's size is not a length above 0, so it cannot be turned over")]
    StockSize,
}

/// The half turn that takes project space to the bottom side's frame,
/// and back: it is its own inverse (module docs, "The frames"). The only
/// place the two formulas are written (S30).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    flip: Flip,
    width_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
}

impl Turn {
    /// The turn of `project`'s stock.
    ///
    /// # Errors
    ///
    /// As [`Turn::of_stock`].
    pub fn of(project: &Project) -> Result<Self, SideError> {
        Self::of_stock(&project.stock)
    }

    /// The turn of `stock`.
    ///
    /// # Errors
    ///
    /// [`SideError::OneSided`] for a stock cut from one side,
    /// [`SideError::NoThickness`] while its thickness is unset, and
    /// [`SideError::StockSize`] when a size is not a finite length above
    /// 0.
    pub fn of_stock(stock: &Stock) -> Result<Self, SideError> {
        let flip = stock.sides.flip().ok_or(SideError::OneSided)?;
        let thickness_mm = stock.thickness_mm.ok_or(SideError::NoThickness)?;
        let sizes = [stock.width_mm, stock.height_mm, thickness_mm];
        if !sizes.iter().all(|size| size.is_finite() && *size > 0.0) {
            return Err(SideError::StockSize);
        }
        Ok(Self {
            flip,
            width_mm: stock.width_mm,
            height_mm: stock.height_mm,
            thickness_mm,
        })
    }

    /// How the stock is turned over.
    #[must_use]
    pub const fn flip(&self) -> Flip {
        self.flip
    }

    /// The plan half: where the point `p` of one side's frame is in the
    /// other's, millimetres. Left to right, `(W − x, y)`; front to back,
    /// `(x, H − y)`. The points of the flip line stay where they are.
    #[must_use]
    pub fn point(&self, p: Point) -> Point {
        match self.flip {
            Flip::LeftToRight => Point::new(self.width_mm - p.x, p.y),
            Flip::FrontToBack => Point::new(p.x, self.height_mm - p.y),
        }
    }

    /// The height half: a height `z_mm` above the bed with one face up
    /// is `T − z_mm` above it with the other up, millimetres. The top
    /// face goes to the bed and the bed to the top.
    #[must_use]
    pub fn z_mm(&self, z_mm: f64) -> f64 {
        self.thickness_mm - z_mm
    }

    /// The height half way through the stock, mm above the bed: the
    /// plane the half turn is made about, and so the one height
    /// [`Turn::z_mm`] leaves where it is. It is the same plane of the
    /// stock from either face, which is what the edge line of a model
    /// with an upright wall is held to (`dc_cam::surface`, the band rule
    /// of 2026-12-07).
    #[must_use]
    pub fn mid_z_mm(&self) -> f64 {
        // Exact: `T − T/2` is `T/2` to the bit for any thickness a stock
        // may have.
        self.thickness_mm / 2.0
    }

    /// Where the point `p` of one side's frame is in the other's,
    /// millimetres: [`Turn::point`] in plan and [`Turn::z_mm`] in
    /// height.
    #[must_use]
    pub fn point3(&self, p: Point3) -> Point3 {
        let plan = self.point(Point::new(p.x, p.y));
        Point3::new(plan.x, plan.y, self.z_mm(p.z))
    }

    /// [`Turn::point`] as a transform: a mirror about the flip line,
    /// determinant −1. Left to right it is
    /// [`Transform::mirror_x_about`]`(W/2)`, coefficients `[−1, 0, 0, 1,
    /// W, 0]`; front to back, `[1, 0, 0, −1, 0, H]`. Applied to a
    /// polyline it keeps the vertex order and negates every bulge
    /// ([`Transform::apply_polyline`]).
    #[must_use]
    pub fn plan(&self) -> Transform {
        match self.flip {
            Flip::LeftToRight => Transform::from([-1.0, 0.0, 0.0, 1.0, self.width_mm, 0.0]),
            Flip::FrontToBack => Transform::from([1.0, 0.0, 0.0, -1.0, 0.0, self.height_mm]),
        }
    }

    /// [`Turn::point3`] as a map of space: a half turn about the flip
    /// line at half the thickness, determinant +1, so a mesh mapped by
    /// it keeps its winding.
    #[must_use]
    pub fn affine3(&self) -> Affine3 {
        let (x, y) = match self.flip {
            Flip::LeftToRight => ([-1.0, 0.0, 0.0, self.width_mm], [0.0, 1.0, 0.0, 0.0]),
            Flip::FrontToBack => ([1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, self.height_mm]),
        };
        Affine3::from_rows([x, y, [0.0, 0.0, -1.0, self.thickness_mm]])
    }

    /// A path of one side's frame in the other's, millimetres: every
    /// vertex at its [`Turn::point`], in the same order, every bulge
    /// negated, so a counter-clockwise arc becomes a clockwise one about
    /// the mirrored centre.
    ///
    /// # Errors
    ///
    /// As [`Transform::apply_polyline`]: the result reaches past
    /// [`dc_geometry::MAX_COORDINATE_MM`] or is not finite.
    pub fn polyline(&self, path: &Polyline) -> Result<Polyline, GeometryError> {
        self.plan().apply_polyline(path)
    }

    /// `instance` as the other side's frame has it: its transform
    /// followed by the plan mirror, and its heights, top and bottom,
    /// each the other's turned.
    fn instance(&self, instance: &mut FeatureInstance) {
        instance.transform = instance.transform.then(self.plan());
        let (top, bottom) = (instance.z_top_mm, instance.z_bottom_mm);
        instance.z_top_mm = bottom.map(|z_mm| self.z_mm(z_mm));
        instance.z_bottom_mm = top.map(|z_mm| self.z_mm(z_mm));
    }

    /// `bitmap`'s footprint as the other side's frame has it: the
    /// mirrored rectangle, named by its bottom-left corner as every
    /// footprint is. The pixels are not mirrored: a Photo V-Carve is
    /// refused on the bottom side (`photo_on_bottom_side`).
    fn bitmap(&self, bitmap: &mut Bitmap) {
        // The mirror of the footprint's opposite corner is the mirrored
        // footprint's bottom-left on the mirrored axis.
        let far = Point::new(
            bitmap.x_mm + bitmap.width_mm,
            bitmap.y_mm + bitmap.height_mm,
        );
        let turned = self.point(far);
        match self.flip {
            Flip::LeftToRight => bitmap.x_mm = turned.x,
            Flip::FrontToBack => bitmap.y_mm = turned.y,
        }
    }

    /// `op` as the other side has it: on the other face, and the project
    /// points it holds at their [`Turn::point`], so each names the same
    /// place of the stock. Every kind is listed, so that a new kind is
    /// looked at for points here before it compiles.
    fn operation(&self, op: Operation) -> Operation {
        let face = op.face().other();
        let turned = match op {
            Operation::Profile(mut profile) => {
                if let StartAt::Near { x_mm, y_mm } = profile.start {
                    let at = self.point(Point::new(x_mm, y_mm));
                    profile.start = StartAt::Near {
                        x_mm: at.x,
                        y_mm: at.y,
                    };
                }
                Operation::Profile(profile)
            }
            Operation::Engrave(mut engrave) => {
                engrave.enter = self.path_point(engrave.enter);
                engrave.leave = self.path_point(engrave.leave);
                Operation::Engrave(engrave)
            }
            // No point of project space in these: targets are instances,
            // a picture is a bitmap, and an angle is the machine's.
            op @ (Operation::Pocket(_)
            | Operation::Drill(_)
            | Operation::Bore(_)
            | Operation::VCarve(_)
            | Operation::Inlay(_)
            | Operation::PhotoVCarve(_)
            | Operation::SurfaceRough(_)
            | Operation::SurfaceFinish(_)) => op,
        };
        turned.with_face(face)
    }

    /// `at` with a project point at its [`Turn::point`]; a place along
    /// the path is measured from the path's first point as drawn, which
    /// the turn keeps first.
    fn path_point(&self, at: PathPoint) -> PathPoint {
        match at {
            PathPoint::Near { x_mm, y_mm } => {
                let turned = self.point(Point::new(x_mm, y_mm));
                PathPoint::Near {
                    x_mm: turned.x,
                    y_mm: turned.y,
                }
            }
            PathPoint::Auto
            | PathPoint::Fraction { .. }
            | PathPoint::FromStart { .. }
            | PathPoint::FromEnd { .. } => at,
        }
    }
}

impl Project {
    /// The project turned over: everything placed on the stock where
    /// [`Turn`] puts it, and every operation's and Profile tab's face
    /// swapped, so what was the bottom side is the top side of the
    /// result. Applied twice it is the project again: exactly, but for
    /// the numbers that go through `W − (W − x)`, which come back within
    /// a few units in the last place (under 10⁻¹¹ mm on any stock a
    /// project may hold).
    ///
    /// What is turned, and nothing else (module docs, "What the turn
    /// leaves alone"):
    ///
    /// - each instance's `transform` becomes `transform.then(turn.plan())`,
    ///   so every outline, tab and model tab it carries is at its mirror
    ///   image, and its `z_top_mm` and `z_bottom_mm` become `T −
    ///   z_bottom_mm` and `T − z_top_mm`;
    /// - every model's [`crate::Model::seen_from`] flips, so its mesh
    ///   stands the other way up: with the instance's mirror that is the
    ///   same solid, turned over;
    /// - a bitmap's footprint is the mirrored rectangle;
    /// - a project point inside an operation ([`StartAt::Near`],
    ///   [`PathPoint::Near`]) is at its [`Turn::point`];
    /// - each operation's and each Profile tab's `face` is the other.
    ///
    /// # Errors
    ///
    /// As [`Turn::of`]: the project has one side, no thickness, or a
    /// stock that has no size.
    pub fn turned(&self) -> Result<Project, SideError> {
        let turn = Turn::of(self)?;
        let mut turned = self.clone();
        for instance in &mut turned.instances {
            turn.instance(instance);
        }
        for model in &mut turned.models {
            model.seen_from = model.seen_from.other();
        }
        for bitmap in &mut turned.bitmaps {
            turn.bitmap(bitmap);
        }
        turned.operations = turned
            .operations
            .into_iter()
            .map(|op| turn.operation(op))
            .collect();
        for tab in &mut turned.tabs {
            tab.face = tab.face.other();
        }
        Ok(turned)
    }

    /// The project as the machine sees it with `face` up (S30): for the
    /// top the project itself, for the bottom [`Project::turned`], and
    /// in either only the operations and Profile tabs of that face, each
    /// of them on the view's top. So a view is an ordinary project whose
    /// every operation is cut from above, and an operation of the other
    /// face is never read by one of this face (a Pocket's cleared floor,
    /// a rest pass, a finish's rough). Model tabs belong to no face and
    /// are in both views. The stock keeps its sides, which the edge line
    /// reads. A view is never saved.
    ///
    /// A model tab on a drawn shape (twins-and-through capabilities 232
    /// and 233) is also in each view as a Profile tab of the view's top
    /// side ([`crate::ModelTab::as_placed`]), its top the tab's top face
    /// as that side sees it: so every Profile of either side rises over
    /// it, and every reader of a side (generation, the safety pass, the
    /// never-loose check, the preview and the simulation) holds it, from
    /// this one place. Not while the thickness is unset, when nothing is
    /// cut.
    ///
    /// A project with one side is its own top view, unchanged.
    ///
    /// # Errors
    ///
    /// For the bottom, as [`Project::turned`]. The top never fails.
    pub fn on_side(&self, face: Face) -> Result<Project, SideError> {
        let mut view = match face {
            Face::Top => self.clone(),
            Face::Bottom => self.turned()?,
        };
        // `turned` has made the bottom's operations the top's.
        view.operations.retain(|op| op.face() == Face::Top);
        view.tabs.retain(|tab| tab.face == Face::Top);
        if let (true, Some(thickness_mm)) = (self.stock.sides.is_two(), self.stock.thickness_mm) {
            let drawn: Vec<_> = self
                .model_tabs
                .iter()
                .filter(|tab| self.is_drawn_shape(&tab.instance))
                .map(|tab| tab.as_placed(thickness_mm))
                .collect();
            view.tabs.extend(drawn);
        }
        Ok(view)
    }
}
