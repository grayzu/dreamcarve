<!--
Sample for docs/research/docs-review-2026-12.md, not part of the book.
Proposed home: docs/book/src/introduction.md, the book's front page
(the app's Help ▸ User Guide opens it). It replaces today's
introduction.md and the first half of user-guide/overview.md. Facts are
taken from those two pages, quick-start/installing.md and
user-guide/the-app.md. Links are written as they would be in the new
layout.
-->

# DreamCarve

DreamCarve takes a part from a drawing, a picture or a 3D model to the
G-code your CNC router runs. It is free and open source, and runs on
Windows, macOS and Linux.

You can:

- **cut 2D parts**: cut out, pocket, drill, bore and engrave;
- **carve signs and inlays** with a V-bit or a tapered ball nose;
- **carve a photo** as V-bit grooves;
- **carve 3D models** from an STL, OBJ or 3MF file, or a picture of
  heights, from one side or both;
- **see the result first**, cut into a block of your stock in 3D;
- **export** for grblHAL, GRBL, LinuxCNC, Mach3, UCCNC or a generic
  controller.

## Two ways to work

DreamCarve is two programs that share one engine:

- **The app**, a window you work in with mouse and keyboard. Most people
  use this, and this book shows it first.
- **The command line**, `dreamcarve`, for scripts and for working in a
  text editor.

Both open the same project files and write the same G-code, so you can
start in one and finish in the other.

## Where to start

| If you want to… | Start with |
| --- | --- |
| Install DreamCarve | [Install](get-started/install.md) |
| Cut your first part | [Your first cut: a coaster](get-started/first-cut.md) |
| See a job before you cut it | [Check the cut in 3D](get-started/simulate.md) |
| Draw a part from nothing | [Draw your first part](get-started/first-design.md) |
| Carve a sign, an inlay, a photo or a relief | [All quick starts](get-started/index.md) |
| Find out how a feature works | [Guide](guide/index.md) |
| Look up a setting, a message or a command | [Reference](reference/index.md) |

## How a job goes

The app walks you through six steps, in the rail at the left of the
window:

1. **Design**: bring in a drawing, picture or model, or draw one.
2. **Stock**: type your material's thickness and set work zero.
3. **Tools**: add your bits from the tool library.
4. **Operations**: choose what to cut, and how deep.
5. **Simulate**: watch the cut in 3D. Optional.
6. **Export**: read any warnings, then **Export G-code**.

Then air-cut, and cut.

DreamCarve never guesses your material's thickness, a cut depth, a feed
rate or a spindle speed. Until you type them, it will not export. Read
[Safety](guide/safety.md) before your first cut.

## How this book is organised

- **Get started**: short, complete projects, from install to a cut
  part. Each shows the app; most also show the same job from the
  command line.
- **Guide**: one page per task or feature, in the app, with a short
  command-line section where there is one.
- **Reference**: every setting and file field, every command and
  option, every message, keyboard shortcuts, controllers, safety rules
  and measured limits.
- **Project**: what changed in each release, the roadmap, and how to
  contribute.
