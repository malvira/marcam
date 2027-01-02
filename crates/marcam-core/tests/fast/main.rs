//! The fast gate's engine tests (`sh scripts/check.sh --fast` runs this binary, in release): the
//! goldens, export, gouge, collision and simulation tests, the NC checks and one regression test per
//! fixed bug. One test binary: each file beside this one is a module of it, and a test is
//! `<file>::<test>` (`cargo test -p marcam-core --test fast <file>::`). A new file here needs its
//! `mod` line below (`scripts/check-test-mods.mjs` says when one is missing).

#[path = "../common/mod.rs"]
mod common;
#[path = "../nc_check/mod.rs"]
mod nc_check;
#[path = "../picked_strip/mod.rs"]
mod picked_strip;

mod a_zero_pose;
mod circular_stepover;
mod collision;
mod coverage_meshes;
mod custom;
mod export;
mod export_apart;
mod flowline_picked_strict;
mod golden;
mod gouge25d;
mod gouge_touch;
mod in_process;
mod left_walls;
mod lowered_top;
mod nc_sanity;
mod plan_cache_prior;
mod plan_pins;
mod pocket_corner_clear;
mod post_full_position;
mod post_roundtrip;
mod probe_feature;
mod reader_fuzz;
mod replace_keep;
mod rest;
mod rest_warning;
mod rotary_deburr_picked;
mod rotary_parallel_links;
mod rotary_parallel_strict;
mod rotary_pocket_floor;
mod rotary_pocket_picked;
mod rotary_wall_picked;
mod rotary_wall_strict;
mod rough_flats;
mod rough_rapids;
mod sim;
mod studded_bar;
mod wall_body;
mod wall_budget;
