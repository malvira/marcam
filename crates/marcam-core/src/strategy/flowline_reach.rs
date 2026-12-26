//! Rotary flowline's flute reach: its finished path with the moves left out where the tool's
//! shank or holder would go into the stock the operations before it left (a 2 mm ball with 6 mm
//! of flutes down a channel deeper than that: its 3.2 mm shank 0.3 mm into the blade stock the
//! roughing left beside the passes). The moves are the others' as they are: a pass is broken
//! where the tool cannot reach, the tool goes up to the safe radius and comes down again where
//! it can. What is left stands uncut, as the other finishes leave what their flutes cannot
//! reach.

use super::flowline_slivers::Slivers;
use super::rotary_wall::upright;
use crate::collision::{contact_radial, ray_top, Contact, ToolBody};
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::sim::{self, RadialMap, Segment};
use crate::toolpath::{Move, PassKind, PassSpan, Toolpath};
use std::collections::HashSet;

/// Tool positions checked along a move are at most this far apart (mm).
const CHECK: f64 = 0.25;
/// Stamps of the cut stock are this far apart (mm), as the holder and shank check cuts it.
pub(super) const CUT_STEP: f64 = 0.4;
/// The tool comes down from this far above where a pass starts again (mm), as the passes' own
/// entries do.
const ABOVE: f64 = 0.5;
/// Heights above the tip the tool may come down to by rapid, lowest first (mm).
const HOVER: [f64; 8] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 10.0];

/// The ball is this much wider where a rapid is tested, and the way in stops rapiding this far
/// over where it starts, unless the lead-in says otherwise (mm).
pub(super) const RAPID_MARGIN: f64 = 0.5;

/// The comments the flowline puts round its fillet pencil passes, to tell them from the others:
/// they come out of the path here ([`keep_shank_clear_with`]), as they were never in it.
pub const PENCIL_ON: &str = "marcam:fillet-pencil";
/// See [`PENCIL_ON`].
pub const PENCIL_OFF: &str = "marcam:fillet-pencil-end";
/// The comments the flowline puts round its edge-wrap levels, as [`PENCIL_ON`] round the pencil
/// passes: they tell the levels from the other passes ([`take_markers`]) and come out too.
pub const WRAP_ON: &str = "marcam:edge-wrap";
/// See [`WRAP_ON`].
pub const WRAP_OFF: &str = "marcam:edge-wrap-end";

/// The lead-in of a way in (mm): how far over where the pass comes onto the stock the rapid
/// stops and the feed begins, and how much wider than the ball a rapid down to it is tested (the
/// simulations that judge it have cells and stamps of their own). The pencil passes' own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeadIn {
    pub general: f64,
    pub pencil: f64,
}

impl Default for LeadIn {
    /// As it was before it was a parameter: 0.5 mm everywhere.
    fn default() -> Self {
        LeadIn {
            general: RAPID_MARGIN,
            pencil: RAPID_MARGIN,
        }
    }
}

/// The stock before a flowline as it was made: the bar as it came (on the grid of the stock
/// map the flowline is tested on) and the moves before (the operations before, and the
/// program's moves before the flowline), as segments with the cutter of each (None: not cut).
/// The way in's rapids are tested on the stock these leave at a finer grain than the map's
/// (`flowline_slivers`): stock narrower than a cell between two cuts, which the map reads as
/// cut, is there.
#[derive(Debug, Clone)]
pub struct Before {
    pub stock: RadialMap,
    pub segs: Vec<Segment>,
    pub cutters: Vec<Option<Cutter>>,
}

impl Before {
    /// The bar `stock` cut by the toolpaths `prior` in order (`cutter_for`: each tool's cutter),
    /// with the moves; the stock map as the holder and shank check has it (0.4 mm stamps).
    pub fn cut(
        stock: RadialMap,
        prior: &[Toolpath],
        cutter_for: &dyn Fn(u32) -> Option<Cutter>,
    ) -> (RadialMap, Before) {
        let segs = sim::segments(prior);
        let cutters: Vec<Option<Cutter>> =
            segs.iter().map(|s| s.tool.and_then(cutter_for)).collect();
        let mut map = stock.clone();
        for (s, c) in segs.iter().zip(&cutters) {
            sim::apply_segment(&mut map, s, c.as_ref(), CUT_STEP);
        }
        (
            map,
            Before {
                stock,
                segs,
                cutters,
            },
        )
    }
}

/// What the pass left out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reach {
    /// Cutting moves left out where the tool's shank or holder would go into the stock.
    pub dropped: usize,
    /// Cutting moves left out for want of a way down to their start that is clear of it.
    pub no_way_in: usize,
    /// Ways in saved: short pieces cut on from the one before them (see [`SHORT_SHARE`]).
    pub merged: usize,
    /// Anything of the path changed (moves left out, a way in, an absolute move for a partial one).
    pub changed: bool,
    /// The deepest the shank would have gone into the stock (mm).
    pub shank: f64,
    /// The deepest the holder would have gone into it (mm).
    pub holder: f64,
}

/// A piece the moves left out make (a way in of its own, and the cuts after it until the tool
/// goes up again or a move is left out) is short where those cuts together are shorter than this
/// share of the way in's plunge (at the plunge feed) and than the ball's radius: it takes longer
/// to come down to than to cut. A short piece that starts within [`MERGE_GAP`] of where a short
/// piece before it ends is cut on from there, at the feed, and needs no way in of its own (Mar's
/// impeller-13 with Wrap the blades' end faces: the 1 mm ball's flowline had 20 pieces of one move
/// each, 0.03 mm round the axis after a 4 mm plunge at F60, 4 a blade side by side on the hub's
/// floor). A short piece is never left out: its plunge is what finishes the part under it.
pub const SHORT_SHARE: f64 = 0.25;
/// How near (a share of the ball's radius) a short piece starts to where the one it is cut on from
/// ends, as `travel` measures it (the tip's way along X, Y and Z and round the axis at its radius;
/// not the exact distance between two poses turned to face a wall on blade sides). The link is a
/// straight feed move between two tool positions of the path, each where the planned path had it;
/// where the part curves between them with a radius `R`, it goes into it no more than about
/// `d * d / (8 * R)` for a link `d` long (0.0001 mm for the 0.05 mm of a 1 mm ball over a hub of
/// radius 2.6), as the passes' own moves between their points do.
pub const MERGE_GAP: f64 = 0.1;
/// Rounds of the moves at most after the first, each with the short pieces cut on from the ones
/// before them; one whose shank would meet the stock where it now comes is cut where it was.
const MERGE_ROUNDS: usize = 3;

/// A piece of the path made by a way in (see [`SHORT_SHARE`]): the moves it is made of (their
/// index; the first the one the way in was made for), its plunge, its cuts' length (mm), where
/// the way in brought the tool and where the piece ends, and whether the way in came down to the
/// end of its first move (a plunge straight down).
struct Piece {
    moves: Vec<usize>,
    dive: f64,
    cut: f64,
    start: Pos,
    end: Pos,
    first_down: bool,
}

