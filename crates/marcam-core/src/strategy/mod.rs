//! Toolpath strategies. Each one appends moves to a [`Builder`].

/// How far a hop between cuts (survey item 27, [`crate::job::Link::StayDown`]) goes above
/// what was cleared or the stock's top (mm).
pub const HOP: f64 = 1.0;

pub mod adaptive;
pub mod adaptive_finish;
pub mod bore;
pub mod contour_clear;
mod contour_walls;
pub mod custom;
pub mod edges;
pub mod engrave;
mod facing;
mod field_finish;
pub mod finish_links;
mod flank_chamfer;
pub mod flowline_reach;
mod flowline_slivers;
mod helical_knurl;
mod lean;
mod order;
pub mod outline;
pub mod parting;
pub mod pocket_floor;
mod rotary_deburr;
mod rotary_finish;
mod rotary_flank;
pub mod rotary_flowline;
mod rotary_pocket;
mod rotary_rough;
pub mod rotary_thread;
mod rotary_turning;
mod rotary_wall;
pub mod three_axis;
pub mod trace;

pub use field_finish::field_finish;
pub use flank_chamfer::flank_chamfer;
pub use helical_knurl::helical_knurl;
pub use parting::{
    bottom as parting_bottom, groove as parting_groove, parting, PartingTool, NECK as PARTING_NECK,
    NECK_MIN as PARTING_NECK_MIN, PLUNGE_MAX as PARTING_PLUNGE_MAX,
};
pub use rotary_deburr::{deburr_edges, rotary_deburr};
pub(crate) use rotary_finish::side_ball;
pub use rotary_finish::{rotary_finish, rotary_finish_on, rotary_finish_picked};
pub use rotary_flank::{rotary_flank, FlankReport};
pub use rotary_flowline::{rotary_flowline, rotary_flowline_sides, Beside};
pub use rotary_pocket::{check as rotary_pocket_check, rotary_pocket, PocketReport};
pub use rotary_rough::{rotary_rough, Bite, StockNear};
pub use rotary_thread::{rotary_thread, ThreadEnds};
pub use rotary_turning::rotary_turning;
pub(crate) use rotary_wall::x_sample;
pub use rotary_wall::{body_grow, rotary_wall, rotary_wall_offset};

use crate::toolpath::Builder;

/// Feed parameters shared by helical moves.
#[derive(Debug, Clone, Copy)]
pub struct HelixFeeds {
    pub feed: f64,
    pub plunge_cap: f64,
    pub segment_deg: f64,
}

/// Rotary helix from `x0` to `x1` with radius `rfun(x)`, advancing `step` along X per revolution.
/// A turns in `direction` (+1/-1). If `r_start` is given the tool ramps down to the profile over
/// one revolution at `x0`; then one full revolution at `x0`, the helix, and one at `x1`.
#[allow(clippy::too_many_arguments)]
pub fn helix(
    b: &mut Builder,
    x0: f64,
    x1: f64,
    rfun: &dyn Fn(f64) -> f64,
    step: f64,
    f: HelixFeeds,
    r_start: Option<f64>,
    direction: i32,
) {
    let dir = direction as f64;
    let seg = f.segment_deg;
    let n_rev = (360.0 / seg) as usize;
    if let Some(zs) = r_start {
        for i in 1..=n_rev {
            if crate::budget::over() {
                break;
            }
            let frac = i as f64 / n_rev as f64;
            let a = b.a + dir * seg;
            b.cut(x0, zs + (rfun(x0) - zs) * frac, a, f.feed, f.plunge_cap);
        }
    }
    for _ in 0..n_rev {
        let a = b.a + dir * seg;
        b.cut(x0, rfun(x0), a, f.feed, f.plunge_cap);
    }
    let len = (x1 - x0).abs();
    if len > 1e-9 {
        let n = ((len / step * 360.0 / seg).ceil() as usize).max(1);
        for i in 1..=n {
            if crate::budget::over() {
                break;
            }
            let x = x0 + (x1 - x0) * i as f64 / n as f64;
            let a = b.a + dir * 360.0 * len / step / n as f64;
            b.cut(x, rfun(x), a, f.feed, f.plunge_cap);
        }
    }
    for _ in 0..n_rev {
        let a = b.a + dir * seg;
        b.cut(x1, rfun(x1), a, f.feed, f.plunge_cap);
    }
}
