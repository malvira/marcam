//! 3-axis operations on a vise: pockets, contours, drilling, engraving, 3D roughing and finishing.
//! One test binary: each file beside this one is a module of it, and a test is `<file>::<test>`
//! (`cargo test -p marcam-core --test vise <file>::`). A new file here needs its `mod` line below
//! (`scripts/check-test-mods.mjs` says when one is missing).

#[path = "../common/mod.rs"]
mod common;
#[path = "../op_parts/mod.rs"]
mod op_parts;

mod adaptive;
mod adaptive_finish;
mod area;
mod bore;
mod boundary_offset;
mod bullnose;
mod coast;
mod contour_clear;
mod contour_corners;
mod contour_passes;
mod contour_tabs;
mod contour_walls;
mod corner_arcs;
mod corner_relief;
mod corner_rest;
mod cusp_levels;
mod deburr3d;
mod descents;
mod drill_extras;
mod drill_peck;
mod edges;
mod engrave;
mod faces;
mod feed_guard;
mod feed_schedule;
mod finish_test;
mod flats;
mod font_text;
mod holding;
mod hole_order;
mod jaw_orient;
mod jaws;
mod leads;
mod leave;
mod linking;
mod outline;
mod passes;
mod pick_check_rough3d;
mod pocket;
mod pocket_floor;
mod pocket_open;
mod projected_engrave;
mod ramp;
mod relief;
mod rest_levels;
mod rest_pocket;
mod ridge_gouge;
mod rings;
mod rough_edge;
mod rough_kiri;
mod roughness;
mod round_finish;
mod setup_tabs;
mod short_links;
mod skip_flats;
mod slot_feed;
mod smoothing;
mod steep_core_corners;
mod steep_finish;
mod steep_shallow;
mod thin_walls;
mod thread_boss_room;
mod three_axis;
mod tool_sequence;
mod trace;
mod trochoidal;
mod vcarve_inlay;
mod waterline;