impl Piece {
    fn is_short(&self, radius: f64) -> bool {
        self.cut < SHORT_SHARE * self.dive && self.cut < radius
    }
}

/// The short pieces cut on from others: by the last move of the piece each chain starts from, the
/// pieces cut on from it in turn (their index in the first round's pieces); and their moves, not
/// made where they were.
#[derive(Default)]
struct Merges {
    after: std::collections::BTreeMap<usize, Vec<usize>>,
    moved: HashSet<usize>,
}

impl Merges {
    /// The chains of short pieces in `pieces` (in the order of the path): each short piece
    /// joins the first chain ending within [`MERGE_GAP`] of its start, else starts one.
    ///
    /// Only within one stretch between the comments that mark the pencil passes and the
    /// edge-wrap levels (`span`: each move's stretch), so that no move cut on crosses one: a
    /// piece whose first and last moves lie in different stretches (a pass that goes on into
    /// its pencil with no way in between) neither joins a chain nor starts one, since cut on it
    /// would be written before the comment and its pencil moves read as ordinary passes. A piece
    /// that is only its way in (a plunge straight down, no cut after it) starts none: its head
    /// would never be made as a cut, and the chain would always break.
    fn of(pieces: &[Piece], radius: f64, span: &[usize]) -> Merges {
        let gap = MERGE_GAP * radius;
        let mut chains: Vec<(usize, Vec<usize>, Pos, usize)> = Vec::new();
        for (i, p) in pieces.iter().enumerate() {
            if !p.is_short(radius) {
                continue;
            }
            let sp = span[p.moves[0]];
            if p.moves.last().is_some_and(|&l| span[l] != sp) {
                continue;
            }
            match chains
                .iter_mut()
                .find(|c| c.3 == sp && travel(c.2, p.start) <= gap)
            {
                Some(c) => {
                    c.1.push(i);
                    c.2 = p.end;
                }
                None if p.first_down && p.moves.len() == 1 => {}
                None => chains.push((i, Vec::new(), p.end, sp)),
            }
        }
        let mut m = Merges::default();
        for (head, rest, _, _) in chains {
            if let (false, Some(&last)) = (rest.is_empty(), pieces[head].moves.last()) {
                m.after.insert(last, rest);
            }
        }
        m.find_moved(pieces);
        m
    }

    /// `moved` again from `after`.
    fn find_moved(&mut self, pieces: &[Piece]) {
        self.moved = self
            .after
            .values()
            .flatten()
            .flat_map(|&i| pieces[i].moves.iter().copied())
            .collect();
    }
}

/// The feed of a cutting move, if it has one, and its plunge cap.
fn feed_of(m: &Move) -> Option<(f64, f64)> {
    match *m {
        Move::Cut {
            feed, plunge_cap, ..
        } => Some((feed, plunge_cap)),
        Move::Pose { feed, .. } => feed.map(|f| (f, f)),
        _ => None,
    }
}

/// How far the tip goes over the part from `p` to `q`: along X, Y and Z, and round the axis at
/// its radius.
fn travel(p: Pos, q: Pos) -> f64 {
    let r = 0.5 * (p.t[1].dhypot(p.t[2]) + q.t[1].dhypot(q.t[2]));
    let arc = r * (q.a - p.a).to_radians();
    let d2: f64 = (0..3).map(|i| (q.t[i] - p.t[i]).powi(2)).sum();
    (d2 + arc * arc).sqrt()
}

/// A tool tip, machine X, Y, Z, and the rotary axis's A (degrees).
#[derive(Clone, Copy, Debug)]
pub(super) struct Pos {
    pub(super) t: [f64; 3],
    pub(super) a: f64,
}

impl Pos {
    pub(super) fn same(&self, o: &Pos) -> bool {
        let da = (self.a - o.a).rem_euclid(360.0);
        self.t.iter().zip(&o.t).all(|(p, q)| (p - q).abs() < 1e-6) && da.min(360.0 - da) < 1e-6
    }
}

/// Where a move takes the tool (from where it is), and whether it cuts.
pub(super) fn target(m: &Move, cur: Option<Pos>) -> Option<(Pos, bool)> {
    match *m {
        Move::Pose { tip, axis, feed } => {
            let a = crate::kinematics::solve_a(axis, cur.map_or(0.0, |c| c.a)).ok()?;
            Some((
                Pos {
                    t: crate::kinematics::to_machine(tip, a),
                    a,
                },
                feed.is_some(),
            ))
        }
        Move::Rapid { x, r, a } => {
            let c = cur?;
            Some((
                Pos {
                    t: [x.unwrap_or(c.t[0]), c.t[1], r.unwrap_or(c.t[2])],
                    a: a.unwrap_or(c.a),
                },
                false,
            ))
        }
        Move::Plunge { r, .. } => {
            let c = cur?;
            Some((
                Pos {
                    t: [c.t[0], c.t[1], r],
                    a: c.a,
                },
                true,
            ))
        }
        Move::Cut { x, r, a, .. } => {
            let c = cur?;
            Some((
                Pos {
                    t: [x, c.t[1], r],
                    a,
                },
                true,
            ))
        }
        _ => None,
    }
}

/// The tool at `p` as a move: a general pose, or the rotary axes' (a tool over the axis).
pub(super) fn go(pose: bool, p: Pos, plunge: Option<f64>) -> Move {
    if pose {
        upright(p.t[0], p.t[1], p.t[2], p.a, plunge)
    } else if let Some(feed) = plunge {
        Move::Plunge { r: p.t[2], feed }
    } else {
        Move::Rapid {
            x: Some(p.t[0]),
            r: Some(p.t[2]),
            a: Some(p.a),
        }
    }
}

/// The tool's tip and A at the two ends of a segment: machine X, Y, Z and the rotary axis's A.
type Ends = (([f64; 3], f64), ([f64; 3], f64));

fn ends(seg: &Segment) -> Ends {
    let at = |p: [f64; 3]| match seg.index_a {
        Some(a) => (p, a),
        None => ([p[0], 0.0, p[1]], p[2]),
    };
    let q = at(seg.to);
    let p = seg.from.map_or(q, at);
    ((p.0, seg.a_from.unwrap_or(p.1)), q)
}

/// How deep the tool's body goes into `stock` along a segment, and which part, if it does.
pub(super) fn deepest(
    stock: &RadialMap,
    bar: (f64, f64, f64),
    body: &ToolBody,
    seg: &Segment,
) -> Option<(Contact, f64)> {
    let ((p, ap), (q, aq)) = ends(seg);
    // (the turn at the radius the tip is at, as the simulation's own length of a move)
    let arc = 0.5 * (p[1].dhypot(p[2]) + q[1].dhypot(q[2])) * (aq - ap).to_radians().abs();
    let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2))
        .sqrt()
        .max(arc);
    let n = ((len / CHECK).ceil() as usize).max(1);
    let mut worst: Option<(Contact, f64)> = None;
    for k in 0..=n {
        let t = k as f64 / n as f64;
        let tip = [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t);
        let a = ap + (aq - ap) * t;
        if let Some((c, d)) = contact_radial(stock, bar, tip, a, body) {
            if worst.is_none_or(|(_, w)| d > w) {
                worst = Some((c, d));
            }
        }
    }
    worst
}

