<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Surface programs

The programs of acceptance 190 (`docs/specs/phase-7/functional.md`): the
relief, the relief raised to stand 2 mm above its stock and sunk to reach
2 mm below it, and the lake bed, each with a Surface Rough and a Parallel
Surface Finish, as each of the six bundled post-processors writes them
with the project's own split. `<project>-<post>-<n>.<ext>` is the `n`th
program.

`crates/dc-job/tests/surface_programs.rs` builds the four projects and
holds every program to its file here byte for byte. Do not edit these by
hand. After a change that is meant to change them, write them again and
say why in the commit:

```sh
DC_BLESS=1 cargo test -p dc-job --test surface_programs
```

Nothing here has been cut on a machine.
