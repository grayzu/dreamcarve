// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Simulate step without a window (phase 6 functional spec,
//! capabilities 107–124; `docs/specs/phase-6/design.md`, "dc-app"): the
//! job the shell hands its simulation worker and the bookkeeping round
//! it, the transport that plays a finished simulation, the 3D camera and
//! what the pointer is over, the data the renderer lights the stock
//! with, the tool's shape as triangles, the models' own triangles and
//! where each instance puts them, the step's rows and result as text, and its preferences.
//!
//! Everything here is a reader (S22): it takes the runs generation made
//! and the project as it stands, and gives nothing back to either. The
//! engine is `dc-sim`, reached through `dc_job::sim`.

mod camera;
mod job;
mod mat;
mod model;
mod prefs;
mod probe;
mod rows;
mod session;
mod shade;
mod side_view;
mod tool;
mod transport;
mod under;

pub use camera::{
    Box3, DISTANCE_RANGE_MM, FIT_MARGIN, FOV_Y_RAD, ORBIT_RAD_PER_PX, OrbitCamera, Ray, View3,
};
pub use job::{Bottom, Built, SimJob, SimResult, SimSettings, SimState, Simulation, execute};
pub use mat::{Mat4, Vec3};
pub use model::{
    DrawnModel, HEIGHTMAP_MESH_CELLS, drawn_key, drawn_models, heights_mesh, joined, model_place,
    model_surface, normal_map,
};
pub use prefs::{
    Colouring, Layers, STOCK_OPACITY_PERCENT, STOCK_OPACITY_STEP_PERCENT, SimPrefs, quality_name,
    quality_named,
};
pub use probe::{Hit, probe};
pub use rows::{
    GougeRow, Reached, Row, Rows, RunRow, TurnRow, UncutRow, checks_gouges, clock, facts_lines,
    facts_lines_on, gouge_lines, gouge_rows, gouge_rows_on, gouge_summary, readout, rows,
    side_heading, solid_lines, summary, summary_gouges, uncut_bounds, uncut_bounds_on, uncut_lines,
    uncut_rows, uncut_rows_on,
};
pub use session::{Blocked, SimSession};
pub use shade::{
    EAST_STEP, NORTH_STEP, SHALLOW_SLOPE_CELLS, SLOPE_CONTINUATION_RATIO, Shading, edge_is_step,
};
pub use side_view::SideView;
pub use tool::{
    CUT_LENGTH_DIAMETERS, SHANK_LENGTH_DIAMETERS, SHANK_RADIUS_RATIO, TURN_SEGMENTS, ToolMesh,
    ToolPart, ToolVertex, UNDERSIDE_STEPS, tool_mesh,
};
pub use transport::{FRAME_CELLS, OPENING_PLAY_S, Speed, Transport};
pub use under::Underside;