/// What is needed to test and apply moves one at a time.
pub(super) struct Ctx<'a> {
    pub(super) tool: u32,
    pub(super) pose: bool,
    pub(super) cutter: &'a Cutter,
    /// The tool's flutes: a lift that takes stock goes up this far at the plunge feed.
    pub(super) flutes: f64,
    pub(super) plunge_feed: f64,
    pub(super) mk: &'a dyn Fn(Vec<Move>) -> Toolpath,
}

impl Ctx<'_> {
    /// The segment of `m` made from `from` (as a rapid before it).
    pub(super) fn seg(&self, from: Pos, m: &Move) -> Option<Segment> {
        let tp = (self.mk)(vec![
            Move::ToolChange {
                tool: self.tool,
                rpm: 0,
            },
            go(self.pose, from, None),
            m.clone(),
        ]);
        sim::segments(std::slice::from_ref(&tp)).pop()
    }
}

/// The path of `moves` (one flowline's, the tool `tool` loaded before them) with the cutting
/// moves left out whose tool body (`body`) would go into `stock` (the bar as the operations
/// before left it, `bar` its radius and X extent as [`contact_radial`] takes it), each one
/// tested on the stock the moves kept before it have cut. Where a stretch is left out the tool
/// goes up to `safe_r`, and comes down again to the next move kept (a way in, see below); a move
/// with no way in that is clear is left out too. `start`: where the tool stands before `moves`
/// (X, radius, A) if known. `mk` makes a toolpath of some moves.
///
/// A rapid down to below `safe_r` that takes stock with the ball wider is left out the same way
/// (a pass's entry rapid, to just over where it starts, may graze the stock a pass beside it
/// left), and the path is tested for them whether or not a move is left out for the shank.
///
/// The way in comes down over the move's start from `safe_r` by rapid to the lowest height
/// (the lead-in, then `HOVER`, above the start) where the rapid, with the ball the lead-in wider
/// (see [`LeadIn`]), takes no stock and the shank
/// and holder are clear, and from there at `plunge_feed`: the ball cutting on the way down is as
/// the passes' own entries do it, the shank and holder clear all the way.
#[allow(clippy::too_many_arguments)]
pub fn keep_shank_clear(
    moves: &[Move],
    start: Option<(f64, f64, f64)>,
    stock: &mut RadialMap,
    bar: (f64, f64, f64),
    tool: u32,
    cutter: &Cutter,
    body: &ToolBody,
    safe_r: f64,
    plunge_feed: f64,
    mk: &dyn Fn(Vec<Move>) -> Toolpath,
) -> (Vec<Move>, Reach) {
    keep_shank_clear_with(
        moves,
        start,
        stock,
        bar,
        tool,
        cutter,
        body,
        safe_r,
        plunge_feed,
        LeadIn::default(),
        None,
        mk,
    )
}

/// [`keep_shank_clear`] with the lead-ins of the ways in (see [`LeadIn`]); the pencil passes'
/// are those between the [`PENCIL_ON`] and [`PENCIL_OFF`] comments, which are taken out.
/// `before`: the bar as it came and the moves that made `stock` of it (see [`Before`]); None:
/// the fine test still runs, on `stock` as it is, at its grain, for the stock before the flowline
/// (a cell cut at its edges but not its centre is read as whole, so a rapid may be raised that
/// need not be; the stock between the flowline's own cuts is still found).
#[allow(clippy::too_many_arguments)]
pub fn keep_shank_clear_with(
    moves: &[Move],
    start: Option<(f64, f64, f64)>,
    stock: &mut RadialMap,
    bar: (f64, f64, f64),
    tool: u32,
    cutter: &Cutter,
    body: &ToolBody,
    safe_r: f64,
    plunge_feed: f64,
    lead: LeadIn,
    before: Option<&Before>,
    mk: &dyn Fn(Vec<Move>) -> Toolpath,
) -> (Vec<Move>, Reach) {
    let (mut out, rep) = keep_shank_clear_marked(
        moves,
        start,
        stock,
        bar,
        tool,
        cutter,
        body,
        safe_r,
        plunge_feed,
        lead,
        before,
        mk,
    );
    out.retain(|m| !is_marker(m));
    (out, rep)
}

/// [`keep_shank_clear_with`], the comments that mark the pencil passes and the edge-wrap levels
/// left in where they stand in the path made: [`take_markers`] takes them out.
#[allow(clippy::too_many_arguments)]
pub fn keep_shank_clear_marked(
    moves: &[Move],
    start: Option<(f64, f64, f64)>,
    stock: &mut RadialMap,
    bar: (f64, f64, f64),
    tool: u32,
    cutter: &Cutter,
    body: &ToolBody,
    safe_r: f64,
    plunge_feed: f64,
    lead: LeadIn,
    before: Option<&Before>,
    mk: &dyn Fn(Vec<Move>) -> Toolpath,
) -> (Vec<Move>, Reach) {
    clear_inner(
        moves,
        start,
        stock,
        bar,
        tool,
        cutter,
        body,
        safe_r,
        plunge_feed,
        lead,
        before,
        mk,
    )
}

/// Whether `m` is one of the comments that mark the pencil passes or the edge-wrap levels.
pub fn is_marker(m: &Move) -> bool {
    matches!(m, Move::Comment { text }
        if text == PENCIL_ON || text == PENCIL_OFF || text == WRAP_ON || text == WRAP_OFF)
}

/// An operation's moves (after its marker) without the comments that mark its pencil passes
/// and edge-wrap levels, and the stretches they marked as [`PassSpan`]s of operation `op`
/// (counted as [`PassSpan`] counts: comments and stops are not).
pub fn take_markers(moves: &[Move], op: u32) -> (Vec<Move>, Vec<PassSpan>) {
    let mut out = Vec::with_capacity(moves.len());
    let mut spans = Vec::new();
    let mut open: Option<(PassKind, u32)> = None;
    let mut n = 0u32;
    for m in moves {
        if let Move::Comment { text } = m {
            let kind = match text.as_str() {
                PENCIL_ON | PENCIL_OFF => Some(PassKind::FilletPencil),
                WRAP_ON | WRAP_OFF => Some(PassKind::EdgeWrap),
                _ => None,
            };
            if let Some(kind) = kind {
                if let Some((k, from)) = open.take() {
                    if n > from {
                        spans.push(PassSpan {
                            op,
                            kind: k,
                            from,
                            to: n,
                        });
                    }
                }
                if text == PENCIL_ON || text == WRAP_ON {
                    open = Some((kind, n));
                }
                continue;
            }
        }
        if !matches!(m, Move::Comment { .. } | Move::Stop { .. }) {
            n += 1;
        }
        out.push(m.clone());
    }
    (out, spans)
}

