// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/store/helpers/referenceTransforms.ts
//   src/store/helpers/instanceTransforms.ts
//   src/store/helpers/copyFeatures.ts

//! **Arrange ▸ Mirror…** (functional spec, phase 5, capability 98c;
//! added 2026-11-29, after the maintainer's request): the selected
//! shapes mirrored about a line, as new linked copies or in place.
//!
//! A mirror is a placement, as upstream's `mirrorFeatureFromReference`
//! makes it: one reflection composed after each instance's transform,
//! the definition untouched. Its determinant is −1, so
//! [`dc_geometry::Transform::apply_polyline`] negates every bulge (an
//! arc stays an arc, turned the other way), a shape that keeps its sizes
//! stays one, and a linked copy stays linked. The tool that takes the
//! line is `tool::mirror`.
//!
//! Where it leaves PureCutCNC: the line's matrix (`mirrorDelta`) is
//! re-derived for Y-up, its angle anticlockwise from +X; locked shapes
//! are left out and named, as the Arrange flips leave them, where
//! upstream refuses the whole mirror; and the command is the copies'
//! or the placements' that exist already, under the verb *Mirror*.

use dc_geometry::{Point, Transform};
use dc_project::{InstanceId, Project};

use crate::arrange::{self, Arranged, Disabled};
use crate::command::{Command, CopyLink, Placing, find_instance, selection_bounds};
use crate::origin::Origin;
use crate::strings::{StrKey, Strings};

/// Two points nearer than this, mm, give no line.
const NO_LINE_MM: f64 = 1e-9;

/// A line to mirror about: two distinct, finite points, mm, Y-up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    from: Point,
    to: Point,
}

impl Line {
    /// The line through `from` and `to`; `None` when they are one point
    /// or either is not finite.
    #[must_use]
    pub fn new(from: Point, to: Point) -> Option<Self> {
        let finite = [from.x, from.y, to.x, to.y].iter().all(|c| c.is_finite());
        (finite && from.distance_to(to) > NO_LINE_MM).then_some(Self { from, to })
    }

    /// The line through `point` at `angle_deg`, anticlockwise from +X; a
    /// multiple of 90° is an exact axis. `None` when either is not
    /// finite.
    #[must_use]
    pub fn through(point: Point, angle_deg: f64) -> Option<Self> {
        if !angle_deg.is_finite() {
            return None;
        }
        let turned = angle_deg.rem_euclid(360.0);
        let (dx, dy) = match turned {
            0.0 => (1.0, 0.0),
            90.0 => (0.0, 1.0),
            180.0 => (-1.0, 0.0),
            270.0 => (0.0, -1.0),
            _ => {
                let rad = turned.to_radians();
                (rad.cos(), rad.sin())
            }
        };
        Self::new(point, Point::new(point.x + dx, point.y + dy))
    }

    /// Its first point, mm.
    #[must_use]
    pub const fn from_mm(self) -> Point {
        self.from
    }

    /// Its second point, mm.
    #[must_use]
    pub const fn to_mm(self) -> Point {
        self.to
    }

    /// Its direction from the first point to the second, degrees
    /// anticlockwise from +X, 0 up to 360.
    #[must_use]
    pub fn angle_deg(self) -> f64 {
        let turned = (self.to.y - self.from.y)
            .atan2(self.to.x - self.from.x)
            .to_degrees()
            .rem_euclid(360.0);
        // A hair under zero folds to 360, which is 0.
        if turned >= 360.0 { 0.0 } else { turned }
    }

    /// The unit vector along it.
    fn unit(self) -> (f64, f64) {
        let (dx, dy) = (self.to.x - self.from.x, self.to.y - self.from.y);
        let length = dx.hypot(dy);
        (dx / length, dy / length)
    }

    /// `point` reflected across the line: its foot on the line, then as
    /// far again (`mirrorPoint`).
    #[must_use]
    pub fn reflect(self, point: Point) -> Point {
        let (ux, uy) = self.unit();
        let (lx, ly) = (point.x - self.from.x, point.y - self.from.y);
        let along = lx * ux + ly * uy;
        Point::new(
            self.from.x + 2.0 * along * ux - lx,
            self.from.y + 2.0 * along * uy - ly,
        )
    }

