<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# The two-sided spoon's programs

The test part of sub-phase 7.7 (`docs/specs/phase-7/two-sided.md`, "Test
part"): DreamCarve's generated spoon, `tests/fixtures/book/spoon.dcv`,
the project the quick start *Carve a spoon from both sides* makes. Its
programs are generated once and written by each of the six bundled
post-processors, in millimetres and in inches, with every split the
post-processor has:

- `digests`: one line a case, `<post> <units> <split> <programs>
  <digest>`, the digest (FNV-1a, 64 bits) of every program's name and
  text in order.
- `spoon-top-1-T1.nc`, `spoon-top-2-T2.nc`, `spoon-bottom-1-T1.nc`,
  `spoon-bottom-2-T2.nc`: the grblHAL programs in millimetres with the
  project's own split, the chapter's, in full.

`crates/dc-job/tests/sides/spoon.rs`
(`the_spoon_exports_on_six_posts_and_both_splits`) builds them and holds
them to these files. Do not edit them by hand. After a change that is
meant to change them, write them again and say why in the commit:

```sh
DC_BLESS=1 cargo test -p dc-job --test sides spoon
```

The tools' feeds, plunge rates and spindle speeds are the quick start's
stated examples. Nothing here has been cut on a machine.