#[allow(clippy::too_many_arguments)]
fn clear_inner(
    moves: &[Move],
    start: Option<(f64, f64, f64)>,
    stock: &mut RadialMap,
    bar: (f64, f64, f64),
    tool: u32,
    cutter: &Cutter,
    body: &ToolBody,
    safe_r: f64,
    plunge_feed: f64,
    lead: LeadIn,
    before: Option<&Before>,
    mk: &dyn Fn(Vec<Move>) -> Toolpath,
) -> (Vec<Move>, Reach) {
    // (which moves are a pencil pass's)
    let mut on = false;
    let pencil: Vec<bool> = moves
        .iter()
        .map(|m| {
            if let Move::Comment { text } = m {
                if text == PENCIL_ON {
                    on = true;
                } else if text == PENCIL_OFF {
                    on = false;
                }
            }
            on
        })
        .collect();
    debug_assert!(!on, "a fillet pencil comment is left open");
    let lead_of = |k: usize| if pencil[k] { lead.pencil } else { lead.general };
    let pose = moves.iter().any(|m| matches!(m, Move::Pose { .. }));
    let cx = Ctx {
        tool,
        pose,
        cutter,
        flutes: body.flute_length,
        plunge_feed,
        mk,
    };
    let at = start.map(|(x, r, a)| Pos { t: [x, 0.0, r], a });
    // (the whole path as segments, once: the moves that make one, by index)
    let skip = 1 + usize::from(at.is_some());
    let mut all = vec![Move::ToolChange { tool, rpm: 0 }];
    if let Some(p) = at {
        all.push(go(pose, p, None));
    }
    all.extend(moves.iter().cloned());
    let segs = sim::segments(std::slice::from_ref(&mk(all)));
    let mut seg_of: Vec<Option<usize>> = vec![None; moves.len()];
    for (si, s) in segs.iter().enumerate() {
        if let Some(k) = s.move_index.checked_sub(skip).filter(|&k| k < moves.len()) {
            seg_of[k] = Some(si);
        }
    }
    // (what each move is: where it goes, and whether it is tested: a cut, or a rapid down)
    let mut kinds: Vec<Option<(Pos, Option<Pos>, bool)>> = Vec::with_capacity(moves.len());
    let mut planned = at;
    for m in moves {
        kinds.push(target(m, planned).map(|(to, cuts)| {
            let from = planned.replace(to);
            (to, from, cuts)
        }));
    }
    let tested = |k: usize| {
        kinds[k].is_some_and(|(to, from, cuts)| from.is_some() && (cuts || to.t[2] < safe_r - 1e-6))
    };
    // (the stock only shrinks as the moves cut it: a move clear of the stock as the operations
    // before left it is clear of what is left when it comes, so only the others are tested one
    // by one; and a path with none is as it was)
    let todo: Vec<(usize, usize)> = (0..moves.len())
        .filter(|&k| tested(k))
        .filter_map(|k| seg_of[k].map(|s| (k, s)))
        .collect();
    let threads = sim::sim_threads(stock.grid.nx).max(1);
    let stock_ro: &RadialMap = stock;
    let clear = |c: &[(usize, usize)]| -> Vec<usize> {
        c.iter()
            .filter(|&&(_, s)| deepest(stock_ro, bar, body, &segs[s]).is_some())
            .map(|&(k, _)| k)
            .collect()
    };
    // (in batches, so that the plan's progress is told between them)
    let mut flagged: HashSet<usize> = HashSet::new();
    crate::step_span(Some((830, 900)));
    let batch = (todo.len() / 20).max(512);
    for (bi, chunk) in todo.chunks(batch).enumerate() {
        crate::phase_step("shank reach", bi * batch, todo.len());
        if threads <= 1 {
            flagged.extend(clear(chunk));
        } else {
            let per = chunk.len().div_ceil(threads).max(1);
            std::thread::scope(|sc| {
                let hs: Vec<_> = chunk
                    .chunks(per)
                    .map(|c| sc.spawn(move || clear(c)))
                    .collect();
                for h in hs {
                    flagged.extend(h.join().expect("a shank reach test thread"));
                }
            });
        }
    }
    // (a path with no move flagged and no rapid down is as it was)
    if flagged.is_empty() && !has_low_rapid(moves, start, safe_r) {
        return (moves.to_vec(), Reach::default());
    }
    // (the rapid's test, on a copy of the stock kept in step with it by the columns the test
    // touches)
    // (and the stock the map cannot hold: at the bar's end faces, and between cuts; made from
    // the stock as it is before the moves, kept apart)
    let start_map = stock.clone();
    let fats = (widened(cutter, lead.general), widened(cutter, lead.pencil));
    let fat_of = |k: usize| if pencil[k] { &fats.1 } else { &fats.0 };
    let up = |p: Pos| Pos {
        t: [p.t[0], p.t[1], safe_r],
        a: p.a,
    };
    // (one round of the moves, `stock` as it was before them, the short pieces in `merges` cut on
    // from the ones before them; the pieces it made, each a way in of its own; and the chains
    // broken, where a piece cut on would put the shank in the stock: the chain's head (as
    // `merges.after` has it) and how many of its pieces were cut on)
    type Round = (Vec<Move>, Reach, Vec<Piece>, Vec<(usize, usize)>);
    // (the progress is told in the first round only: the rounds after it would take it back)
    let round = |stock: &mut RadialMap, merges: &Merges, first_pieces: Option<&[Piece]>| -> Round {
        let mut rep = Reach::default();
        let mut scratch = stock.clone();
        let mut skins = Skins::of(&start_map, bar, before);
        let mut out: Vec<Move> = Vec::with_capacity(moves.len() + 64);
        // (where the tool stands as the path made so far has it)
        let mut actual = at;
        // (the end of a rapid down just left out, for the move straight down from it)
        let mut left_out_end: Option<Pos> = None;
        // (the pieces made: a way in of this pass's own and the cuts kept after it, until the tool
        // goes up or a move is left out; the last move with a position, and the last cut kept)
        let mut pieces: Vec<Piece> = Vec::new();
        let mut piece: Option<Piece> = None;
        let mut broken: Vec<(usize, usize)> = Vec::new();
        let mut fired: Vec<usize> = Vec::new();
        let (mut last_at, mut last_kept): (Option<usize>, Option<usize>) = (None, None);
        for (k, m) in moves.iter().enumerate() {
            if first_pieces.is_none() {
                crate::phase_step("shank reach", k, moves.len());
            }
            let after_left_out = left_out_end.take();
            if kinds[k].is_some() {
                let before_k = last_at.replace(k);
                if piece.is_some() && last_kept != before_k {
                    pieces.extend(piece.take());
                }
            }
            let Some((to, from, cuts)) = kinds[k] else {
                // (a move with no position: a comment, a dwell, ... the rapid left out stands)
                left_out_end = after_left_out;
                out.push(m.clone());
                continue;
            };
            let Some(p) = from else {
                out.push(m.clone());
                actual = Some(to);
                continue;
            };
            let here = actual.is_some_and(|at| at.same(&p));
            let high = to.t[2] >= safe_r - 1e-6;
            let low_rapid = !cuts && !high;
            if !cuts && high && here {
                // (a rapid as planned, from where it was planned from)
                out.push(m.clone());
                actual = Some(to);
                continue;
            }
            // (a high rapid from where the tool is not: the move it makes from there, tested)
            if !cuts && high {
                let seg = cx.seg(actual.unwrap_or(p), m);
                let hit = seg.as_ref().and_then(|s| deepest(stock, bar, body, s));
                if let Some((c, d)) = hit {
                    rep.changed = true;
                    note(&mut rep, c, d);
                    // (up where it stands, then across at the safe radius to where the move ends:
                    // the path's state after it is what it was planned to be)
                    lift(&cx, stock, &mut skins, &mut out, &mut actual, up);
                    out.push(go(pose, to, None));
                    actual = Some(to);
                    continue;
                }
                if matches!(m, Move::Pose { .. }) {
                    out.push(m.clone());
                } else {
                    // (a partial rapid as an absolute one, from where the tool is)
                    out.push(go(pose, to, None));
                    rep.changed = true;
                }
                if let Some(s) = seg {
                    sim::apply_segment(stock, &s, Some(cutter), CUT_STEP);
                    skins.cut(&s, cutter);
                }
                actual = Some(to);
                continue;
            }
            // (a cut: tested from where it was planned to start)
            if cuts {
                // (a short piece cut on from the one before it: not made here)
                if merges.moved.contains(&k) {
                    rep.changed = true;
                    lift(&cx, stock, &mut skins, &mut out, &mut actual, up);
                    continue;
                }
                let seg = match seg_of[k] {
                    Some(s) if here => Some(segs[s]),
                    _ => cx.seg(p, m),
                };
                let hit = (flagged.contains(&k) || !here)
                    .then(|| seg.as_ref().and_then(|s| deepest(stock, bar, body, s)))
                    .flatten();
                if let Some((c, d)) = hit {
                    // (left out: and the tool up, once; the moves left out after take no more)
                    rep.dropped += 1;
                    rep.changed = true;
                    note(&mut rep, c, d);
                    lift(&cx, stock, &mut skins, &mut out, &mut actual, up);
                    continue;
                }
                // (a plunge straight down from the end of a rapid left out: the way in is made to
                // the plunge's end, a point on the surface, not to the rapid's end above it: a dive
                // there, and the plunge after it, would be a feed move ending in the air)
                // (relies on the generator's pairing: an entry rapid, then the plunge straight down
                // from its end; the same point, A as `Pos::same` has it, and lower)
                let straight_down = after_left_out.is_some_and(|e| e.same(&p))
                    && to.t[2] < p.t[2]
                    && Pos {
                        t: [to.t[0], to.t[1], p.t[2]],
                        a: to.a,
                    }
                    .same(&p);
                if !here {
                    let goal = if straight_down { to } else { p };
                    let Some(dive) = enter_dive(
                        &cx,
                        (stock, &mut scratch, fat_of(k), &mut skins),
                        (bar, body, safe_r),
                        (goal, lead_of(k)),
                        (&mut out, &mut actual, &mut rep),
                    ) else {
                        rep.no_way_in += 1;
                        continue;
                    };
                    pieces.extend(piece.replace(Piece {
                        moves: vec![k],
                        dive,
                        cut: 0.0,
                        start: goal,
                        end: goal,
                        first_down: straight_down,
                    }));
                    if straight_down {
                        // (the way in came down to the plunge's end: nothing more to put)
                        last_kept = Some(k);
                        continue;
                    }
                }
                if let Some(s) = seg {
                    sim::apply_segment(stock, &s, Some(cutter), CUT_STEP);
                    skins.cut(&s, cutter);
                }
                out.push(m.clone());
                if let Some(pc) = piece.as_mut() {
                    if pc.moves.last() != Some(&k) {
                        pc.moves.push(k);
                    }
                    pc.cut += travel(p, to);
                    pc.end = to;
                }
                last_kept = Some(k);
                actual = Some(to);
                // (the short pieces cut on from this one, each from where the one before ends
                // to its start at its feed, then its moves; a link or move whose shank or holder
                // would go into the stock as it is now ends the chain there)
                if let (Some(chain), Some(first)) = (merges.after.get(&k), first_pieces) {
                    let mut done = 0;
                    'chain: for &i in chain {
                        let pc = &first[i];
                        let from = actual.unwrap_or(to);
                        let lead = &moves[pc.moves[0]];
                        let Some((f, cap)) = feed_of(lead)
                            .or_else(|| pc.moves.iter().find_map(|&j| feed_of(&moves[j])))
                        else {
                            break;
                        };
                        let link = if pose {
                            go(true, pc.start, Some(f))
                        } else {
                            Move::Cut {
                                x: pc.start.t[0],
                                r: pc.start.t[2],
                                a: pc.start.a,
                                feed: f,
                                plunge_cap: cap,
                            }
                        };
                        let mut made: Vec<(Move, Segment)> = Vec::new();
                        let mut at = from;
                        // (the stock as this piece's moves before each leave it)
                        let mut probe = stock.clone();
                        for (j, m) in std::iter::once((usize::MAX, &link)).chain(
                            pc.moves
                                .iter()
                                .skip(usize::from(pc.first_down))
                                .map(|&j| (j, &moves[j])),
                        ) {
                            let Some(s) = cx.seg(at, m) else {
                                break 'chain;
                            };
                            if deepest(&probe, bar, body, &s).is_some() {
                                break 'chain;
                            }
                            sim::apply_segment(&mut probe, &s, Some(cutter), CUT_STEP);
                            let to = if j == usize::MAX {
                                pc.start
                            } else {
                                match kinds[j] {
                                    Some((to, _, _)) => to,
                                    None => break 'chain,
                                }
                            };
                            made.push((m.clone(), s));
                            at = to;
                        }
                        for (m, s) in made {
                            sim::apply_segment(stock, &s, Some(cutter), CUT_STEP);
                            skins.cut(&s, cutter);
                            out.push(m);
                        }
                        rep.merged += 1;
                        actual = Some(at);
                        done += 1;
                    }
                    if done < chain.len() {
                        broken.push((k, done));
                    }
                    // (up where the chain ends: the move after the head, a retract planned from
                    // its end or a move left out, is made from the safe radius, as after any
                    // move left out; the column over the chain's end is cut as the lift goes)
                    if done > 0 {
                        lift(&cx, stock, &mut skins, &mut out, &mut actual, up);
                    }
                    fired.push(k);
                    pieces.extend(piece.take());
                }
                continue;
            }
            // (a rapid down, `low_rapid`)
            debug_assert!(low_rapid);
            if !here {
                // (from where the tool is not: left out, the tool stays where it is. The move
                // after it comes in by the way in to its own start, a point on the surface: a
                // dive made to the end of this one would end in the air, and the plunge after it
                // would be a second feed move there)
                rep.changed = true;
                left_out_end = Some(to);
                continue;
            }
            let seg = seg_of[k].map(|s| segs[s]);
            let hit = flagged
                .contains(&k)
                .then(|| seg.as_ref().and_then(|s| deepest(stock, bar, body, s)))
                .flatten();
            if let Some((c, d)) = hit {
                rep.changed = true;
                note(&mut rep, c, d);
                lift(&cx, stock, &mut skins, &mut out, &mut actual, up);
                left_out_end = Some(to);
                continue;
            }
            // (a rapid down is the way in to a pass: the stock the passes before left, or the ones
            // before it, may stand where the ball comes down, and it takes it at rapid speed: it is
            // left out, and the cut after it comes in the way a cut after moves left out does)
            if seg.as_ref().is_some_and(|s| {
                grazes(&mut scratch, stock, s, fat_of(k)) || skins.hit(s, fat_of(k)).is_some()
            }) {
                rep.changed = true;
                lift(&cx, stock, &mut skins, &mut out, &mut actual, up);
                left_out_end = Some(to);
                continue;
            }
            out.push(m.clone());
            if let Some(s) = seg {
                sim::apply_segment(stock, &s, Some(cutter), CUT_STEP);
                skins.cut(&s, cutter);
            }
            actual = Some(to);
        }
        pieces.extend(piece.take());
        // (a chain whose head this round did not make as the first did: none of it cut on)
        broken.extend(
            merges
                .after
                .keys()
                .filter(|h| !fired.contains(h))
                .map(|&h| (h, 0)),
        );
        (out, rep, pieces, broken)
    };
    // (the short pieces that can be cut on from one before them, found in a first round, and the
    // moves made again from the stock as it was, those pieces where they are cut on: what they
    // cut is cut sooner for the moves after them. A chain broken (the shank would meet the stock
    // where a piece now comes) is cut on up to there in the round after; with none left, or after
    // `MERGE_ROUNDS`, the first round stands)
    crate::step_span(Some((900, 1000)));
    let radius = cutter.radius();
    let (out1, rep1, pieces, _) = round(stock, &Merges::default(), None);
    // (each move's stretch between the comments that mark the pencil passes and edge-wrap levels)
    let span: Vec<usize> = moves
        .iter()
        .scan(0, |n, m| {
            *n += usize::from(is_marker(m));
            Some(*n)
        })
        .collect();
    let mut merges = Merges::of(&pieces, radius, &span);
    if merges.after.is_empty() {
        return (out1, rep1);
    }
    let stock1 = stock.clone();
    for _ in 0..MERGE_ROUNDS {
        stock.clone_from(&start_map);
        let (out, rep, _, broken) = round(stock, &merges, Some(&pieces));
        if broken.is_empty() {
            return (out, rep);
        }
        for (h, n) in broken {
            if let Some(c) = merges.after.get_mut(&h) {
                c.truncate(n);
            }
        }
        merges.after.retain(|_, c| !c.is_empty());
        if merges.after.is_empty() {
            break;
        }
        merges.find_moved(&pieces);
    }
    stock.clone_from(&stock1);
    (out1, rep1)
}

