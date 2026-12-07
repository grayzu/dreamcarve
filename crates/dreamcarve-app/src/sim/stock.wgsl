// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to WGSL and modified from PureCutCNC:
//   src/engine/simulation/gpuMesh.ts
//   src/engine/simulation/instancedBoundary.ts
//   src/engine/simulation/heightfieldShader.ts (the light rig, depth darkening)

// The simulated stock (phase 6 design, "The renderer"). From upstream:
// one flat quad a cell with no vertex shared between cells, drawn a row
// at a time by instance; a wall on every grid edge, spanned in the
// vertex stage from the two heights either side, a cell off the grid
// reading as the bottom, which makes the stock's own sides; a cell cut
// through is not drawn; two fixed lights and a darkening with depth.
// Changed: the world is project space, Z up, so upstream's (x, z, y) is
// (x, y, z) here and its lights are turned to match; whether an edge is
// a step and each cell's gradient come from textures the app computes
// (`dc_app::sim::shade`), where upstream works them out here.
//
// DreamCarve's own (phase 7, two-sided machining, "The renderer"): a
// stock cut from both faces has a second set of textures, its underside
// (`dc_app::sim::Underside`), laid out on the same cells as the top, so
// both faces are read at one cell and no mirror is written here. A
// column of stock then stands from its underside to its top, a cell
// where the two meet is open and draws nothing, and a wall is only as
// tall as the stock beside the opening is thick. With `mode.w` 0, a
// stock cut from one face, every stage below works out what it did
// before there were two.

struct Globals {
    view_proj: mat4x4<f32>,
    // nx, ny, and two spare.
    cells: vec4<u32>,
    // The cell's size, the board's top, its width and its height, mm.
    size: vec4<f32>,
    // The deepest cut, mm below the top, which the depth ramp ends at;
    // the web under which a cell cut from both faces is open, mm; two
    // spare.
    depth: vec4<f32>,
    stock: vec4<f32>,
    bed: vec4<f32>,
    uncut: vec4<f32>,
    // A gouge's tint, and in its alpha how much of it is mixed in.
    gouge: vec4<f32>,
    // 0 material, 1 by operation, 2 by depth; then whether uncut
    // material is shown; then whether gouges are; then whether the
    // stock is cut from both faces and has an underside to read.
    mode: vec4<u32>,
    // Colours here are sRGB-encoded, as the theme gives them, and the
    // light is worked in them, as upstream's is. The target is a plain
    // texture holding encoded colours, which is what egui samples.
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var heights: texture_2d<f32>;
@group(0) @binding(2) var owners: texture_2d<u32>;
@group(0) @binding(3) var classes: texture_2d<u32>;
@group(0) @binding(4) var gradients: texture_2d<f32>;
// A colour a run, by the run's place in the plan.
@group(0) @binding(5) var<storage, read> run_colours: array<vec4<f32>>;
// The depth ramp: a row of colours, shallow to deep.
@group(0) @binding(6) var ramp: texture_2d<f32>;
// The underside of a stock cut from both faces, a cell of the top face
// a texel: its height (project Z, mm above the bed), the run that cut
// it (its place in the whole plan), its step classes with the bottom
// face's check flags, and the gradient of the bottom face's own height.
// Read only when `mode.w` is set.
@group(0) @binding(7) var unders: texture_2d<f32>;
@group(0) @binding(8) var under_owners: texture_2d<u32>;
@group(0) @binding(9) var under_classes: texture_2d<u32>;
@group(0) @binding(10) var under_gradients: texture_2d<f32>;

const EAST_STEP: u32 = 1u;
const NORTH_STEP: u32 = 2u;
const UNCUT: u32 = 4u;
const GOUGE: u32 = 8u;
const NO_OWNER: u32 = 65535u;
const THROUGH: f32 = 0.000001;

struct Varyings {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) cell: vec2<u32>,
    // The face's own normal for a wall that is a step; zero for a top
    // and for a riser inside a slope, which take the cell's gradient.
    @location(2) @interpolate(flat) face: vec3<f32>,
    // The cell whose cut made the face: a top's own, and for a wall the
    // lower cell beside it, whose cutter left the wall standing.
    @location(3) @interpolate(flat) cut_cell: vec2<u32>,
}

