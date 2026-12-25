//! Rotary finishing on picks: the links between its pieces. A pass kept on the picked faces
//! ([`super::rotary_finish`]) is broken where the ball's side would stand against an unpicked
//! wall, and each break went up to the safe radius and came down at the plunge feed all the way
//! (Mar's impeller, circular rings: 443 breaks, 1.3 mm apart on the median, each a dive of 4 to
//! 10 mm at F60: 64 min of the op's 78). Most pieces are a fraction of a mm from the next one.
//!
//! The planned path is read for those lifts: a rapid up to the safe radius, rapids over, and
//! the plunge down to the next piece. Where the next piece is near (`GAP_MAX` of travel), the tool
//! goes up only to [`HOP`] above the highest of the part and the stock under the hop's path (the
//! ball swept over it), across at the pass's feed (the program check refuses a rapid in X or A
//! below the safe radius), and down by the plunge feed for the way down from there alone.
//! Where the hop is not clear (the shank or holder in the stock, the ball taking stock by rapid)
//! or the piece is far, the way in is [`super::flowline_reach::enter`]'s: the safe radius, a
//! rapid down to the lowest clear height above the piece's start, and the plunge from there.
//! Where that is not clear either, the planned moves stand.
//!
//! The stock is the bar as the operations before left it (`stock`, the radial map the holder and
//! shank check builds): the finish's own cuts only take more from it, so a hop clear of it is
//! clear of what is left when it comes. The part is the whole of it (`part`: the tool tip's
//! least radius over the part at an X and A, the ball swept over every face, picked or not), so a
//! link never goes through an unpicked face; the feed moves are the pass's own, and the dive goes
//! down the column over a point the pass reached (on the picks, clear of the walls beside).

use super::flowline_reach::{
    deepest, enter, grazes, stock_top, target, widened, Ctx, Pos, Skins, CUT_STEP, RAPID_MARGIN,
};
use crate::collision::ToolBody;
use crate::dropcutter::Cutter;
use crate::sim::{self, RadialMap};
use crate::toolpath::{Move, Toolpath};

/// The hop's clearance over the highest of the part and the stock under its path (mm).
pub const HOP: f64 = 0.75;
/// The most travel (X plus the turn at the tool's radius, mm) between two pieces that is a hop.
pub const GAP_MAX: f64 = 8.0;
/// Points the hop's path is tested at are this far apart (mm).
const STEP: f64 = 0.2;
/// Heights tried over the highest point, in turn (mm): `HOP` and these more.
const MORE: [f64; 5] = [0.0, 0.5, 1.0, 2.0, 4.0];

/// The bar: its radius and X extent, as `contact_radial` takes it.
type Bar = (f64, f64, f64);

/// What the links did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Links {
    /// Lifts made a low hop and a short dive.
    pub hops: usize,
    /// Lifts that went to the safe radius, down to a low height over the piece and in from there.
    pub ways_in: usize,
    /// Lifts left as planned (no clear way found).
    pub kept: usize,
    /// Anything of the path changed.
    pub changed: bool,
}

/// The moves from `i` that are a way in: rapids (the first up to `safe_r`, none below it) then
/// the plunge to the piece. The index of the plunge.
fn way_in(moves: &[Move], i: usize, safe_r: f64) -> Option<usize> {
    let at_safe = |r: Option<f64>| r.is_some_and(|r| (r - safe_r).abs() < 1e-6);
    match moves.get(i) {
        Some(Move::Rapid { r, .. }) if at_safe(*r) => {}
        _ => return None,
    }
    let mut j = i;
    loop {
        match moves.get(j)? {
            Move::Rapid { r, .. } if r.is_none() || at_safe(*r) => j += 1,
            Move::Plunge { r, .. } if *r < safe_r - 1e-6 => return Some(j),
            _ => return None,
        }
    }
}