/// What the plan warns about of `rep` (`body`: the tool as it is, not as it was tested; `number`:
/// its number): the moves left out where the shank or holder would go into the stock, and the
/// ones left out for want of a way in.
pub fn warnings(rep: &Reach, body: &ToolBody, number: u32) -> Vec<String> {
    let mut warns = Vec::new();
    if rep.dropped > 0 {
        let up = |v: f64| (v * 10.0 - 1e-6).ceil() / 10.0;
        let mut by = Vec::new();
        if rep.shank > 0.0 {
            by.push(format!(
                "{:.1} mm of flutes (it has {:.1} mm)",
                up(body.neck_length + (rep.shank - 0.05).max(0.0)),
                body.neck_length
            ));
        }
        if rep.holder > 0.0 {
            by.push(format!(
                "{:.1} mm of stickout (it has {:.1} mm)",
                up(body.stickout + rep.holder),
                body.stickout
            ));
        }
        warns.push(format!(
            "rotary flowline: {} move(s) left out, where the tool's {} would go up to {:.2} mm into the stock the operations before left: T{} needs {} there; that stock is left uncut",
            rep.dropped,
            if rep.shank > 0.0 { "shank" } else { "holder" },
            rep.shank.max(rep.holder),
            number,
            by.join(" and ")
        ));
    }
    if rep.no_way_in > 0 {
        warns.push(format!(
            "rotary flowline: {} move(s) left out: no way down to their start that the shank and holder of T{} clear, in the stock the operations before left; that stock is left uncut",
            rep.no_way_in, number
        ));
    }
    warns
}