// The two triangles of a quad, as corners (0|1, 0|1).
fn corner(vertex: u32) -> vec2<f32> {
    let corners = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
        vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0),
    );
    return corners[vertex % 6u];
}

// A cell's height; the bottom for a cell off the grid.
fn height_at(i: i32, j: i32) -> f32 {
    if i < 0 || j < 0 || i >= i32(globals.cells.x) || j >= i32(globals.cells.y) {
        return 0.0;
    }
    return textureLoad(heights, vec2<i32>(i, j), 0).r;
}

fn off_grid(i: i32, j: i32) -> bool {
    return i < 0 || j < 0 || i >= i32(globals.cells.x) || j >= i32(globals.cells.y);
}

// Whether the stock is cut from both faces.
fn two_faced() -> bool {
    return globals.mode.w != 0u;
}

// A cell's underside, project Z: the bed for a stock cut from one face,
// and for a cell off the grid.
fn under_at(i: i32, j: i32) -> f32 {
    if !two_faced() || off_grid(i, j) {
        return 0.0;
    }
    return textureLoad(unders, vec2<i32>(i, j), 0).r;
}

// Whether a column of stock stands at a cell. Cut from one face every
// cell has its column, as it always had (one cut through is a column of
// no height). Cut from both, a cell stands where its web is not under
// the open threshold, and no cell off the grid does.
fn stands(i: i32, j: i32) -> bool {
    if !two_faced() {
        return true;
    }
    if off_grid(i, j) {
        return false;
    }
    return height_at(i, j) - under_at(i, j) >= globals.depth.y;
}

// A cell's top as the walls compare it: its height, and far below
// everything for a cell of a two-faced stock that does not stand, so
// the wall beside it belongs to its neighbour.
fn top_for_walls(i: i32, j: i32) -> f32 {
    return select(-1.0e30, height_at(i, j), stands(i, j));
}

// The wall the tops of two neighbouring columns make, as (foot, head):
// from the lower top up to the higher. Cut from both faces it goes no
// lower than the higher column's own underside, since under that there
// is no stock to have a side; beside a cell that does not stand it is
// the whole side of the one that does; and between two that do not
// stand it is nothing. `a` and `b` are each column's (underside, top).
fn upper_wall(a: vec2<f32>, a_stands: bool, b: vec2<f32>, b_stands: bool) -> vec2<f32> {
    if !two_faced() {
        return vec2(min(a.y, b.y), max(a.y, b.y));
    }
    if a_stands && b_stands {
        let higher_under = select(b.x, a.x, a.y > b.y);
        return vec2(max(min(a.y, b.y), higher_under), max(a.y, b.y));
    }
    if a_stands {
        return a;
    }
    if b_stands {
        return b;
    }
    return vec2(0.0);
}

// The wall the undersides of two neighbouring columns make, as (foot,
// head): from the lower underside up to the higher, and no higher than
// the top of the column whose underside is the lower. Only between two
// columns that stand: a lone column's whole side is `upper_wall`'s.
fn lower_wall(a: vec2<f32>, a_stands: bool, b: vec2<f32>, b_stands: bool) -> vec2<f32> {
    if !(a_stands && b_stands) {
        return vec2(0.0);
    }
    let lower_top = select(b.y, a.y, a.x < b.x);
    return vec2(min(a.x, b.x), min(max(a.x, b.x), lower_top));
}

fn class_at(i: i32, j: i32) -> u32 {
    if i < 0 || j < 0 || i >= i32(globals.cells.x) || j >= i32(globals.cells.y) {
        return EAST_STEP | NORTH_STEP;
    }
    return textureLoad(classes, vec2<i32>(i, j), 0).r;
}

