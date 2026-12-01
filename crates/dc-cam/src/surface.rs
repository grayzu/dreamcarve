// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The two surface operations' generators (`docs/specs/phase-7/design.md`,
//! "Data model → dc-cam"). Format 33 (slice 2) gave the project the
//! operations; their generators are not built yet, and until they are
//! each call fails with [`CamError::SurfaceNotBuilt`], so that no program
//! is ever written for an operation nothing has generated. Slice 10
//! replaces [`generate_surface_rough`]'s body and slice 11
//! [`generate_surface_finish`]'s; slice 8 builds the surface they share
//! here.

use crate::{CamError, Toolpath, Warning};
use dc_project::{Project, SurfaceFinishOp, SurfaceRoughOp};

/// The toolpath of Surface Rough `op` on `project`.
///
/// Not built yet (slice 10): always [`CamError::SurfaceNotBuilt`].
pub fn generate_surface_rough(
    _project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    Err(CamError::SurfaceNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        kind: "Surface Rough",
    })
}

/// The toolpath of Surface Finish `op` on `project`.
///
/// Not built yet (slice 11): always [`CamError::SurfaceNotBuilt`].
pub fn generate_surface_finish(
    _project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    Err(CamError::SurfaceNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        kind: "Surface Finish",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_project::test_support::{relief_project, sample_surface_finish, sample_surface_rough};

    /// Until slices 10 and 11, generating either surface operation is an
    /// error that names the operation: a project that holds one loads,
    /// saves and validates, and nothing is cut for it.
    #[test]
    fn a_surface_operation_is_not_generated_yet() {
        let project = relief_project();
        let rough = generate_surface_rough(&project, &sample_surface_rough()).unwrap_err();
        assert_eq!(
            rough.to_string(),
            "operation `Rough` (`o2`) is a Surface Rough, which this build of DreamCarve cannot cut yet; nothing is exported while it is enabled"
        );
        let finish = generate_surface_finish(&project, &sample_surface_finish()).unwrap_err();
        assert!(
            matches!(&finish, CamError::SurfaceNotBuilt { op, kind: "Surface Finish", .. } if op.as_str() == "o3"),
            "{finish:?}"
        );
    }
}
