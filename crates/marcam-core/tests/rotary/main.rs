//! The 4th axis: rotary and indexed operations, the bar, flowline and wall finishing. One test
//! binary: each file beside this one is a module of it, and a test is `<file>::<test>`
//! (`cargo test -p marcam-core --test rotary <file>::`). A new file here needs its `mod` line below
//! (`scripts/check-test-mods.mjs` says when one is missing).

#[path = "../common/mod.rs"]
mod common;
#[path = "../picked_strip/mod.rs"]
mod picked_strip;

mod a_window;
mod adaptive_pins;
mod bar_axis;
mod bar_pocket;
mod coverage;
mod faces_a_links;
mod feed_cap;
mod field_finish;
mod fillet_pencil;
mod finish;
mod finish_migration;
mod finish_slider;
mod flowline_budget;
mod flowline_cut_direction;
mod flowline_end_face_touch;
mod flowline_pass_spacing;
mod flowline_reach;
mod flowline_sides;
mod flowline_tip_lands;
mod flowline_wrap_end_faces;
mod flowline_wrap_y_offset;
mod indexed;
mod indexed_rough;
mod knurl_front;
mod lean;
mod leave_rotary;
mod order;
mod parting;
mod picked_contact;
mod rotary_adaptive_finish;
mod rotary_arcs;
mod rotary_deburr;
mod rotary_feed;
mod rotary_flowline;
mod rotary_offset;
mod rotary_parallel;
mod rotary_picked_body;
mod rotary_picked_strip;
mod rotary_pocket;
mod rotary_pocket_rest;
mod rotary_seam;
mod rotary_thread;
mod rotary_wall_coverage;
mod rotary_wall_leaning;
mod ruled_flank;
mod steep_rotary;
mod stock_shapes;
mod tapered;
mod two_sided_tolerance;
mod wall_descents;
mod wall_plunge_limit;
mod x_range;
