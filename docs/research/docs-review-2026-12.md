# User documentation review and restructure proposal

Status: proposal for the maintainer, December 2026. Nothing in
`docs/book/src` is changed by it. Samples are in
[`docs-review-samples/`](docs-review-samples/). Terms follow
`CONTEXT.md`.

## Summary

**Recommendation.** Split the book into three parts: **Get started**
(quick starts), **Guide** (one page per task, in the app) and
**Reference** (every setting, file field, command, message, rule and
measured limit). Every guidance page shows the window first and ends
with one short "From the command line" block. Detail is kept, but moves
to Reference. Guidance shrinks from about 243,000 words to about
54,000; the book as a whole from about 260,000 to about 165,000.

**The numbers today.**

| Measure | Now | Target |
| --- | --- | --- |
| Words in the book's sources (73 files) | 260,570, plus the changelog and roadmap it includes (29,425) | ~165,000 |
| Words in quick starts and guide (62 pages) | 242,625 | ~54,000 guidance + ~91,000 reference |
| Median guide page | 2,868 words (14 minutes' reading) | 600–900 words; 1,500 at most |
| Guide pages over 5,000 words | 13 of 45 | 0 |
| Average sentence, guide | 29.9 words; 37 % of sentences over 30 | under 20; few over 25 |
| Reading grade (Flesch–Kincaid), guide | 11.1 | about 8 |
| Guide words in tables or code | 32 % | guidance under 15 % |
| Operation pages that show JSON before the window | 9 of 10 | 0 |
| Quick starts that never show the window | 7 of 17; 5 more give it 8–12 % of their words | 0 |
| File keys and codes in guide prose | 730 | 0 in guidance |
| Mentions of proprietary products in user pages | 45 | 0 |

**Decisions for the maintainer** (detail in the sections named):

1. **Structure**: the three-part split (§2), or the four-part Diátaxis
   split.
2. **Folders**: keep `quick-start/` and `user-guide/`, so the URLs the
   app opens keep working, and add `reference/` (§2.4). Or rename them
   and add redirects.
3. **Command-line routes in quick starts**: in a collapsed `<details>`
   block (recommended), or as a visible closing section (§3).
4. **No mdBook preprocessor for tabs** (§3.3); pin the mdBook version in
   CI.
5. **Product comparisons**: remove the VCarve and RasterCarve names
   from the book. Two tests pin them (§1.6).
6. **One public numbering for safety rules**: today pages cite both
   "S19" and "rule 16" for one rule (§1.5).
7. **"Work zero"**: allow it in `CONTEXT.md`. The book uses it 76 times;
   `CONTEXT.md` asks for "Machine Origin" and lists "zero" to avoid
   (§1.5).
8. **Test-provenance sentences** ("run by DreamCarve's test suite … that
   is a bug"): keep one, on the Get started index, and cut the other 17.
9. **When**: after v0.7.0 is tagged, and new feature chapters written in
   the new layout from then on (§6).

**Migration**: six phases, about 36–43 days of agent work with
maintainer review. Structure and landing page first, then reference
pages, operations, quick starts, remaining guide pages, and a style
lint (§6).

**Samples** (§5): Two-sided machining as a guide page and a reference
page (7,659 words → 1,496 + 2,675); the photo quick start, window first
(1,628 → 1,029); a new landing page (485, replacing 7,015).

---

## 1. Findings

### 1.1 How this was measured

Word counts are `wc -w` of each source file. Prose, table and code
shares, sentence length and reading grade come from a script that
skips fenced code and HTML comments, counts table rows separately, and
splits sentences at full stops. "Reference-type" words are those in
tables, code, and sections named Settings, Errors, Warnings, Limits,
Safety, Commands or similar. Read in full: the introduction, all 17
quick starts, and 15 guide pages (Overview, The app, Importing, Models,
Images, Pocket, Tabs, V-Carve, Photo V-Carve, Surface Rough, Surface
Finish, Two-sided machining, Checking and exporting, Simulation, Tool
library). The openings of Safety and Warnings and the two-sided parts
of Project file and Warnings were read; the rest were skimmed for
structure, headings and where JSON and the window first appear. The
per-page table is in [Appendix A](#appendix-a-per-page-measurements).

### 1.2 Headline findings

- **The guide is mostly reference.** At least 39 % of guide words are
  in reference-type sections. Six pages are reference outright (Project
  file, Warnings, Keyboard, Safety, Post-processors, and the "User
  guide" front page): 57,325 words, 30 % of the guide.
- **The front page of the guide is a CLI manual.** `overview.md` has
  6,669 words. 78 % of them are command options; the app's workflow is
  12 lines.
- **Pages are long and dense.** 39 of 45 guide pages are over 900
  words. Inlay is 13,305, Project file 12,820, Profile 12,407.
- **Output is pasted, not explained.** User pages hold 201 blocks of
  terminal output, 131 shell blocks and 103 JSON blocks. The
  "Estimated time:" line is pasted 65 times on 14 pages.
- **The same paragraphs repeat.** "DreamCarve never guesses …" appears
  13 times on 12 pages; the test-suite promise 18 times on 17 pages;
  the cone-height formula on 4 pages; the estimated-time paragraph on
  3.
- **Good patterns already exist.** `exporting.md`, `the-app.md`,
  `simulate.md` and `first-design.md` lead with the window. `models.md`
  and `two-sided.md` end with an "In the app / command line" table,
  which is the pattern this proposal generalises.

### 1.3 The ten worst habits

Each habit has an example from the book and the same passage
rewritten.

**1. The file before the window.** Nine of the ten operation pages
(all but Photo V-Carve) open with a complete JSON block; "In the app"
comes 20–40 lines later. Six of them also say the operation must be
added by hand, which has not been true since the app could add
operations. The quick starts do the same at length: ten of them have
the reader type a tool library as JSON (`my-tools.json`), the plaque
pastes 107 lines of operations, and two write a whole project file by
hand (195 lines in "Inlay a star into a lens") because the command line
has no way to start an empty project. In the app each is a few clicks.

> Add it to the project's `operations` list by hand; `init` writes
> only a Profile. A complete Pocket: *(a 21-line JSON block)* —
> `pocket.md`

> To add a Pocket, select its outline and any islands, then click
> **Add ▸ Pocket** on the Operations step.

**2. File keys and codes in running text.** 730 backticked keys and
codes in guide prose (Inlay 101, Profile 76).

> Put a Pocket **before** the Profile that cuts the part out: once the
> part is free, the pocket would be cut in a loose part (`check` warns
> `cut_inside_freed_part`), or with tabs, in a part held only by them
> (`cut_inside_tab_held_part`, for a pocket deeper than half the
> stock). — `pocket.md`

> Put a Pocket before the Profile that cuts the part out. Otherwise the
> pocket is cut in a part that is loose, or held only by its tabs, and
> DreamCarve warns you.

**3. Measurements, timings and test results in prose.** 40
"within/up to … mm" figures on 19 pages, plus timings from test builds.

> Working a finish out takes far less time than cutting it: on a test
> build on an Apple-silicon Mac, each of the three strategies made the
> finish of a larger relief, 150 × 100 mm and 10 mm deep, with the same
> ball at a scallop height of 0.05 mm, in three and a half to four and
> a half seconds, and exported it in six to eight … — `surface-finish.md`

> Working out a finish takes seconds; cutting it can take hours. Read
> the estimated time before you export.

**4. How the code works, told as guidance.**

> How it is worked out. The stock is divided into cells of 0.5 mm seen
> from above, and every enabled operation of both sides is cut into
> them in cut order … a place holds where a cell beside it is joined to
> that border through cells that keep at least 0.2 mm of stock …
> — `two-sided.md`

> DreamCarve checks before every export that something still holds
> the part. How the check works is in the reference.

**5. Saying what the software does not do.** 17 % of guide sentences
are negative; Linked models 42 %, Configuration 39 %.

> What it does not do: more than two sides, a rotary axis, turning the
> stock about any line but its two centre lines, a different stock or
> work zero for each side, and anything neither face can see …
> — `two-sided.md`, second paragraph

> *(In guidance: say what to do. The list moves once to the
> reference page's "Limits".)*

**6. History and project process.** 98 mentions of format versions on
11 pages, 34 internal safety ids ("S19") on 9 pages, issue numbers,
"phase", "this release".

> (Changed before 0.2.0: the bit used to finish the whole pocket, then
> visit each corner, plunging and lifting at each one like a drill.)
> — `pocket.md`

> A project has one side, as every project had before this, or two.
> — `two-sided.md`

> A project has one side unless you choose two.

**7. The same explanation on every page.**

> Every command here is run by DreamCarve's test suite exactly as
> written, so if it does not work for you, that is a bug. — 11 pages

> The **stock** is the block of material you cut from. The
> **post-processor** is the definition of the G-code dialect your
> controller reads. — `app.md`, `first-cut.md`, `overview.md`

> *(Say it once: the test promise on the Get started index, the terms
> in a glossary, linked on first use.)*

**8. Pasted terminal output.**

> This program does not change the tool length offset (G43.1). If your
> sender sets one, set it before you set Z zero.
> If you used G51 on this controller, soft-reset it and check that $G
> shows G50 before you start: grblHAL's G50 does not clear a scale that
> leaves X at 1, such as G51 Z-1. — the export output pasted into
> `first-cut.md`, `photo.md` and others

> Export prints where the bit goes (the extents) and what to do before
> you start: fit the bit and set work zero with it.

**9. Long, stacked sentences.** Average 29.9 words; Surface Finish
averages 37.0.

> A twin link that names no operation, is not named back, is named by
> two operations, joins two operations on one side or of two kinds, or
> is in a one-sided project, is the error `twin_broken`; a twin of a
> V-Carve, Engrave, Inlay or Photo V-Carve is `twin_kind_refused`;
> twins whose shared settings differ (a file edited by hand) are
> `twin_differs`, naming the first setting. — `two-sided.md`

> If twins no longer match, for example after a hand edit, the editor
> shows an error with **Unlink**, **Take the top's** and **Take the
> bottom's**.

**10. Tables as the page.** Warnings is 85 % table, Project file 66 %,
Keyboard 59 %. Operation pages carry five-column settings tables that
mix the app's label, the default, the file key and JSON syntax:

> \| **Strategy** \| **Clearance** \| Offset \| `clearance` \| How each level
> is cleared: rings stepping in from the edge (`"offset"`), or parallel
> lines at an angle (`{ "raster": { "angle_deg": 45.0 } }`) … —
> `surface-rough.md`

> **Clearance**: **Offset** cuts rings in from the edge; **Raster** cuts
> parallel lines. *(The full table, with keys and JSON, goes to the
> reference page.)*

### 1.4 Where the window is missing

- **The front page sends new users to the command line.** The
  introduction says "Start with *Your first cut from an SVG*", a
  command-line chapter, then lists six more. It does not mention the
  app's own quick start.
- **The guide's front page is the command reference** (`overview.md`).
- **Seven quick starts never show the window**: first cut, plaque,
  sign, inlay, line art, photo, tapered ball nose. Four of them say in
  one paragraph that "every step here has its equivalent in the app",
  and the app routes for the plaque, sign and inlay are compressed into
  tables at the end of `app.md`.
- **Five quick starts lead with the command line** and add a short "In
  the app" section at the end: relief (8 % of its words), carved inlay,
  lake, layered map (11 %), modeller (12 %).
- **Spoon** is window-first, but its command-line section is nearly as
  long as the window steps (1,627 words against 1,740).
- Across all quick starts, about **25 % of words describe the window**.
- **Command line or file only.** The app's import sheet tells the user
  to run `dreamcarve image-prep` in a terminal. No command adds an
  operation. Both are fine, but each page should say so once, plainly
  ("This is only on the command line").

### 1.5 Terms that disagree with `CONTEXT.md`

| In the book | `CONTEXT.md` | Suggestion |
| --- | --- | --- |
| "work zero" (76 times) | **Machine Origin**; "zero" is in its avoid list | Accept "work zero" for user prose and record it in `CONTEXT.md` |
| "step-over" (22) beside "stepover" (87) | **Stepover** | "stepover" everywhere |
| "relief" for the model object (185 uses, a quick start title) | "relief" is in **Model**'s avoid list | "relief" for the carving, "model" for the object |
| "Cut-out allowance" (an app label) | "Through-cut Allowance is the only allowance" | Check the label against the glossary |
| "Machining order and cut order" (the chapter) and "Machining order and operation order" (its entry in `overview.md`) | **Machining Order** (avoid "cut order" for the setting) | One title |
| "underside" for the bottom side (19 uses, some correct for a model) | **Bottom Side**; "underside" is a model's | Check each use |
| Safety rules cited as both "S19" and "rule 16", "S7" and "rule 9" | — | One public numbering (decision 6) |

### 1.6 Stale, wrong, or against a project rule

These are suspicions for a later check, not verified against the code.

- **Proprietary products.** 45 mentions on user pages: "It is VCarve's
  'Photo V-Carve Toolpath', and what RasterCarve does"; settings tables
  with VCarve and RasterCarve columns; "named as VCarve names them".
  The introduction says DreamCarve "aims at the workflow a VCarve user
  expects". `AGENTS.md` and this review's brief rule out such
  comparisons. `quick_start::photo_v_carve_chapter_runs` requires the
  strings "Max Carving Depth" and "RasterCarve", so it must change too.
- **The introduction** says "Phase 3, in progress"; phase 7 is being
  built.
- **"DreamCarve does not draw"** (`importing.md`, `placing-shapes.md`)
  and **"Text is not drawn by DreamCarve"** (`v-carve.md`, Limits). The
  app has drawing tools and a Text tool.
- **"Add it to the project's `operations` list by hand; `init` writes
  only a Profile"** on six operation pages, though the app adds every
  operation.
- **"carving a picture as a relief is a later phase's"**
  (`photo-v-carve.md`, Limits). Heightmap models do this now.
- **"cannot be rotated in this release"** (`images.md`); **"Before
  this release the bottom's were made with Duplicate …"** (`spoon.md`).
- **"From line art"** has the reader draw the boundary oval in Inkscape
  or paste it as XML; the app's Ellipse tool may now do this.
- **`the-app.md`** calls the rail's steps "the five **steps**" in its
  table, and six everywhere else.
- **`overview.md`'s chapter list** misses about 20 chapters (Models,
  Simulation, Two-sided machining, the drawing chapters).
- **Installing**: "The latest release that is not a pre-release has the
  command line program alone"; check against the current releases.
- **Pictures owed**: 15 `TODO(v0.7.1 pictures)` markers on 6 pages.
- **Contributor material in user pages**: PureCutCNC's internals ("as in
  PureCutCNC", "PureCutCNC draws Y downwards"), ADR-0003, issue
  numbers in the Versions table.

---

## 2. Proposed structure

### 2.1 Options

| | A. Diátaxis: Get started / How-to / Concepts / Reference | B. Get started / Guide / Reference (recommended) | C. Prune in place |
| --- | --- | --- | --- |
| What a reader meets | Four kinds of page; a feature is spread over a how-to, a concept page and a reference page | One guide page per feature, which does the task and explains the choices it needs; one reference page | Today's chapters, shorter |
| Fit for a hobbyist | Good in theory. In practice a reader looking for "V-Carve" must choose between how-to and concepts | Readers look for a feature or an operation by name; B gives them one page | Keeps the CLI-first habits and the mixed content |
| Page count | About 110 | About 95 | 62 |
| Cost | Highest: every page split three ways, concepts written fresh | Moderate: split each page in two | Lowest, but little gain |
| Tests and URLs | Many moves | Few moves, if folders stay | None |

**Recommendation: B.** It gives the reader one place to learn a
feature and one place to look up its detail. It also matches the code
and the tests, which already treat a chapter as a feature. Concepts that
several features share (shapes and holes, stock and origin, order of
cuts) stay as Guide pages.

### 2.2 Word targets

- **Quick start: 800–1,500 words.** One sitting, one part. The first
  drawing quick start is longer, since it teaches every keystroke.
- **Guide page: 600–900 words, 1,500 at most.** Three to five minutes'
  reading. One task, the three to six settings that matter, a picture
  per step that changes the window. The two-sided sample fits a heavy
  feature in 1,496.
- **Reference page: no cap,** but no repetition, no history and no
  pasted output.

These targets cut the guidance part by about 78 %, from 242,625 to
about 54,000 words. Nothing is lost: settings, rules, messages and
limits move to Reference, which grows to about 91,000 words.

### 2.3 Table of contents and where each page goes

Folder names stay (`quick-start/`, `user-guide/`), so URLs and test
paths do not move; `reference/` is new. "Now" is today's word count.

**Front**

| New page | From | Action | Now → target |
| --- | --- | --- | --- |
| DreamCarve (front page) | `introduction.md`; first half of `user-guide/overview.md` | Rewritten ([sample](docs-review-samples/landing.md)) | 346 + part of 6,669 → 500 |

**Get started** (`quick-start/`)

| New page | From | Action | Now → target |
| --- | --- | --- | --- |
| Get started (index) | New; the test promise moves here | New | → 250 |
| Install DreamCarve | `installing.md` | Kept; the app first; building from source to Contributing; version strings to Reference | 784 → 400 |
| Your first cut: a coaster | `app.md` (coaster) + `first-cut.md` | Merged; `first-cut.md`'s steps become the CLI block; the file stays at `app.md` | 5,755 + 2,899 → 1,400 |
| Check the cut in 3D | `simulate.md` | Kept, trimmed | 1,247 → 800 |
| Draw your first part | `first-design.md` | Kept | 3,242 → 2,000 |
| A pocketed plaque | `plaque.md` + `app.md` (plaque) | Rewritten, window first | 3,859 → 1,100 |
| A V-carved sign | `sign.md` + `app.md` (sign) | Rewritten, window first | 4,400 → 1,100 |
| An inlay pair | `inlay.md` + `app.md` (inlay) | Rewritten, window first | 7,150 → 1,500 |
| Inlay line art | `line-art.md` | Rewritten, window first | 2,630 → 1,000 |
| Carve a photo | `photo.md` | Rewritten ([sample](docs-review-samples/quick-start-photo.md)) | 1,628 → 1,000 |
| Carve a relief | `relief.md` | Rewritten, window first | 4,479 → 1,300 |
| Carve a lake from a picture | `lake.md` | Rewritten, window first | 2,031 → 900 |
| Carve a layered map | `layered-map.md` | Rewritten, window first | 1,099 → 800 |
| Design in a 3D modeller | `modeller.md` | Rewritten; per-program recipes to Reference | 1,924 → 1,000 |
| Carve a spoon from both sides | `spoon.md` | Trimmed; CLI section collapsed | 3,414 → 1,400 |
| Inlay a star into a lens | `carved-inlay.md` | Rewritten, window first | 1,493 → 900 |
| Tapered ball nose: test fit and inlay | `tapered-ball-nose.md` | Rewritten, window first | 5,089 → 1,500 |
| **Total** | | | 53,123 → ~18,300 |

Order: install, the coaster, the 3D check, the first drawing; then 2.5D
projects (plaque, sign, inlay, line art, photo); then 3D projects
(relief, lake, layered map, modeller, spoon, star in a lens); then the
tapered ball nose.

**Guide** (`user-guide/`)

| Group and page | From | Action | Now → target |
| --- | --- | --- | --- |
| Guide (index) | `overview.md` (workflow, chapter list) | New | → 300 |
| *Working in DreamCarve* | | | |
| The app | `the-app.md` | Kept; "Words the app uses" to the glossary | 2,868 → 1,000 |
| Using the command line | `overview.md` (CLI workflow) | Split; commands to Reference | part of 6,669 → 800 |
| *Bring in your design* | | | |
| Importing drawings and pictures | `importing.md`; the sheet options of `importing-dxf.md` | Kept; refused-SVG list and DXF detail to Reference | 1,815 → 900 |
| Preparing artwork | `preparing-artwork.md` | Split; `image-prep` options and the report to Reference | 5,043 → 1,000 |
| Pictures | `images.md` | Split; how a picture is read, fields and commands to Reference | 2,944 → 700 |
| Models | `models.md` | Split; units table, file types, limits to Reference | 3,977 → 1,200 |
| Linked models | `linked-models.md` | Split | 1,783 → 600 |
| Tracing a picture | `tracing.md` | Kept | 569 → 500 |
| *Draw and arrange* | | | |
| Drawing shapes; Text and fonts; Editing nodes; Changing shapes; Copies, arrays and alignment; Groups and construction geometry; Placing shapes; Snapping and the grid; Measuring | the nine pages of the same names | Kept; trimmed 30–50 % | 12,440 → 6,150 |
| *Set up the job* | | | |
| Stock, origin and heights | `stock-and-origin.md` | Kept | 1,398 → 800 |
| Tools and the tool library | `tool-library.md` | Split; file format, commands, Fusion import detail to Reference | 5,715 → 1,000 |
| Shapes, holes and islands | `shapes-and-holes.md` | Kept | 1,713 → 700 |
| *Cut* | | | |
| Working with operations | `operations.md` | Kept | 3,258 → 1,000 |
| Profile | `profile.md` | Split | 12,407 → 1,500 |
| Tabs | `tabs.md` | Split; `tabs` commands and file to Reference | 6,753 → 1,000 |
| Pocket | `pocket.md` | Split | 4,862 → 900 |
| Engrave | `engrave.md` | Split | 2,383 → 600 |
| Drill and countersink | `drill.md` | Split | 4,880 → 900 |
| Bore | `bore.md` | Split | 1,698 → 500 |
| V-Carve | `v-carve.md` | Split | 5,110 → 1,100 |
| Inlay | `inlay.md` | Split | 13,305 → 1,800 |
| Tapered ball nose | `tapered-ball-nose.md` | Split | 4,214 → 900 |
| Photo V-Carve | `photo-v-carve.md` | Split | 4,771 → 800 |
| Surface Rough | `surface-rough.md` | Split | 2,343 → 800 |
| Surface Finish | `surface-finish.md` | Split | 5,446 → 1,200 |
| Two-sided machining | `two-sided.md` | Split ([sample](docs-review-samples/guide-two-sided.md)) | 7,659 → 1,500 |
| Order of cuts | `machining-order.md` | Kept | 1,588 → 600 |
| *Check and cut* | | | |
| Toolpath preview | `toolpath-preview.md` | Kept; `--preview` to the CLI reference | 1,474 → 600 |
| Simulation | `simulation.md` | Kept; quality numbers to Reference | 3,194 → 1,000 |
| Checking and exporting | `exporting.md` + "In the app" of `warnings.md` | Merged | 2,347 + part → 1,100 |
| Choosing your controller | `post-processors.md` (choosing, more than one tool, manual spindle) | Split | 10,710 → 1,000 |
| Safety | `safety.md` (before every cut, what it cannot check, 3D work, turning over) | Split; the numbered rules to Reference | 7,616 → 800 |
| **Total** | | | 189,502 → ~35,300 |

**Reference** (`reference/`, plus three files left where they are)

| New page | From | Now → target |
| --- | --- | --- |
| Reference (index) | New | → 200 |
| Command line | `overview.md` (commands, options, exit codes, file-size limit); the CLI sections of `tabs.md`, `images.md`, `tool-library.md`, `models.md`, `linked-models.md`, `preparing-artwork.md`, `simulation.md`, `installing.md` (version strings) | → 8,000 |
| Project file (stays `user-guide/project-file.md`) | `project-file.md`; one JSON example per operation from the operation pages | 12,820 → 11,000 |
| Operations: Profile, Pocket, Engrave, Drill, Bore, V-Carve, Inlay, Tapered ball nose, Photo V-Carve, Surface Rough, Surface Finish, Tabs, Two-sided machining (13 pages, `reference/operations/…`) | The Settings, how-it-cuts, Errors, Warnings, Safety, Limits and Accuracy sections of each page ([sample](docs-review-samples/reference-two-sided.md)) | → 33,400 |
| Messages (stays `user-guide/warnings.md`) | `warnings.md` less its "In the app" | 17,050 → 14,000 |
| Keyboard shortcuts (stays `user-guide/keyboard.md`) | `keyboard.md` | 2,460 → 2,200 |
| Controllers and post-processors | `post-processors.md` (settings, controllers compared, canned cycles, not yet checked) | → 7,000 |
| Configuration file | `configuration.md` | 1,771 → 1,500 |
| Safety rules | `safety.md` ("What DreamCarve checks") | → 6,500 |
| File formats | `importing-dxf.md`; SVG rules from `overview.md`; refused SVGs from `importing.md`; model and picture limits | 2,449 + parts → 3,500 |
| Accuracy and limits | Measured figures and limits collected from the operation pages, simulation and models | → 1,500 |
| Modeller recipes | `modeller.md` ("Recipes") | → 800 |
| Glossary | `overview.md` (Terms), `the-app.md` (Words the app uses), user terms of `CONTEXT.md` | → 1,200 |
| **Total** | | ~91,000 |

**Project** (end of the book)

| Page | Action |
| --- | --- |
| Changelog (`changelog.md`) | Moved to the end; still includes `CHANGELOG.md` |
| Roadmap (`roadmap.md`) | Moved to the end, or under Contributing: it includes `docs/plan.md`, whose "How work flows" is for contributors |
| Contributing (7 pages) | Unchanged; out of scope |
| `SUMMARY.md` | Rewritten for the three parts |

### 2.4 What goes in Reference

- Every operation's full settings table: the app's label, the file key,
  the default, the range, and one JSON example.
- The project file format, its versions and its upgrade rules.
- Every problem code, its message and what to do, with the anchors the
  app links to.
- The command-line reference: every command, option, output format and
  exit code.
- Keyboard shortcuts (the table `keyboard.rs` generates).
- Controllers: post-processor settings, comparisons, canned cycles, and
  what has not been checked on a real machine.
- Measured accuracies and limits, with how they were measured.
- The numbered safety rules.
- File formats: SVG, DXF, pictures, meshes, heightmaps.
- A glossary of the words the app and the book use.

**Folders.** Keep `user-guide/warnings.md`, `user-guide/keyboard.md` and
`user-guide/project-file.md` where they are, listed under Reference in
`SUMMARY.md`: the app links to the first two, and tests read all three
by path. mdBook does not care which folder a page is in. Moving them
later needs `[output.html.redirect]` entries and code changes
(§6, risks).

---

## 3. Showing the app and the command line

### 3.1 The rule

1. **The window is the story.** Every task is told in the app, with a
   picture for each step that changes the window.
2. **One command-line block, at the end.** A guide page ends with "From
   the command line": a table of app actions and their commands, and a
   link to the command reference. A quick start ends with the same job
   as commands, collapsed. Never interleave the two routes.
3. **When only one route exists, say so once**, where the reader needs
   it: "This is only on the command line: run `dreamcarve image-prep
   logo.svg`." Or "No command adds an operation: add it in the app or in
   the project file."
4. **No pasted output** in guidance, except a line the reader must
   compare with their own (for example, a summary line to check).

### 3.2 Quick starts

- The first four are app-only: install, the coaster, the 3D check, the
  first drawing. The front page and the Get started index say "start
  with the coaster", not with the command line.
- Every other quick start follows the template in §4: window steps
  numbered, then `## From the command line` with a `<details>` block
  holding the tested commands.
- The `doc-test` markers and their blocks move into the `<details>`
  block unchanged, so the tests that run them still pass. The photo
  sample is written that way.
- The window steps get `app-test` tables, as `app.md` and
  `first-design.md` already have, so they are tested too.

### 3.3 Tabs in mdBook

`book.toml` uses no preprocessor, and CI installs mdBook as `latest`.
mdBook has no built-in tabs; a third-party preprocessor would need:

- an install step in CI and on every contributor's machine;
- `optional = true`, or `docs::book_builds_and_every_screenshot_exists`
  fails wherever mdBook is installed without it;
- tab content still in the Markdown, so the tests keep working, but
  hidden from readers who do not click.

**Recommendation:** no preprocessor. Use `<details>` for the quick
starts' command-line blocks: plain HTML, which mdBook passes through,
with blank lines round the fenced blocks inside. The test runners read
the Markdown line by line, so a `<details>` wrapper does not affect them.
<!-- CHECK: render one quick start with <details> in the pinned mdBook
before Phase 4. --> **Pin the mdBook version** in CI, since rendering
and redirects depend on it.

---

## 4. Style guide

One page, for every page in Get started and Guide. Reference follows
the same voice, but keeps ids, keys and figures.

**Voice.** Speak to the reader ("you"), in the present tense. Steps are
commands: "Click **Add**." Say what to do before why. Keep the book's
British spelling (colour, centre).

**Sentences.** Average under 20 words. Split any sentence over 25.
One idea a sentence, four sentences a paragraph at most. Prefer verbs
to nouns: "DreamCarve checks the program", not "the program is subject
to a check".

**Controls.** Bold, exactly as on screen: **Export G-code**, **Max
depth**. Menus with ▸: **File ▸ Save**. Keys as written on the key:
Ctrl S (⌘S on macOS), the macOS form at first use on a page. Messages
the app shows in italics: *No problems*. What the reader types in code:
type `12`.

**Values and units.** A number, a space, the unit: 12 mm, 1500 mm/min,
18000 RPM, 60°. Inches after millimetres at first use: 6.35 mm (1/4 in).
Give the value the reader needs, not the range the code accepts; ranges
go to Reference.

**Tables.** For values to type (field and value), or a choice of up to
four options. At most eight rows in guidance. A table is never the main
content of a guide page.

**Warnings.** Only for harm to a person, the machine, the bit or the
work:

> **Warning:** Touch the V-bit's tip off gently. A tip set too low cuts
> every groove too deep.

Say the danger and what to do. No "Note:" blocks; put the sentence in
the text.

**Safety rules.** In guidance, say the rule in plain words and link to
[Safety](https://grayzu.github.io/dreamcarve/user-guide/safety.html):
"DreamCarve never cuts below the stock bottom by more than the
through-cut allowance." In Reference, cite the rule by its one public
number.

**Never in guidance:** file keys and JSON; problem codes; command
output; measured tolerances, timings and test results; claims about the
test suite; history (versions, format numbers, "before", "now", phases,
slices, issue numbers, ADRs, spec capabilities); how the code works
inside (cells, samples, budgets); other products' names; lists of what
DreamCarve does not do (put them once in the reference page's Limits).

**Links.** Link a term at its first use on a page. Link to Reference
for "every option". Link to a heading, not to "below".

**Pictures.** One for each numbered step that changes the window, made
by `dreamcarve-app`'s `tests/book.rs`, never by hand. The alt text says
what the picture shows.

### Template: operation guide page

```markdown
# <Operation>

<One or two sentences: what it cuts, and when to use it.>
<Picture: the editor and the toolpath.>

## Add one
1. Select <the shapes or models> on the Design step.
2. On the Operations step, click **Add ▸ <Operation>**.
3. Set **<required field>**.

## Settings that matter
- **<Label>**: what it changes, and when to change it. (3–6 bullets)

## <One section per decision the reader must make>

## Check it
What the Viewport, the status bar and Simulate show; common warnings,
in words.

## From the command line
A table of app actions and commands, or one line saying how to add it
to the project file. Link to the reference page.
```

### Template: operation reference page

```markdown
# <Operation> reference

## Settings
| App label | File key | Default | Values | Notes |

## In the project file
One complete JSON example.

## How it cuts
Ordering, entry, formulas, algorithms.

## Rules and limits

## Measured accuracy
Figures, with what they were measured on.

## Messages
| Code | Kind | Means |  (linked to Messages)

## Safety rules that apply
```

### Template: quick start

```markdown
# <Make a thing>

<What you make, in two or three sentences, and how long it takes.>
<Picture of the result.>

## What you need
The app; the files, with links; stock, bits, machine.

## 1. <Window step>          (one picture per step)
…
## N. Export
## N+1. Cut                  (the machine checklist; link to Safety)
## Next steps                (three links)

## From the command line
<details><summary>The same job with dreamcarve</summary>
Tested steps (`doc-test` markers), with one line of explanation each.
</details>
```

---

## 5. Samples

| Sample | Before | After | Change |
| --- | --- | --- | --- |
| [Two-sided machining, guide](docs-review-samples/guide-two-sided.md) | `two-sided.md`, 7,659 words | 1,496 | −80 % |
| [Two-sided machining, reference](docs-review-samples/reference-two-sided.md) | (same page, plus parts of Project file, Warnings and Overview) | 2,675 | guide + reference −46 % |
| [Carve a photo](docs-review-samples/quick-start-photo.md) | `photo.md`, 1,628 words, command line only | 1,029, window first, command line collapsed | −37 %, and adds the window route |
| [Front page](docs-review-samples/landing.md) | `introduction.md` 346 + `overview.md` 6,669 | 485 | the CLI material moves to Reference |

Counts exclude HTML comments. The guide sample averages 19.1 words a
sentence (reading grade 6.5); the photo quick start 18.8 (grade 5.6).
The reference sample is denser (36 words a sentence, counting table
rows as sentences), as reference may be.

What the samples show:

- **Detail moves; it is not lost.** Every fact in the guide sample
  comes from `two-sided.md`. What the guide leaves out (the hold check,
  measured fins, every message, the twin glyph and menu details, the
  "board first" drilling method) is in the reference sample. Dropped
  outright: three small window details (the empty side's message, the
  Design Tree's hover text, and that turning Sides on is one Undo
  step), which the window shows for itself.
- **The photo quick start keeps its tests.** Its command-line block
  keeps every `doc-test` step and every phrase
  `photo_quick_start_runs` looks for. It was not run. The window steps
  need new pictures of `gradient.png` and an `app-test` table; the
  `CHECK` comments mark three facts to confirm in the app.
- Image and link paths in the samples point at today's files, so they
  render where they are.

---

## 6. Migration plan

### 6.1 Phases

Each phase is one or more pull requests that keep `cargo test --all`
and `mdbook build` green.

| Phase | Changes | Tests and figures | Effort |
| --- | --- | --- | --- |
| **0. Decide** | The maintainer settles §Summary's decisions. Pin mdBook in CI. | None | 0.5 day |
| **1. Skeleton and front page** | New `SUMMARY.md` with three parts, listing today's pages (no file moves). New front page. Get started, Guide and Reference index pages. Fix the stale facts in §1.6. | `docs.rs`: every new page in the summary. `book_links_resolve`. App URLs unchanged. | 2 days |
| **2. Reference shell** | `reference/` pages for the command line, file formats, configuration, glossary, accuracy and limits, built from `overview.md` and the CLI sections. `overview.md` becomes "Using the command line". | 18 links into `overview.md#…` re-pointed. `images_chapter_runs` and others: needles that name commands move with the text, or the test's path changes. | 3 days |
| **3. Operations** | Split the 13 operation pages, two or three a PR, guide plus `reference/operations/…`. Remove product comparisons. | Re-point `PHOTO_GUIDE`'s field, code and phrase checks, and `TAPERED_GUIDE`'s code checks, to the reference pages. `INLAY_GUIDE`'s and `PHOTO_GUIDE`'s `doc-test` steps move with their CLI blocks. Figures keep their paths; carry the `TODO(v0.7.1 pictures)` markers. | 10–12 days |
| **4. Quick starts** | Rewrite 11 quick starts window-first; merge `first-cut.md` into `app.md`; split `app.md`'s plaque, sign and inlay into their own quick starts. | `app_steps` reads tables from several chapters, not just `app.md`. Point `FIRST_CUT` at `app.md`. New pictures from `tests/book.rs` (run by hand on a machine with a GPU). Extend the "a picture per numbered step" check in `docs.rs` to every quick start. | 12–15 days |
| **5. Remaining guide pages** | Trim the drawing, import, models, simulation, export, controller, safety and tools pages. Split `post-processors.md` and `safety.md`. | `controller_run_form` still finds its link in `contributing/post-processor-checklist.md`. | 6–8 days |
| **6. Keep it so** | A lint test: no file keys, codes, "format version", product names or "test suite" in Get started and Guide pages. Update `docs/plan.md` ("Documentation"), the spec template's "Documentation deliverables", and the PR template. | New test | 2 days |

Total: about 36–43 days.

### 6.2 What the tests pin

| Test | Reads | What it pins | What must move with the text |
| --- | --- | --- | --- |
| `dreamcarve/tests/quick_start.rs` | 13 quick starts; `user-guide/images.md`, `inlay.md`, `photo-v-carve.md`, `preparing-artwork.md` | Runs every `doc-test` block (195 markers in 17 files); compares built projects with `tests/fixtures/*.dcv`; requires named phrases, every operation and bitmap field in backticks, and listed codes | The `doc-test` blocks, byte for byte; the file-path constants; the phrase lists, moved to whichever page holds the text |
| `quick_start::book_links_resolve` | Every page | Every relative link and anchor (1,004 links, 523 with anchors) | Every link to a moved heading |
| `quick_start::warnings_chapter_lists_*` | `user-guide/warnings.md` | `\| \`code\` \|` rows; phrases in some rows | Nothing, if the page stays |
| `dc-cam` `every_warning_code_has_a_variant` | `user-guide/warnings.md` (`include_str!`) | A row for each of 78 codes | The path is in code |
| `dreamcarve/tests/docs.rs` | `SUMMARY.md`, every page, every `figures/app/*.png` | Summary and files agree; every image exists with alt text; every screenshot is shown somewhere; each numbered step of `quick-start/app.md` shows one; `mdbook build` | Figures: a picture dropped from a page must be deleted or shown elsewhere |
| `app_steps` (via `gui_equality.rs`, `dreamcarve-app/tests/book.rs`) | `quick-start/app.md` | `app-test` tables for tools, parts and operations | The tables, if the plaque, sign and inlay move out of `app.md` |
| `design_steps` | `quick-start/first-design.md` | `app-test` drawing tables | — |
| `dreamcarve-app/tests/book.rs` (ignored; run by hand) | Drives the window per chapter | Writes the screenshots to `quick-start/figures/app/` and `user-guide/figures/app/` | Its output folders, if folders change |
| `dreamcarve-app` `keyboard.rs` | `user-guide/keyboard.md` | The generated table between its markers | The path is in code |
| `cli.rs` `project_file_chapter_names_current_version` | `user-guide/project-file.md` | The `version` row and the Versions table | The path is in code |
| `controller_run_form.rs` | `contributing/post-processor-checklist.md` | The run form's link | — |
| `tools/doc-figures` | — | Writes `user-guide/figures/nesting/*.svg` | Its output path |
| App links (`dc-app` `warnings.rs`, `import.rs`, `shell/window.rs`; asserted in `kittest.rs`, `artwork_checks.rs`, `dc-app/tests/warnings.rs`) | The published site | `user-guide/warnings.html#<code>` (196 anchors), `user-guide/preparing-artwork.html`, `quick-start/app.html`, `user-guide/keyboard.html`, the front page | These URLs, for every app already released |

### 6.3 Risks

- **Released apps link to today's URLs.** Released builds of the app
  open `warnings.html#<code>`, `preparing-artwork.html`, `app.html` and
  `keyboard.html` on the published site. Keep those files, or add
  mdBook redirects.
  <!-- CHECK: whether mdBook's redirect page keeps the #fragment. -->
- **Executed steps.** A quick start's command-line steps are run, and
  the projects they build are compared with committed fixtures. Moving
  them is safe; editing them is not, unless the fixtures change too.
- **Screenshots.** New window-first quick starts need new pictures, made
  by an ignored test that needs a GPU. Until they exist, `docs.rs` fails
  on a picture a page names but nobody made. Plan the pictures with the
  text.
- **Pictures owed.** The 15 `TODO(v0.7.1 pictures)` markers must move
  with their sections.
- **Phrases the tests require** that the style guide removes from
  guidance ("Max Carving Depth", "RasterCarve", "S19", "2 000 000"):
  the tests change in the same PR as the text, with the maintainer's
  agreement.
- **Specs name chapters.** Each phase's functional spec lists
  "Documentation deliverables" by chapter name. Update the spec
  template so new phases deliver a guide page, a reference page and a
  window-first quick start.
- **Churn while features land.** The phase 7 branch is still adding
  chapters. Start after v0.7.0 is tagged; from Phase 1 on, write new
  feature docs in the new layout.
- **Scope creep.** Rewriting invites re-checking behaviour. Keep the
  rewrite an edit: facts come from the page being replaced, and
  anything doubtful gets a `CHECK` note for a separate pass.

---

## Appendix A: per-page measurements

"Leads with" is what a reader meets first: the window, the project
file or command line, or neither. For quick starts it says how much of
the page is about the window. An asterisk marks the three whose app
route is in `app.md` instead.

| Page | Words | Tables | Code | Words/sentence | Leads with |
| --- | ---: | ---: | ---: | ---: | --- |
| quick-start/app.md | 5,755 | 15 % | 0 % | 23.6 | Window |
| quick-start/carved-inlay.md | 1,493 | 0 % | 36 % | 27.0 | CLI; app 11 % |
| quick-start/first-cut.md | 2,899 | 15 % | 18 % | 22.4 | CLI only |
| quick-start/first-design.md | 3,242 | 15 % | 0 % | 23.3 | Window |
| quick-start/inlay.md | 7,150 | 9 % | 35 % | 27.0 | CLI only* |
| quick-start/installing.md | 784 | 0 % | 7 % | 22.5 | Both |
| quick-start/lake.md | 2,031 | 0 % | 35 % | 26.7 | CLI; app 11 % |
| quick-start/layered-map.md | 1,099 | 0 % | 30 % | 24.5 | CLI; app 11 % |
| quick-start/line-art.md | 2,630 | 4 % | 40 % | 24.2 | CLI only |
| quick-start/modeller.md | 1,924 | 0 % | 25 % | 28.9 | CLI; app 12 % |
| quick-start/photo.md | 1,628 | 0 % | 31 % | 24.8 | CLI only |
| quick-start/plaque.md | 3,859 | 12 % | 31 % | 23.7 | CLI only* |
| quick-start/relief.md | 4,479 | 8 % | 42 % | 28.2 | CLI; app 8 % |
| quick-start/sign.md | 4,400 | 10 % | 39 % | 24.2 | CLI only* |
| quick-start/simulate.md | 1,247 | 0 % | 0 % | 22.0 | Window |
| quick-start/spoon.md | 3,414 | 0 % | 31 % | 23.9 | Window, then CLI (48 %) |
| quick-start/tapered-ball-nose.md | 5,089 | 3 % | 54 % | 28.9 | CLI only |
| user-guide/bore.md | 1,698 | 28 % | 8 % | 24.3 | JSON |
| user-guide/changing-shapes.md | 1,946 | 5 % | 0 % | 27.9 | Window |
| user-guide/configuration.md | 1,771 | 27 % | 12 % | 28.0 | File |
| user-guide/copies-and-arrays.md | 1,423 | 22 % | 0 % | 27.7 | Window |
| user-guide/drawing-shapes.md | 2,194 | 24 % | 0 % | 24.7 | Window |
| user-guide/drill.md | 4,880 | 26 % | 5 % | 24.5 | JSON |
| user-guide/editing-nodes.md | 693 | 0 % | 0 % | 24.8 | Window |
| user-guide/engrave.md | 2,383 | 38 % | 1 % | 28.3 | JSON |
| user-guide/exporting.md | 2,347 | 4 % | 0 % | 29.0 | Window |
| user-guide/groups-and-construction.md | 654 | 0 % | 0 % | 22.6 | Window |
| user-guide/images.md | 2,944 | 27 % | 10 % | 34.1 | Window |
| user-guide/importing-dxf.md | 2,449 | 12 % | 5 % | 31.8 | CLI |
| user-guide/importing.md | 1,815 | 9 % | 0 % | 28.8 | Window |
| user-guide/inlay.md | 13,305 | 21 % | 5 % | 31.0 | JSON |
| user-guide/keyboard.md | 2,460 | 59 % | 0 % | 26.4 | Window |
| user-guide/linked-models.md | 1,783 | 13 % | 0 % | 35.5 | Window |
| user-guide/machining-order.md | 1,588 | 0 % | 0 % | 25.6 | Window |
| user-guide/measuring.md | 473 | 27 % | 0 % | 31.3 | Window |
| user-guide/models.md | 3,977 | 24 % | 0 % | 31.1 | Window |
| user-guide/operations.md | 3,258 | 14 % | 0 % | 25.3 | Window |
| user-guide/overview.md | 6,669 | 19 % | 5 % | 30.5 | CLI |
| user-guide/photo-v-carve.md | 4,771 | 23 % | 12 % | 32.7 | Window |
| user-guide/placing-shapes.md | 3,492 | 8 % | 1 % | 26.4 | Window |
| user-guide/pocket.md | 4,862 | 17 % | 1 % | 32.8 | JSON |
| user-guide/post-processors.md | 10,710 | 20 % | 7 % | 25.6 | Window |
| user-guide/preparing-artwork.md | 5,043 | 18 % | 17 % | 25.6 | CLI |
| user-guide/profile.md | 12,407 | 17 % | 1 % | 34.2 | JSON |
| user-guide/project-file.md | 12,820 | 66 % | 4 % | 28.6 | File |
| user-guide/safety.md | 7,616 | 0 % | 0 % | 34.6 | — |
| user-guide/shapes-and-holes.md | 1,713 | 9 % | 0 % | 25.6 | — |
| user-guide/simulation.md | 3,194 | 22 % | 0 % | 31.5 | Window |
| user-guide/snapping.md | 792 | 18 % | 0 % | 28.1 | Window |
| user-guide/stock-and-origin.md | 1,398 | 0 % | 0 % | 25.4 | Window |
| user-guide/surface-finish.md | 5,446 | 17 % | 1 % | 37.0 | JSON |
| user-guide/surface-rough.md | 2,343 | 23 % | 2 % | 30.5 | JSON |
| user-guide/tabs.md | 6,753 | 18 % | 12 % | 25.3 | Window |
| user-guide/tapered-ball-nose.md | 4,214 | 19 % | 5 % | 32.6 | JSON |
| user-guide/text.md | 773 | 15 % | 0 % | 19.8 | Window |
| user-guide/the-app.md | 2,868 | 28 % | 0 % | 27.2 | Window |
| user-guide/tool-library.md | 5,715 | 26 % | 8 % | 30.0 | Window |
| user-guide/toolpath-preview.md | 1,474 | 23 % | 0 % | 28.1 | Window |
| user-guide/tracing.md | 569 | 0 % | 0 % | 15.8 | Window |
| user-guide/two-sided.md | 7,659 | 7 % | 0 % | 30.5 | Window |
| user-guide/v-carve.md | 5,110 | 29 % | 3 % | 34.4 | JSON |
| user-guide/warnings.md | 17,050 | 85 % | 0 % | 29.6 | Window, then tables |