/// How thick the stock at a bar's end face is that [`Skins`] keeps (mm): about what a rapid may
/// go into before it counts as through the stock ([`crate::sim::RAPID_DEPTH`]).
const SKIN: f64 = 0.06;

/// The stock at the bar's two end faces, [`SKIN`] thick, for the rapids' test: what the stock
/// map cannot hold. A cell of the map is cut where the tool covers its centre, and a cell whose
/// centre is past the bar's end holds nothing, so the stock between the bar's last centre and
/// its face (up to a cell, 0.3 mm) is not in the map once that centre is cut. A pass that ends a
/// ball's radius and a little from the bar's front (a channel that ends with the part, the part
/// with the bar) leaves such a skin at the front face, 0.12 mm thick on Mar's impeller, that the
/// map read as cut: a way in beside it came down by rapid with the ball's side through it
/// ("RAPIDS THROUGH THE STOCK", from the finer check). Each face within the map's grid has a map
/// of one row, its centre half a [`SKIN`] inside the face: it starts as the map has the bar's
/// last row there, is cut by every move the stock is cut by (so only by a tool that comes within
/// half a [`SKIN`] of the face), and a rapid is tested against it as against the stock.
///
/// It also keeps the cuts, for the stock between them that the map cannot hold either
/// ([`Slivers`]): a rapid the map and the skins find clear is tested again on a fine patch of
/// stock round it.
pub(super) struct Skins<'a>(Vec<RadialMap>, Option<Slivers<'a>>);

