// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What linked copies share (phase 6 functional spec, capability 127a;
//! design, "Copies"): a change to one linked copy's top and bottom, its
//! construction mark, the operations that cut it or its tabs is made to
//! every copy, in the same step.

use dc_project::Project;

/// Makes `after`, what a command made of `before`, share among linked
/// copies what changed on one of them.
pub(crate) fn share(_before: &Project, _after: &mut Project) {}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_geometry::Transform;
    use dc_project::InstanceId;
    use dc_project::test_support::sample_project;

    /// The sample's rectangle and a linked copy of it.
    fn two_linked() -> Project {
        let mut project = sample_project();
        let mut copy = project.instances[0].clone();
        copy.id = InstanceId::new("i2");
        copy.transform = Transform::translate(70.0, 10.0);
        project.instances.push(copy);
        project
    }

    /// Capability 127a: a top and a bottom set on one linked copy are set
    /// on every copy; set on every copy alike, each keeps its own.
    #[test]
    fn a_depth_set_on_one_linked_copy_is_set_on_every_copy() {
        let before = two_linked();
        let mut after = before.clone();
        after.instances[1].z_top_mm = Some(4.0);
        after.instances[1].z_bottom_mm = Some(1.0);
        share(&before, &mut after);
        for instance in &after.instances {
            assert_eq!(
                (instance.z_top_mm, instance.z_bottom_mm),
                (Some(4.0), Some(1.0)),
                "{}",
                instance.id
            );
        }
    }

    /// Capability 127a: copies whose depths already differ are left so
    /// by a change of anything else.
    #[test]
    fn differing_depths_stay_until_one_is_changed() {
        let mut before = two_linked();
        before.instances[1].z_top_mm = Some(5.0);
        let mut after = before.clone();
        after.instances[0].name = "renamed".to_owned();
        share(&before, &mut after);
        assert_eq!(after.instances[0].z_top_mm, Some(6.0));
        assert_eq!(after.instances[1].z_top_mm, Some(5.0));
    }
}