// A point of the grid, trimmed to the board: the last column and row may
// hang past it.
fn on_board(x: f32, y: f32) -> vec2<f32> {
    return vec2(min(x, globals.size.z), min(y, globals.size.w));
}

// The top of cell (vertex / 6, instance).
@vertex
fn vs_top(@builtin(vertex_index) vertex: u32, @builtin(instance_index) row: u32) -> Varyings {
    let i = vertex / 6u;
    let c = corner(vertex);
    let cell = globals.size.x;
    let xy = on_board((f32(i) + c.x) * cell, (f32(row) + c.y) * cell);
    let h = height_at(i32(i), i32(row));
    var out: Varyings;
    out.world = vec3(xy, h);
    out.cell = vec2(i, row);
    out.cut_cell = out.cell;
    out.face = vec3(0.0);
    out.clip = globals.view_proj * vec4(out.world, 1.0);
    if h <= THROUGH || !stands(i32(i), i32(row)) {
        // Cut through, or open between the two faces: nothing to draw.
        out.clip = vec4(0.0, 0.0, 2.0, 1.0);
    }
    return out;
}

// The wall on the edge between cells (edge - 1, row) and (edge, row):
// edge runs from 0 to nx, the ends being the stock's own sides.
@vertex
fn vs_wall_x(@builtin(vertex_index) vertex: u32, @builtin(instance_index) row: u32) -> Varyings {
    let edge = i32(vertex / 6u);
    let c = corner(vertex);
    let cell = globals.size.x;
    let west = top_for_walls(edge - 1, i32(row));
    let east = top_for_walls(edge, i32(row));
    let wall = upper_wall(
        vec2(under_at(edge - 1, i32(row)), height_at(edge - 1, i32(row))),
        stands(edge - 1, i32(row)),
        vec2(under_at(edge, i32(row)), height_at(edge, i32(row))),
        stands(edge, i32(row)),
    );
    let xy0 = on_board(f32(edge) * cell, f32(row) * cell);
    let xy1 = on_board(f32(edge) * cell, f32(row + 1u) * cell);
    var out: Varyings;
    out.world = vec3(mix(xy0, xy1, c.x), mix(wall.x, wall.y, c.y));
    // The wall belongs to the higher cell, and faces the lower one.
    let higher = select(edge, edge - 1, west > east);
    let lower = select(edge - 1, edge, west > east);
    out.cell = vec2(u32(clamp(higher, 0, i32(globals.cells.x) - 1)), row);
    // Off the grid there is no cut: the stock's own side is its
    // material's.
    out.cut_cell = select(
        out.cell,
        vec2(u32(max(lower, 0)), row),
        lower >= 0 && lower < i32(globals.cells.x),
    );
    // Beside an opening the wall is the stock's own side, a step.
    let is_step = (class_at(edge - 1, i32(row)) & EAST_STEP) != 0u
        || stands(edge - 1, i32(row)) != stands(edge, i32(row));
    out.face = select(vec3(0.0), vec3(select(-1.0, 1.0, west > east), 0.0, 0.0), is_step);
    out.clip = globals.view_proj * vec4(out.world, 1.0);
    return out;
}

