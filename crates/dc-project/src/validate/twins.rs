// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins in a file that does not agree (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 194 and 199; design addendum, "Validation"): a link that
//! is broken (`twin_broken`, one case per sentence of 199), a twin of a
//! refused kind (`twin_kind_refused`), and twins whose shared settings
//! differ (`twin_differs`). Each stands on the operation's `twin`; a
//! project is read as written, and nothing is re-synced.

use super::{Problem, TwinBreak, Validator};
use crate::model::{Operation, Project};
use crate::twin::{first_difference, may_have_twin};

impl Validator {
    /// The twin Problems of `p`, in the operations' order.
    pub(super) fn twins(&mut self, p: &Project) {
        let by_id = |id: &crate::ids::OperationId| p.operations.iter().find(|o| o.id() == id);
        for op in &p.operations {
            let Some(names) = op.twin() else {
                continue;
            };
            let operation = op.id().clone();
            let name = op.name().to_owned();
            let push = |v: &mut Self, why: TwinBreak| {
                v.problems.push(Problem::TwinBroken {
                    operation: operation.clone(),
                    name: name.clone(),
                    why,
                });
            };
            if may_have_twin(op).is_err() {
                self.problems.push(Problem::TwinKindRefused {
                    operation: operation.clone(),
                    name: name.clone(),
                    kind: crate::twin::kind_words(op),
                });
                continue;
            }
            if !p.stock.sides.is_two() {
                push(self, TwinBreak::OneSided);
                continue;
            }
            let Some(twin) = by_id(names) else {
                push(
                    self,
                    TwinBreak::NoSuchOperation {
                        names: names.clone(),
                    },
                );
                continue;
            };
            // Named by another operation too: an operation has one twin.
            let also: Vec<&Operation> = p
                .operations
                .iter()
                .filter(|o| o.id() != op.id() && o.twin() == Some(names))
                .collect();
            if let Some(other) = also.first() {
                push(
                    self,
                    TwinBreak::NamedByTwo {
                        other: other.name().to_owned(),
                        twin: twin.name().to_owned(),
                        twin_side: twin.face().as_str(),
                    },
                );
                continue;
            }
            if twin.twin() != Some(op.id()) {
                let back = twin.twin().map(|id| {
                    by_id(id).map_or_else(|| id.as_str().to_owned(), |o| o.name().to_owned())
                });
                push(
                    self,
                    TwinBreak::NotNamedBack {
                        twin: twin.name().to_owned(),
                        twin_side: twin.face().as_str(),
                        names: back,
                    },
                );
                continue;
            }
            if twin.face() == op.face() {
                push(
                    self,
                    TwinBreak::SameSide {
                        twin: twin.name().to_owned(),
                        side: op.face().as_str(),
                    },
                );
                continue;
            }
            if twin.kind() != op.kind() {
                push(
                    self,
                    TwinBreak::DifferentKinds {
                        twin: twin.name().to_owned(),
                        kind: crate::twin::kind_words(op),
                        twin_kind: crate::twin::kind_words(twin),
                    },
                );
                continue;
            }
            // Once a pair: the top one says where they differ.
            if op.face() == crate::side::Face::Top
                && let Some(setting) = first_difference(p, op, twin)
            {
                self.problems.push(Problem::TwinDiffers {
                    operation: operation.clone(),
                    name: name.clone(),
                    twin: twin.name().to_owned(),
                    setting,
                });
            }
        }
    }
}
