// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A cut's final depth as the user chose it, and the one function that
//! turns it into millimetres (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 195–198, S32; `twins-and-through-design.md`, "The
//! resolver"). No upstream: PureCutCNC measures a feature's bottom up
//! from the stock bottom (`createCamPlan.ts`, `featureDepth`), which is
//! [`Depth::Leave`] here.
//!
//! The depth of a Profile, Pocket, Drill, Bore or Engrave is a number,
//! **Through**, **Leave** *n* or **To the middle**. The last three follow
//! the stock's thickness: they are resolved from it when they are read,
//! by [`resolve_depth_mm`], and nothing stores what it returns.
//!
//! In the file the key stays `depth_mm`: a number (or a length with its
//! unit), `"through"`, `"middle"`, or `{ "leave_mm": 0.5 }`, whose value
//! takes a unit too (format 34).

use crate::model::{Stock, through_cut_depth_mm};
use crate::units_input;
use dc_geometry::EPS_MM;
use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use std::fmt;

/// A plain depth that leaves less than this above the far face is the
/// warning `depth_short_of_through` (twins-and-through capability 198:
/// "less than 1 mm (0.04 in)"): validation raises it and the depth field
/// offers its fixes.
pub const SHORT_OF_THROUGH_MM: f64 = 1.0;

/// A cut's final depth, as chosen (capability 195).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Depth {
    /// Below the face cut from, millimetres. A depth that reaches the
    /// far face is a through cut ([`through_cut_depth_mm`]).
    Mm(f64),
    /// The stock's thickness, so the cut goes on to the through-cut
    /// allowance below the far face.
    Through,
    /// Stops `leave_mm` above the far face: a skin of that much.
    Leave {
        /// The skin left above the far face, millimetres.
        leave_mm: f64,
    },
    /// In a two-sided project, half the thickness and past it by the
    /// through-cut allowance, so an operation and its twin meet.
    Middle,
}

/// Why a depth has no value in millimetres ([`resolve_depth_mm`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unresolved {
    /// The depth is not set.
    Unset,
    /// Through, Leave or To the middle with the stock's thickness unset.
    NoThickness,
    /// To the middle in a project cut from one side.
    MiddleOneSided,
}

impl Depth {
    /// The number, for a plain depth; `None` for a choice that follows
    /// the stock.
    #[must_use]
    pub const fn mm(self) -> Option<f64> {
        match self {
            Self::Mm(depth_mm) => Some(depth_mm),
            Self::Through | Self::Leave { .. } | Self::Middle => None,
        }
    }

    /// True for Through, Leave and To the middle: a depth that follows
    /// the thickness.
    #[must_use]
    pub const fn follows_stock(self) -> bool {
        !matches!(self, Self::Mm(_))
    }

    /// Every number the depth holds, for the finite-number checks.
    #[must_use]
    pub const fn number(self) -> Option<f64> {
        match self {
            Self::Mm(value_mm) | Self::Leave { leave_mm: value_mm } => Some(value_mm),
            Self::Through | Self::Middle => None,
        }
    }
}

impl From<f64> for Depth {
    fn from(depth_mm: f64) -> Self {
        Self::Mm(depth_mm)
    }
}

/// The depth `depth` cuts to, millimetres below the face cut from, in
/// stock `thickness_mm` thick (`None` while unset), of a project cut from
/// two sides when `two_sided`, with the operation's through-cut allowance
/// `allowance_mm` (S32):
///
/// | Depth | Resolves to |
/// | --- | --- |
/// | `Mm(d)` | [`through_cut_depth_mm`]`(d, T, a)`; `d` while `T` is unset |
/// | `Through` | `T + a` |
/// | `Leave { n }` | `T − n`; Leave 0 is Through |
/// | `Middle` | `T / 2 + a`, two-sided only |
///
/// Nothing is clamped: a Leave of the thickness or more resolves to 0
/// or less, and a plain depth past `T + a` stays itself, which
/// validation, generation and the safety pass each refuse.
///
/// # Errors
///
/// [`Unresolved`]: unset; no thickness for a choice that needs it; To
/// the middle with one side.
pub fn resolve_depth_mm(
    depth: Option<Depth>,
    thickness_mm: Option<f64>,
    two_sided: bool,
    allowance_mm: f64,
) -> Result<f64, Unresolved> {
    let depth = depth.ok_or(Unresolved::Unset)?;
    if let Depth::Mm(depth_mm) = depth {
        return Ok(thickness_mm.map_or(depth_mm, |t_mm| {
            through_cut_depth_mm(depth_mm, t_mm, allowance_mm)
        }));
    }
    let t_mm = thickness_mm.ok_or(Unresolved::NoThickness)?;
    Ok(match depth {
        Depth::Mm(_) | Depth::Through => t_mm + allowance_mm,
        // Leave 0 is Through: a skin of nothing.
        Depth::Leave { leave_mm } if leave_mm.abs() <= EPS_MM => t_mm + allowance_mm,
        Depth::Leave { leave_mm } => t_mm - leave_mm,
        Depth::Middle if two_sided => t_mm / 2.0 + allowance_mm,
        Depth::Middle => return Err(Unresolved::MiddleOneSided),
    })
}