// The wall on the edge between cells (i, edge - 1) and (i, edge): the
// instance is the edge, from 0 to ny.
@vertex
fn vs_wall_y(@builtin(vertex_index) vertex: u32, @builtin(instance_index) edge_index: u32) -> Varyings {
    let i = vertex / 6u;
    let edge = i32(edge_index);
    let c = corner(vertex);
    let cell = globals.size.x;
    let south = top_for_walls(i32(i), edge - 1);
    let north = top_for_walls(i32(i), edge);
    let wall = upper_wall(
        vec2(under_at(i32(i), edge - 1), height_at(i32(i), edge - 1)),
        stands(i32(i), edge - 1),
        vec2(under_at(i32(i), edge), height_at(i32(i), edge)),
        stands(i32(i), edge),
    );
    let xy0 = on_board(f32(i) * cell, f32(edge) * cell);
    let xy1 = on_board(f32(i + 1u) * cell, f32(edge) * cell);
    var out: Varyings;
    out.world = vec3(mix(xy0, xy1, c.x), mix(wall.x, wall.y, c.y));
    let higher = select(edge, edge - 1, south > north);
    let lower = select(edge - 1, edge, south > north);
    out.cell = vec2(i, u32(clamp(higher, 0, i32(globals.cells.y) - 1)));
    out.cut_cell = select(
        out.cell,
        vec2(i, u32(max(lower, 0))),
        lower >= 0 && lower < i32(globals.cells.y),
    );
    let is_step = (class_at(i32(i), edge - 1) & NORTH_STEP) != 0u
        || stands(i32(i), edge - 1) != stands(i32(i), edge);
    out.face = select(vec3(0.0), vec3(0.0, select(-1.0, 1.0, south > north), 0.0), is_step);
    out.clip = globals.view_proj * vec4(out.world, 1.0);
    return out;
}

// Upstream's rig, turned to this world: ambient, a white key from the
// front right above, a blue-white fill from the back left.
fn lit(normal: vec3<f32>) -> vec3<f32> {
    let key = normalize(vec3(120.0, -120.0, 180.0));
    let fill = normalize(vec3(-120.0, 80.0, 80.0));
    let fill_colour = vec3(0.588, 0.714, 1.0);
    return vec3(0.7) + vec3(0.9) * max(dot(normal, key), 0.0)
        + fill_colour * 0.35 * max(dot(normal, fill), 0.0);
}

@fragment
fn fs_stock(in: Varyings) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.cell);
    var normal = in.face;
    if dot(normal, normal) < 0.5 {
        // A top, or a riser inside a slope: the surface's own normal.
        let g = textureLoad(gradients, at, 0).rg;
        normal = normalize(vec3(-g.x, -g.y, 1.0));
    }
    var colour = globals.stock.rgb;
    // The run whose cut made this face.
    let owner = textureLoad(owners, vec2<i32>(in.cut_cell), 0).r;
    let depth = clamp((globals.size.y - in.world.z) / max(globals.size.y, 0.001), 0.0, 1.0);
    if owner != NO_OWNER {
        if globals.mode.x == 1u {
            colour = run_colours[min(owner, arrayLength(&run_colours) - 1u)].rgb;
        } else if globals.mode.x == 2u {
            let steps = i32(textureDimensions(ramp).x);
            // Phase 4's ramp, the top to the deepest cut of the job, at
            // this point's own depth: a wall shades down its height.
            let cut = clamp((globals.size.y - in.world.z) / max(globals.depth.x, 0.001), 0.0, 1.0);
            colour = textureLoad(ramp, vec2<i32>(min(i32(cut * f32(steps)), steps - 1), 0), 0).rgb;
        }
    }
    // The checks' tints. A cell that is both shows the gouge: material
    // left standing can be cut again, a gouge cannot be put back.
    let flagged = textureLoad(classes, at, 0).r;
    if globals.mode.z != 0u && (flagged & GOUGE) != 0u {
        colour = mix(colour, globals.gouge.rgb, globals.gouge.a);
    } else if globals.mode.y != 0u && (flagged & UNCUT) != 0u {
        colour = mix(colour, globals.uncut.rgb, 0.6);
    }
    // A wall that is a step is not darkened, as upstream's is not.
    let darken = select(1.0 - 0.12 * depth, 1.0, dot(in.face, in.face) > 0.5);
    return vec4(clamp(colour * lit(normal) * darken * 0.62, vec3(0.0), vec3(1.0)), 1.0);
}

