# DreamCarve

DreamCarve takes a part from a drawing, a picture or a 3D model to the
G-code your CNC router runs. It is free and open source, and runs on
Windows, macOS and Linux.

You can:

- **draw parts**, or bring in an SVG or DXF drawing, and add text in
  your own fonts;
- **cut 2D parts**: cut out, pocket, drill, countersink, bore and
  engrave, with tabs to hold the part;
- **carve signs and inlays** with a V-bit or a tapered ball nose, on a
  flat board or on a carved surface;
- **carve a photo** as V-bit grooves;
- **carve 3D models** from an STL, OBJ or 3MF file, from a picture of
  heights, or from a drawing of layered regions, such as a map;
- **cut from both sides**, turning the stock over once;
- **see the result first**, cut into a block of your stock in 3D;
- **export** for grblHAL, GRBL, LinuxCNC, Mach3, UCCNC or a generic
  controller.

## Two ways to work

DreamCarve is two programs that share one engine:

- **The app**, a window you work in with mouse and keyboard. Most people
  use only this, and this book shows it first.
- **The command line**, `dreamcarve`, for scripts and for working in a
  text editor.

Both open the same project files and write the same G-code, so you can
start in one and finish in the other.

## Where to start

| If you want to… | Start with |
| --- | --- |
| Install DreamCarve | [Installing](quick-start/installing.md) |
| Cut your first part | [From SVG to G-code in the app](quick-start/app.md) |
| See a job before you cut it | [Check the cut in 3D](quick-start/simulate.md) |
| Draw a part from nothing | [Your first design](quick-start/first-design.md) |
| Carve a sign, an inlay, a photo or a 3D model | [All quick starts](quick-start/index.md) |
| Do a task in the app | [Guide](user-guide/index.md) |
| Understand how DreamCarve thinks | [Concepts](concepts/index.md) |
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
[Safety](user-guide/safety.md) before your first cut.

## How this book is organized

- **Get started**: short, complete projects, from install to a cut
  part. The first ones are in the app; the later ones also show the
  same job from the command line.
- **Guide**: one page per task or feature: what to do in the app, and
  the commands that do the same.
- **Concepts**: how DreamCarve thinks about stock and heights, shapes,
  operations, models, two sides and safety. Read these to understand
  why a setting matters.
- **Reference**: every setting and file field, every command and
  option, every message, keyboard shortcuts, controllers, safety rules
  and measured limits.
- **Project**: what changed in each release, the roadmap, and how to
  contribute.

DreamCarve is a derivative work of
[PureCutCNC](https://github.com/PureCutCNC/purecutcnc), whose algorithms
are the reference for its own. Rustdoc for every crate is published
beside this book at [`/api/`](api/dc_geometry/index.html).
