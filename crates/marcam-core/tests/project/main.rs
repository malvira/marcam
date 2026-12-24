//! Projects and programs: project files, picks, setups and stock, posts and NC files, the caches,
//! the simulation and the exact stock, time estimates. One test binary: each file beside this one
//! is a module of it, and a test is `<file>::<test>`
//! (`cargo test -p marcam-core --test project <file>::`). A new file here needs its `mod` line
//! below (`scripts/check-test-mods.mjs` says when one is missing).

#[path = "../common/mod.rs"]
mod common;
#[path = "../nc_check/mod.rs"]
mod nc_check;
#[path = "../op_parts/mod.rs"]
mod op_parts;

mod bites;
mod bundle;
mod canned_first;
mod carry;
mod carry_cache;
mod changer_fit;
mod check_cache;
mod controller_time;
mod cutting_data;
mod exact_block;
mod exact_grid;
mod exact_mesh;
mod feature_layer;
mod flip_wizard;
mod gcode_op;
mod import_nc;
mod index_cache;
mod kinematics;
mod left3d;
mod left3d_stock;
mod lookahead;
mod makera_downloads;
mod more_features;
mod nc_sanity_full;
mod orient;
mod pickables;
mod picks_moved;
mod plan_cache;
mod plan_cache_machine;
mod post_axis_map_arcs;
mod post_options;
mod post_unknown_r;
mod post_unknown_z3;
mod profile_input;
mod project_toml;
mod pvec;
mod rapid_voxels;
mod rapids_3d;
mod resolution;
mod scale;
mod setup_kind;
mod stock_file;
mod suggest;
mod surface_finish;
mod surface_pick;
mod threads;
mod timing;
mod tool_numbers;
mod wall_cells;
mod wcs;
mod zz_left3d;