// The stock's underside, DreamCarve's own (phase 7). Cut from one face
// it is drawn only for an eye under the bed, which a view that shows a
// model may be: a quad a cell at the bottom, as the tops are at their
// heights, and none where the cell is cut through; it is the material's
// colour, since no run cut it. Cut from both faces it is the bottom
// face: a quad a cell at the cell's underside, none where the cell is
// open, with walls of its own between cells (`vs_under_wall_x`,
// `vs_under_wall_y`), coloured and tinted as the top is, by the bottom
// side's runs and the bottom face's check.
@vertex
fn vs_bottom(@builtin(vertex_index) vertex: u32, @builtin(instance_index) row: u32) -> Varyings {
    let i = vertex / 6u;
    let c = corner(vertex);
    let cell = globals.size.x;
    let xy = on_board((f32(i) + c.x) * cell, (f32(row) + c.y) * cell);
    var out: Varyings;
    out.world = vec3(xy, under_at(i32(i), i32(row)));
    out.cell = vec2(i, row);
    out.cut_cell = out.cell;
    out.face = vec3(0.0, 0.0, -1.0);
    out.clip = globals.view_proj * vec4(out.world, 1.0);
    if height_at(i32(i), i32(row)) <= THROUGH || !stands(i32(i), i32(row)) {
        out.clip = vec4(0.0, 0.0, 2.0, 1.0);
    }
    return out;
}

// The underside's wall on the edge between cells (edge - 1, row) and
// (edge, row), for a stock cut from both faces: where one cell's
// underside is higher than its neighbour's, the side of the neighbour's
// stock that the bottom side's cut left standing.
@vertex
fn vs_under_wall_x(@builtin(vertex_index) vertex: u32, @builtin(instance_index) row: u32) -> Varyings {
    let edge = i32(vertex / 6u);
    let c = corner(vertex);
    let cell = globals.size.x;
    let west = under_at(edge - 1, i32(row));
    let east = under_at(edge, i32(row));
    let wall = lower_wall(
        vec2(west, height_at(edge - 1, i32(row))),
        stands(edge - 1, i32(row)),
        vec2(east, height_at(edge, i32(row))),
        stands(edge, i32(row)),
    );
    let xy0 = on_board(f32(edge) * cell, f32(row) * cell);
    let xy1 = on_board(f32(edge) * cell, f32(row + 1u) * cell);
    var out: Varyings;
    out.world = vec3(mix(xy0, xy1, c.x), mix(wall.x, wall.y, c.y));
    // The wall is the side of the cell whose underside is the lower,
    // and faces the one cut higher, whose cut made it.
    let stock = select(edge, edge - 1, west < east);
    let cut = select(edge - 1, edge, west < east);
    let last = i32(globals.cells.x) - 1;
    out.cell = vec2(u32(clamp(stock, 0, last)), row);
    out.cut_cell = vec2(u32(clamp(cut, 0, last)), row);
    let is_step = (textureLoad(under_classes, vec2<i32>(clamp(edge - 1, 0, last), i32(row)), 0).r & EAST_STEP) != 0u;
    out.face = select(vec3(0.0), vec3(select(-1.0, 1.0, west < east), 0.0, 0.0), is_step);
    out.clip = globals.view_proj * vec4(out.world, 1.0);
    return out;
}

// The underside's wall on the edge between cells (i, edge - 1) and
// (i, edge).
@vertex
fn vs_under_wall_y(@builtin(vertex_index) vertex: u32, @builtin(instance_index) edge_index: u32) -> Varyings {
    let i = vertex / 6u;
    let edge = i32(edge_index);
    let c = corner(vertex);
    let cell = globals.size.x;
    let south = under_at(i32(i), edge - 1);
    let north = under_at(i32(i), edge);
    let wall = lower_wall(
        vec2(south, height_at(i32(i), edge - 1)),
        stands(i32(i), edge - 1),
        vec2(north, height_at(i32(i), edge)),
        stands(i32(i), edge),
    );
    let xy0 = on_board(f32(i) * cell, f32(edge) * cell);
    let xy1 = on_board(f32(i + 1u) * cell, f32(edge) * cell);
    var out: Varyings;
    out.world = vec3(mix(xy0, xy1, c.x), mix(wall.x, wall.y, c.y));
    let stock = select(edge, edge - 1, south < north);
    let cut = select(edge - 1, edge, south < north);
    let last = i32(globals.cells.y) - 1;
    out.cell = vec2(i, u32(clamp(stock, 0, last)));
    out.cut_cell = vec2(i, u32(clamp(cut, 0, last)));
    let is_step = (textureLoad(under_classes, vec2<i32>(i32(i), clamp(edge - 1, 0, last)), 0).r & NORTH_STEP) != 0u;
    out.face = select(vec3(0.0), vec3(0.0, select(-1.0, 1.0, south < north), 0.0), is_step);
    out.clip = globals.view_proj * vec4(out.world, 1.0);
    return out;
}