impl Stock {
    /// [`resolve_depth_mm`] in this stock: its thickness and its sides.
    ///
    /// # Errors
    ///
    /// As [`resolve_depth_mm`].
    pub fn resolve_depth_mm(
        &self,
        depth: Option<Depth>,
        allowance_mm: f64,
    ) -> Result<f64, Unresolved> {
        resolve_depth_mm(depth, self.thickness_mm, self.sides.is_two(), allowance_mm)
    }
}

impl Serialize for Depth {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Mm(depth_mm) => serializer.serialize_f64(*depth_mm),
            Self::Through => serializer.serialize_str(THROUGH),
            Self::Middle => serializer.serialize_str(MIDDLE),
            Self::Leave { leave_mm } => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(LEAVE_MM, leave_mm)?;
                map.end()
            }
        }
    }
}

/// The word for [`Depth::Through`] in the file.
const THROUGH: &str = "through";
/// The word for [`Depth::Middle`] in the file.
const MIDDLE: &str = "middle";
/// The one key of [`Depth::Leave`] in the file.
const LEAVE_MM: &str = "leave_mm";

impl<'de> Deserialize<'de> for Depth {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DepthVisitor)
    }
}

/// Reads an optional depth: `null` is `None`. The field stays required,
/// as every depth field is.
///
/// # Errors
///
/// A value that is not a number, a length with its unit, `"through"`,
/// `"middle"` or `{ "leave_mm": … }`.
pub fn opt_depth<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Depth>, D::Error> {
    Option::<Depth>::deserialize(deserializer)
}

/// Reads a number as a depth in millimetres, a string as a length with
/// its unit or one of the two words, and a map as a Leave.
struct DepthVisitor;

impl<'de> Visitor<'de> for DepthVisitor {
    type Value = Depth;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a depth: a number, a length with its unit such as \"12.7 mm\", \"through\", \"middle\", or { \"leave_mm\": 0.5 }",
        )
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Depth, E> {
        Ok(Depth::Mm(v))
    }

    #[allow(
        clippy::cast_precision_loss,
        reason = "as serde reads an integer into an f64 field"
    )]
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Depth, E> {
        Ok(Depth::Mm(v as f64))
    }

    #[allow(
        clippy::cast_precision_loss,
        reason = "as serde reads an integer into an f64 field"
    )]
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Depth, E> {
        Ok(Depth::Mm(v as f64))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Depth, E> {
        match v {
            THROUGH => Ok(Depth::Through),
            MIDDLE => Ok(Depth::Middle),
            text => units_input::length_mm(text)
                .map(Depth::Mm)
                .map_err(|why| E::custom(format!("{why}; or \"through\" or \"middle\""))),
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Depth, A::Error> {
        let mut leave_mm = None;
        while let Some(key) = map.next_key::<String>()? {
            if key != LEAVE_MM {
                return Err(de::Error::unknown_field(&key, &[LEAVE_MM]));
            }
            if leave_mm.is_some() {
                return Err(de::Error::duplicate_field(LEAVE_MM));
            }
            leave_mm = Some(map.next_value::<LeaveMm>()?.0);
        }
        let leave_mm = leave_mm.ok_or_else(|| de::Error::missing_field(LEAVE_MM))?;
        Ok(Depth::Leave { leave_mm })
    }
}

/// A Leave's length, read as every `*_mm` field is.
struct LeaveMm(f64);

impl<'de> Deserialize<'de> for LeaveMm {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        units_input::mm(deserializer).map(Self)
    }
}

#[cfg(test)]
mod tests;