impl<'a> Skins<'a> {
    /// No end faces and no cuts kept: nothing tested.
    pub(super) fn none() -> Skins<'a> {
        Skins(Vec::new(), None)
    }

    /// The end faces of the bar from `bar.1` to `bar.2` along X that lie inside `stock`'s grid,
    /// as `stock` has its last rows, and the cuts made from `stock` (`before`: the bar as it
    /// came and the moves that made `stock` of it).
    fn of(stock: &'a RadialMap, bar: (f64, f64, f64), before: Option<&'a Before>) -> Skins<'a> {
        let mut s = Skins::faces(stock, bar);
        s.1 = Some(Slivers::new(stock, (bar.1, bar.2), before));
        s
    }

    fn faces(stock: &RadialMap, bar: (f64, f64, f64)) -> Skins<'a> {
        let g = stock.grid;
        let (lo, hi) = (bar.1.min(bar.2), bar.1.max(bar.2));
        if hi - lo < 4.0 * SKIN {
            return Skins::none();
        }
        let rows: Vec<usize> = (0..g.nx)
            .filter(|&i| g.x(i) >= lo && g.x(i) <= hi)
            .collect();
        let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else {
            return Skins::none();
        };
        let end = g.x0 + g.nx as f64 * g.dx;
        let faces = [(lo, first), (hi - SKIN, last)];
        Skins(
            faces
                .into_iter()
                .filter(|&(x0, _)| x0 >= g.x0 && x0 + SKIN <= end)
                .map(|(x0, row)| {
                    let grid = sim::Grid {
                        x0,
                        dx: SKIN,
                        nx: 1,
                        na: g.na,
                    };
                    let mut m = RadialMap::filled(grid, stock.top);
                    m.r.copy_from_slice(&stock.r[row * g.na..(row + 1) * g.na]);
                    m
                })
                .collect(),
            None,
        )
    }

    /// The skins a tool `c` along `seg` can reach (its X span, the tool's radius either side).
    fn near<'b>(&'b self, seg: &Segment, c: &Cutter) -> impl Iterator<Item = usize> + 'b {
        let ((p, _), (q, _)) = ends(seg);
        let (x0, x1) = (p[0].min(q[0]) - c.radius(), p[0].max(q[0]) + c.radius());
        self.0
            .iter()
            .enumerate()
            .filter(move |(_, m)| {
                let x = m.grid.x(0);
                x > x0 && x < x1
            })
            .map(|(k, _)| k)
    }

    /// The skins cut by the move `seg`, as the stock is, and the cut kept.
    fn cut(&mut self, seg: &Segment, c: &Cutter) {
        let near: Vec<usize> = self.near(seg, c).collect();
        for k in near {
            sim::apply_segment(&mut self.0[k], seg, Some(c), CUT_STEP);
        }
        if let Some(f) = self.1.as_mut() {
            f.cut(seg, c);
        }
    }

    /// Whether the rapid `seg` takes a skin with the ball `fat` (as [`grazes`] the stock), or
    /// the stock between the cuts: None if not, else the highest the stock it takes stands
    /// (machine Z; -inf where not known).
    pub(super) fn hit(&mut self, seg: &Segment, fat: &Cutter) -> Option<f64> {
        let skin = self.near(seg, fat).any(|k| {
            let mut m = self.0[k].clone();
            sim::apply_segment(&mut m, seg, Some(fat), CUT_STEP).rapid_hit
        });
        if skin {
            return Some(f64::NEG_INFINITY);
        }
        self.1.as_mut().and_then(|f| f.hit(seg, fat))
    }

    /// The highest a skin stands under the tool at `goal` (as [`stock_top`]).
    fn top(&self, goal: Pos, radius: f64) -> f64 {
        self.0
            .iter()
            .map(|m| stock_top(m, goal, radius))
            .fold(0.0, f64::max)
    }
}

/// Whether `moves` (from `start`, the tool's X, radius and A if known) has a rapid down to below
/// `safe_r`: the moves whose test needs the stock cut so far, whatever the shank does.
fn has_low_rapid(moves: &[Move], start: Option<(f64, f64, f64)>, safe_r: f64) -> bool {
    let mut at = start.map(|(x, r, a)| Pos { t: [x, 0.0, r], a });
    for m in moves {
        if let Some((to, cuts)) = target(m, at) {
            if !cuts && at.is_some() && to.t[2] < safe_r - 1e-6 {
                return true;
            }
            at = Some(to);
        }
    }
    false
}

/// A hit noted: the deepest of the shank's and of the holder's.
fn note(rep: &mut Reach, c: Contact, d: f64) {
    if c == Contact::Holder {
        rep.holder = rep.holder.max(d);
    } else {
        rep.shank = rep.shank.max(d);
    }
}

/// The cutter `d` wider all round (a tapered ball: its tip and its top).
pub(super) fn widened(c: &Cutter, d: f64) -> Cutter {
    match *c {
        Cutter::Flat { radius } => Cutter::Flat { radius: radius + d },
        Cutter::Ball { radius } => Cutter::Ball { radius: radius + d },
        Cutter::Cone { radius, half_angle } => Cutter::Cone {
            radius: radius + d,
            half_angle,
        },
        Cutter::TaperedBall {
            tip_radius,
            half_angle,
            radius,
        } => Cutter::TaperedBall {
            tip_radius: tip_radius + d,
            half_angle,
            radius: radius + d,
        },
        Cutter::Bull { radius, corner } => Cutter::Bull {
            radius: radius + d,
            corner,
        },
    }
}

/// `scratch` made the same as `stock` in the columns of X a segment of the cutter `fat` can
/// touch: as far either side of it as the cutter's radius, and a cell more.
fn sync(scratch: &mut RadialMap, stock: &RadialMap, seg: &Segment, fat: &Cutter) {
    let ((p, _), (q, _)) = ends(seg);
    let g = stock.grid;
    let cell = |x: f64| (((x - g.x0) / g.dx).floor().max(0.0) as usize).min(g.nx);
    let pad = fat.radius() + g.dx;
    let (i0, i1) = (
        cell(p[0].min(q[0]) - pad),
        (cell(p[0].max(q[0]) + pad) + 1).min(g.nx),
    );
    let (c0, c1) = (i0 * g.na, i1 * g.na);
    scratch.r[c0..c1].copy_from_slice(&stock.r[c0..c1]);
    scratch.op[c0..c1].copy_from_slice(&stock.op[c0..c1]);
}

/// Whether a rapid along `seg` takes stock with the ball `fat` (the cut on `scratch`, a copy of
/// `stock` kept in step by the columns the test touches).
pub(super) fn grazes(
    scratch: &mut RadialMap,
    stock: &RadialMap,
    seg: &Segment,
    fat: &Cutter,
) -> bool {
    sync(scratch, stock, seg, fat);
    sim::apply_segment(scratch, seg, Some(fat), CUT_STEP).rapid_hit
}

/// The highest the stock stands, as machine Z, inside a disc of `radius` about where the tool
/// is at `goal` (the radial map's rays from the axis, the part turned to its A).
pub(super) fn stock_top(stock: &RadialMap, goal: Pos, radius: f64) -> f64 {
    let g = stock.grid;
    let a = goal.a.to_radians();
    let cell = |x: f64| (((x - g.x0) / g.dx).floor().max(0.0) as usize).min(g.nx);
    let (i0, i1) = (
        cell(goal.t[0] - radius),
        (cell(goal.t[0] + radius) + 1).min(g.nx),
    );
    let mut top = 0.0f64;
    for i in i0..i1 {
        let dx = g.x(i) - goal.t[0];
        let w = (radius * radius - dx * dx).max(0.0).sqrt();
        if w <= 0.0 {
            continue;
        }
        for j in 0..g.na {
            let rho = stock.r[i * g.na + j] as f64;
            if let Some(z) = ray_top(rho, g.phi(j) + a, goal.t[1] - w, goal.t[1] + w) {
                top = top.max(z);
            }
        }
    }
    top
}