// The bottom face of a stock cut from both faces, lit and coloured as
// the top is. The rig is the top's seen in the bed, so the underside
// reads as the stock would lying turned over; depths are from the
// bottom face, which is the bed's height.
fn under_colour(in: Varyings) -> vec4<f32> {
    let at = vec2<i32>(in.cell);
    var normal = in.face;
    let flat_under = normal.z < -0.5;
    if dot(normal, normal) < 0.5 || flat_under {
        // The underside, or a riser inside a slope of it: the surface's
        // own normal, which looks down. The gradient is of the bottom
        // face's own height, which the underside's falls by.
        let g = textureLoad(under_gradients, at, 0).rg;
        normal = normalize(vec3(-g.x, -g.y, -1.0));
    }
    var colour = globals.stock.rgb;
    let owner = textureLoad(under_owners, vec2<i32>(in.cut_cell), 0).r;
    let depth = clamp(in.world.z / max(globals.size.y, 0.001), 0.0, 1.0);
    if owner != NO_OWNER {
        if globals.mode.x == 1u {
            colour = run_colours[min(owner, arrayLength(&run_colours) - 1u)].rgb;
        } else if globals.mode.x == 2u {
            let steps = i32(textureDimensions(ramp).x);
            let cut = clamp(in.world.z / max(globals.depth.x, 0.001), 0.0, 1.0);
            colour = textureLoad(ramp, vec2<i32>(min(i32(cut * f32(steps)), steps - 1), 0), 0).rgb;
        }
    }
    let flagged = textureLoad(under_classes, at, 0).r;
    if globals.mode.z != 0u && (flagged & GOUGE) != 0u {
        colour = mix(colour, globals.gouge.rgb, globals.gouge.a);
    } else if globals.mode.y != 0u && (flagged & UNCUT) != 0u {
        colour = mix(colour, globals.uncut.rgb, 0.6);
    }
    let is_step = dot(in.face, in.face) > 0.5 && !flat_under;
    let darken = select(1.0 - 0.12 * depth, 1.0, is_step);
    let seen = vec3(normal.x, normal.y, -normal.z);
    return vec4(clamp(colour * lit(seen) * darken * 0.62, vec3(0.0), vec3(1.0)), 1.0);
}

@fragment
fn fs_bottom(in: Varyings) -> @location(0) vec4<f32> {
    if two_faced() {
        return under_colour(in);
    }
    return vec4(clamp(globals.stock.rgb * lit(in.face) * 0.62, vec3(0.0), vec3(1.0)), 1.0);
}

// The underside's walls: only a stock cut from both faces has them.
@fragment
fn fs_under(in: Varyings) -> @location(0) vec4<f32> {
    return under_colour(in);
}

// The bed: a quad at the bottom, a margin wider than the board.
@vertex
fn vs_bed(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let c = corner(vertex);
    let margin = max(max(globals.size.z, globals.size.w) * 0.05, 10.0);
    let xy = mix(vec2(-margin), vec2(globals.size.z, globals.size.w) + margin, c);
    return globals.view_proj * vec4(xy, -0.02, 1.0);
}

@fragment
fn fs_bed() -> @location(0) vec4<f32> {
    return vec4(globals.bed.rgb, 1.0);
}