/// `moves` (one finish's, the tool `tool` loaded before them, `start`: where it stands, X, radius
/// and A) with each way in made a low hop where it can: see the module. `stock` is the bar as the
/// operations before left it (`bar`: its radius and X extent as [`crate::collision::contact_radial`]
/// takes it), `part(x, a)` the least radius the tool's tip has there over the whole part (leave
/// included). `r_out`: the outermost radius of the part and the stock, for the spacing of the samples
/// along a hop (0.2 mm there). While the tool is offset in Y (`Move::YOffset`) the lifts stand as
/// planned: the shank and holder are checked over the axis, and the machine has them off it.
#[allow(clippy::too_many_arguments)]
pub fn link_pieces(
    moves: &[Move],
    start: Option<(f64, f64, f64)>,
    stock: &mut RadialMap,
    bar: (f64, f64, f64),
    tool: u32,
    cutter: &Cutter,
    body: &ToolBody,
    safe_r: f64,
    (feed, plunge_feed): (f64, f64),
    r_out: f64,
    part: &dyn Fn(f64, f64) -> f64,
    mk: &dyn Fn(Vec<Move>) -> Toolpath,
) -> (Vec<Move>, Links) {
    let pose = moves.iter().any(|m| matches!(m, Move::Pose { .. }));
    let cx = Ctx {
        tool,
        pose,
        cutter,
        flutes: body.flute_length,
        plunge_feed,
        mk,
    };
    let mut rep = Links::default();
    let mut actual = start.map(|(x, r, a)| Pos { t: [x, 0.0, r], a });
    let fat = widened(cutter, RAPID_MARGIN);
    let mut scratch = stock.clone();
    let mut out: Vec<Move> = Vec::with_capacity(moves.len() + 64);
    let mut i = 0;
    let mut y_off = false;
    while i < moves.len() {
        let planned = actual;
        if let Move::YOffset { y, .. } = &moves[i] {
            y_off = y.abs() > 1e-9;
        }
        let Some(k) = (!pose).then(|| way_in(moves, i, safe_r)).flatten() else {
            if let Some((to, _)) = target(&moves[i], actual) {
                actual = Some(to);
            }
            out.push(moves[i].clone());
            i += 1;
            continue;
        };
        // (where the rapids over take the tool, and where the plunge ends)
        let mut over = planned;
        for m in &moves[i..k] {
            if let Some((to, _)) = target(m, over) {
                over = Some(to);
            }
        }
        let Some((goal, _)) = over.and_then(|o| target(&moves[k], Some(o))) else {
            out.extend(moves[i..=k].iter().cloned());
            i = k + 1;
            continue;
        };
        if y_off {
            out.extend(moves[i..=k].iter().cloned());
            actual = Some(goal);
            i = k + 1;
            continue;
        }
        let from = planned;
        let mut done = false;
        if let Some(p) = from.filter(|p| p.t[2] < safe_r - 1e-6) {
            let gap = (goal.t[0] - p.t[0]).abs()
                + p.t[2].max(goal.t[2]) * (goal.a - p.a).abs().to_radians();
            if gap <= GAP_MAX {
                done = hop(
                    &cx,
                    (stock, &mut scratch, &fat, &mut Skins::none()),
                    (bar, body, part),
                    (p, goal),
                    (feed, r_out),
                    &mut out,
                );
                if done {
                    rep.hops += 1;
                }
            }
        }
        if !done {
            let mut r = crate::strategy::flowline_reach::Reach::default();
            if enter(
                &cx,
                (stock, &mut scratch, &fat, &mut Skins::none()),
                (bar, body, safe_r),
                (goal, RAPID_MARGIN),
                (&mut out, &mut actual, &mut r),
            ) {
                rep.ways_in += 1;
                done = true;
            } else {
                // (the lift `enter` made first stands; the planned moves go on from the top)
                rep.kept += 1;
                out.extend(moves[i..=k].iter().cloned());
            }
        }
        if done {
            rep.changed = true;
        }
        actual = Some(goal);
        i = k + 1;
    }
    (out, rep)
}

/// The hop from `p` (a cut's end) to over `goal` and down: pushed to `out`, the stock cut by the
/// dive, if every part of it is clear. The height is the highest point of the part and the stock
/// under the ball along the path, `HOP` more, tried higher (to `MORE`'s last) where it is not
/// clear.
fn hop(
    cx: &Ctx<'_>,
    (stock, scratch, fat): (&mut RadialMap, &mut RadialMap, &Cutter),
    (bar, body, part): (Bar, &ToolBody, &dyn Fn(f64, f64) -> f64),
    (p, goal): (Pos, Pos),
    (feed, r_out): (f64, f64),
    out: &mut Vec<Move>,
) -> bool {
    // (the path across, sampled: the highest part and stock under the ball on it)
    // (spaced 0.2 mm at the outermost radius: a thin crest high on the part is not stepped over)
    let travel = (goal.t[0] - p.t[0]).abs()
        + r_out.max(p.t[2]).max(goal.t[2]) * (goal.a - p.a).abs().to_radians();
    let n = ((travel / STEP).ceil() as usize).max(1);
    let mut top = f64::MIN;
    for k in 0..=n {
        let t = k as f64 / n as f64;
        let (x, a) = (p.t[0] + (goal.t[0] - p.t[0]) * t, p.a + (goal.a - p.a) * t);
        top = top.max(part(x, a));
        let at = Pos {
            t: [x, 0.0, 0.0],
            a,
        };
        top = top.max(stock_top(stock, at, fat.radius()));
    }
    for more in MORE {
        let z = top + HOP + more;
        if z <= p.t[2].max(goal.t[2]) {
            continue;
        }
        let up = Pos {
            t: [p.t[0], 0.0, z],
            a: p.a,
        };
        let over = Pos {
            t: [goal.t[0], 0.0, z],
            a: goal.a,
        };
        // (across at the pass's feed, not by rapid: a rapid moving X or A below the safe radius is
        // what the program check refuses; tested as the rapid it would be, the ball wider)
        let m_up = Move::Rapid {
            x: None,
            r: Some(z),
            a: None,
        };
        let m_test = Move::Rapid {
            x: Some(goal.t[0]),
            r: None,
            a: Some(goal.a),
        };
        let m_over = Move::Cut {
            x: goal.t[0],
            r: z,
            a: goal.a,
            feed,
            plunge_cap: cx.plunge_feed,
        };
        let m_down = Move::Plunge {
            r: goal.t[2],
            feed: cx.plunge_feed,
        };
        let (Some(s_over), Some(s_down)) = (cx.seg(up, &m_test), cx.seg(over, &m_down)) else {
            return false;
        };
        // (across: the shank and holder clear of the stock, the wide ball taking none of it;
        // down: the shank and holder clear all the way)
        if deepest(stock, bar, body, &s_over).is_some()
            || grazes(scratch, stock, &s_over, fat)
            || deepest(stock, bar, body, &s_down).is_some()
        {
            continue;
        }
        out.push(m_up);
        out.push(m_over);
        out.push(m_down);
        sim::apply_segment(stock, &s_down, Some(cx.cutter), CUT_STEP);
        return true;
    }
    false
}