    /// The reflection as a transform (`mirrorDelta`): about a line along
    /// the unit `(ux, uy)` at θ from +X its linear part is
    /// `[[cos 2θ, sin 2θ], [sin 2θ, −cos 2θ]]`, and the move keeps the
    /// line's points where they are.
    #[must_use]
    pub fn reflection(self) -> Transform {
        let (ux, uy) = self.unit();
        let cos2 = ux * ux - uy * uy;
        let sin2 = 2.0 * ux * uy;
        let p = self.from;
        Transform::from([
            cos2,
            sin2,
            sin2,
            -cos2,
            p.x - cos2 * p.x - sin2 * p.y,
            p.y - sin2 * p.x + cos2 * p.y,
        ])
    }
}

/// The tool bar's lines that take one click: through the selection's
/// origin point ([`crate::origin`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    /// Upright, along Y: the selection mirrored left to right.
    Vertical,
    /// Level, along X: the selection mirrored top to bottom.
    Horizontal,
}

impl Quick {
    /// Its name, the tool bar's button.
    #[must_use]
    pub const fn name(self) -> StrKey {
        match self {
            Self::Vertical => StrKey::MirrorVertical,
            Self::Horizontal => StrKey::MirrorHorizontal,
        }
    }

    /// What it does, the button's tooltip.
    #[must_use]
    pub const fn help(self) -> StrKey {
        match self {
            Self::Vertical => StrKey::MirrorVerticalHelp,
            Self::Horizontal => StrKey::MirrorHorizontalHelp,
        }
    }
}

/// The unlocked ones of `ids`, and the names of the locked, in
/// selection order.
fn unlocked(project: &Project, ids: &[InstanceId]) -> (Vec<InstanceId>, Vec<String>) {
    let mut free = Vec::new();
    let mut locked = Vec::new();
    for id in ids {
        match find_instance(project, id) {
            Ok(i) if i.locked => locked.push(i.name.clone()),
            _ => free.push(id.clone()),
        }
    }
    (free, locked)
}

/// The line `quick` is for `ids`: through `origin`'s point of the box
/// round the unlocked ones, which the flips turn about. `None` when no
/// unlocked one has a box.
#[must_use]
pub fn quick_line(
    project: &Project,
    ids: &[InstanceId],
    origin: Origin,
    quick: Quick,
) -> Option<Line> {
    let (free, _) = unlocked(project, ids);
    let bounds = selection_bounds(project, &free).ok()?;
    let at = origin.point(bounds);
    let along = match quick {
        Quick::Vertical => Point::new(at.x, at.y + 1.0),
        Quick::Horizontal => Point::new(at.x + 1.0, at.y),
    };
    Line::new(at, along)
}

/// The command that mirrors the shapes `ids` about `line`, with
/// `pictures` pictures selected beside them: new copies of the unlocked
/// ones when `keep_original`, linked as `link` says, named and filed as
/// copies are
/// (`buildMirroredCopies`), else the shapes themselves. One step either
/// way, *Mirror “name”*. The locked are left alone and named in
/// [`Arranged::locked`].
///
/// # Errors
///
/// The flips' [`Disabled`]: nothing selected, every one locked, or
/// pictures, which do not mirror.
pub fn mirror(
    project: &Project,
    ids: &[InstanceId],
    pictures: usize,
    line: Line,
    keep_original: bool,
    link: CopyLink,
) -> Result<Arranged, Disabled> {
    if let Some(why) = arrange::disabled(project, ids, pictures) {
        return Err(why);
    }
    let (free, locked) = unlocked(project, ids);
    let reflection = line.reflection();
    let step = if keep_original {
        Command::CopyInstances {
            ids: free.clone(),
            placements: vec![reflection],
            group: None,
            link,
        }
    } else {
        Command::PlaceInstances {
            moves: free.iter().map(|id| (id.clone(), reflection)).collect(),
            what: Placing::Align,
        }
    };
    Ok(Arranged {
        command: Command::Together {
            verb: StrKey::CommandLabelMirror,
            instances: free,
            bitmaps: Vec::new(),
            steps: vec![step],
        },
        locked,
    })
}

/// The status bar's line naming the locked shapes that were not
/// mirrored; `None` when none was.
#[must_use]
pub fn locked_message(strings: &Strings, locked: &[String]) -> Option<String> {
    match locked {
        [] => None,
        [one] => Some(strings.fmt(StrKey::MirrorLockedOne, &[("name", one)])),
        many => Some(strings.fmt(
            StrKey::MirrorLockedMany,
            &[
                ("count", &many.len().to_string()),
                ("names", &many.join(", ")),
            ],
        )),
    }
}
