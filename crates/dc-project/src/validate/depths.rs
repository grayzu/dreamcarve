// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A depth read against the stock (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 195 and 198, S32; design addendum, "Validation"): a plain
//! depth past the stock or just short of the far face, a Leave of all of
//! it, To the middle through the stock or with one side, and a choice
//! where none is taken. Each stands
//! on the operation's `depth_mm`. With the thickness unset only the
//! choices' own refusals are said: `stock_thickness_unset` is the error.

use super::{Problem, Validator};
use crate::depth::{Depth, SHORT_OF_THROUGH_MM};
use crate::model::{Operation, Project};
use dc_geometry::EPS_MM;

impl Validator {
    /// The depth Problems of `op` in `p`.
    pub(super) fn depth_from_stock(&mut self, p: &Project, op: &Operation) {
        let set = match op {
            Operation::Profile(o) => o.depth,
            Operation::Pocket(o) => o.depth,
            Operation::Drill(o) => o.depth,
            Operation::Bore(o) => o.depth,
            Operation::Engrave(o) => o.depth,
            _ => return,
        };
        let Some(depth) = set else {
            return;
        };
        let operation = op.id().clone();
        let name = op.name().to_owned();
        let countersink = matches!(op, Operation::Drill(d) if d.cycle.is_countersink());
        if countersink {
            if let Some(choice) = choice_words(depth) {
                self.problems.push(Problem::DepthChoiceRefused {
                    operation,
                    name,
                    choice,
                    why: "a countersink's depth follows its tool",
                });
            }
            return;
        }
        if matches!(op, Operation::Engrave(_)) && depth == Depth::Middle {
            self.problems.push(Problem::DepthChoiceRefused {
                operation,
                name,
                choice: "To the middle",
                why: "To the middle is for a Profile, a Pocket, a Bore or a Drill",
            });
            return;
        }
        let two_sided = p.stock.sides.is_two();
        if depth == Depth::Middle && !two_sided {
            self.problems
                .push(Problem::DepthMiddleOneSided { operation, name });
            return;
        }
        let Some(thickness_mm) = p.stock.thickness_mm.filter(|t| t.is_finite() && *t > 0.0) else {
            return;
        };
        let allowance_mm = op.through_cut_allowance_mm();
        if !allowance_mm.is_finite() {
            return;
        }
        match depth {
            Depth::Mm(depth_mm) => {
                if depth_mm.is_finite() && depth_mm > thickness_mm + allowance_mm + EPS_MM {
                    self.problems.push(Problem::DepthPastStock {
                        operation,
                        name,
                        depth_mm,
                        thickness_mm,
                        allowance_mm,
                    });
                } else if depth_mm.is_finite()
                    && depth_mm > thickness_mm - SHORT_OF_THROUGH_MM
                    && depth_mm < thickness_mm - EPS_MM
                {
                    self.problems.push(Problem::DepthShortOfThrough {
                        operation,
                        name,
                        depth_mm,
                        thickness_mm,
                        leaves_mm: thickness_mm - depth_mm,
                    });
                }
            }
            Depth::Leave { leave_mm } => {
                if leave_mm.is_finite() && leave_mm >= thickness_mm - EPS_MM {
                    self.problems.push(Problem::DepthLeavePastStock {
                        operation,
                        name,
                        leave_mm,
                        thickness_mm,
                    });
                } else if leave_mm.is_finite() && leave_mm < 0.0 {
                    self.out_of_range(
                        format!("operations[{}].depth_mm.leave_mm", op.id()),
                        leave_mm,
                        "a value of 0 or more and less than the stock's thickness",
                    );
                }
            }
            Depth::Middle => {
                let half_mm = thickness_mm / 2.0;
                if allowance_mm >= half_mm - EPS_MM {
                    self.problems.push(Problem::DepthMiddleThrough {
                        operation,
                        name,
                        allowance_mm,
                        thickness_mm,
                        half_mm,
                    });
                }
            }
            Depth::Through => {}
        }
    }
}

/// A choice from the stock in words; `None` for a number.
const fn choice_words(depth: Depth) -> Option<&'static str> {
    match depth {
        Depth::Mm(_) => None,
        Depth::Through => Some("Through"),
        Depth::Leave { .. } => Some("Leave"),
        Depth::Middle => Some("To the middle"),
    }
}