/// The way in to `goal` (the tool is, or is made, up at the safe radius): the moves down over
/// it, from the safe radius, by rapid to the lowest height where the rapid takes nothing with
/// the ball wider and the shank and holder are clear, then at the plunge feed to `goal`, which
/// the shank and holder must clear. They are put in `out` and cut in the stock; the tool is at
/// `goal`. The tool is first taken up to the safe radius where it stands (`lift`: its moves are in
/// `out` whatever follows). False (the tool up, nothing else put in `out`) where there is no way.
///
/// The dives and lifts are safe against the part only because every pose of a flowline is a drop
/// result: the tool was dropped along machine Z at its own Y onto the part, so the way straight
/// down or up over it is clear of the part. A strategy that feeds this pass poses that are not
/// drop results must add a check against the part.
pub(super) fn enter(
    cx: &Ctx<'_>,
    stocks: (&mut RadialMap, &mut RadialMap, &Cutter, &mut Skins<'_>),
    tool: ((f64, f64, f64), &ToolBody, f64),
    to: (Pos, f64),
    made: (&mut Vec<Move>, &mut Option<Pos>, &mut Reach),
) -> bool {
    enter_dive(cx, stocks, tool, to, made).is_some()
}

/// [`enter`], with how far it comes down at the plunge feed (mm), or None.
fn enter_dive(
    cx: &Ctx<'_>,
    (stock, scratch, fat, skins): (&mut RadialMap, &mut RadialMap, &Cutter, &mut Skins<'_>),
    (bar, body, safe_r): ((f64, f64, f64), &ToolBody, f64),
    (goal, lead): (Pos, f64),
    (out, actual, rep): (&mut Vec<Move>, &mut Option<Pos>, &mut Reach),
) -> Option<f64> {
    let up = |p: Pos| Pos {
        t: [p.t[0], p.t[1], safe_r],
        a: p.a,
    };
    lift(cx, stock, skins, out, actual, up);
    rep.changed = true;
    let over = |z: f64| Pos {
        t: [goal.t[0], goal.t[1], z],
        a: goal.a,
    };
    let top = over(safe_r.max(goal.t[2] + ABOVE));
    // (the heights below the top, and the top itself, with no rapid: the lowest clear one;
    // the hovers over the start, and one just over the stock inside the wide ball's footprint
    // there, which the ball is clear of from there up)
    let mut hovers: Vec<f64> = std::iter::once(lead)
        .chain(HOVER.iter().copied().filter(|&h| h > lead + 1e-9))
        .map(|h| goal.t[2] + h)
        .collect();
    let over_stock = stock_top(stock, goal, fat.radius());
    hovers.push(over_stock + 0.25);
    // (and one just over the skin at a bar's end face there, where it stands higher)
    let over_skin = skins.top(goal, fat.radius());
    if over_skin > over_stock + 1e-6 {
        hovers.push(over_skin + 0.25);
    }
    let keep = |z: f64| z > goal.t[2] + 1e-6 && z < top.t[2] - 1e-6;
    hovers.retain(|&z| keep(z));
    hovers.sort_by(f64::total_cmp);
    hovers.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    hovers.push(top.t[2]);
    let mut n = 0;
    while n < hovers.len() {
        let z = hovers[n];
        n += 1;
        let h = over(z);
        let rapid = if z < top.t[2] - 1e-6 {
            let r = cx.seg(top, &go(cx.pose, h, None))?;
            if deepest(stock, bar, body, &r).is_some() {
                continue;
            }
            if grazes(scratch, stock, &r, fat) {
                continue;
            }
            if let Some(high) = skins.hit(&r, fat) {
                // (and one just over the stock it found there, between the cuts, as over the
                // stock, if that is higher than this one)
                let z2 = high + 0.25;
                if z2 > z + 1e-6 && keep(z2) && hovers[n..].iter().all(|&w| (w - z2).abs() > 1e-6) {
                    let at = n + hovers[n..].partition_point(|&w| w < z2);
                    hovers.insert(at, z2);
                }
                continue;
            }
            Some(r)
        } else {
            None
        };
        // (the lowest height the rapid is clear from: higher ones are clear too, and the dive
        // from any of them passes through this one's)
        let dive = cx.seg(h, &go(cx.pose, goal, Some(cx.plunge_feed)))?;
        if deepest(stock, bar, body, &dive).is_some() {
            return None;
        }
        out.push(go(cx.pose, top, None));
        if let Some(r) = rapid {
            out.push(go(cx.pose, h, None));
            sim::apply_segment(stock, &r, Some(cx.cutter), CUT_STEP);
            skins.cut(&r, cx.cutter);
        }
        out.push(go(cx.pose, goal, Some(cx.plunge_feed)));
        sim::apply_segment(stock, &dive, Some(cx.cutter), CUT_STEP);
        skins.cut(&dive, cx.cutter);
        *actual = Some(goal);
        return Some(h.t[2] - goal.t[2]);
    }
    None
}

/// The tool up to the safe radius where it stands, if it is not there. The stock the tool left
/// in on its way up (it was in the cut it was in) is cut; where that is by a rapid, the first
/// of its flutes' length goes up at the plunge feed instead. Straight up over a pose is clear of
/// the part for the same reason as the way in ([`enter`]): every pose is a drop result along
/// machine Z at its own Y; poses that are not need a check against the part.
fn lift(
    cx: &Ctx<'_>,
    stock: &mut RadialMap,
    skins: &mut Skins,
    out: &mut Vec<Move>,
    actual: &mut Option<Pos>,
    up: impl Fn(Pos) -> Pos,
) {
    let Some(at) = actual.filter(|p| up(*p).t[2] - p.t[2] > 1e-6) else {
        return;
    };
    let goal = up(at);
    let m = go(cx.pose, goal, None);
    let hit = cx.seg(at, &m).is_some_and(|s| {
        skins.cut(&s, cx.cutter);
        sim::apply_segment(stock, &s, Some(cx.cutter), CUT_STEP).rapid_hit
    });
    if hit {
        let z = (at.t[2] + cx.flutes).min(goal.t[2]);
        let mid = Pos {
            t: [at.t[0], at.t[1], z],
            a: at.a,
        };
        out.push(go(cx.pose, mid, Some(cx.plunge_feed)));
        if z < goal.t[2] - 1e-6 {
            out.push(m);
        }
    } else {
        out.push(m);
    }
    *actual = Some(goal);
}
