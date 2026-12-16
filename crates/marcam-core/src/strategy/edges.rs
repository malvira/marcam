//! 3-axis edge work: chamfering (and deburring) the top edges of outlines and holes with a
//! V-bit, and thread milling holes or bosses with a thread mill on a helix.
//!
//! A chamfer of `width` with a V-bit of half angle α: the tip goes `width / tan α` below the
//! top plus a clearance (so the cone cuts, not the point), its axis `clearance · tan α` past
//! the edge into the waste; the cone then meets the top `width` from the edge (and a 90° bit
//! cuts as far down the wall).
//!
//! A thread: the tool's profile (its cutting radius at its tip) is taken out to the thread's
//! depth in radial passes, each a helix one pitch a turn: up while turning counter-clockwise
//! for a right-hand thread. Climb milling (spindle clockwise) turns counter-clockwise inside
//! a hole and clockwise round a boss; the helix's handedness then sets up or down.

use crate::det::Det;
use crate::job::{Chamfer, StockBox, ThreadMill};
use crate::toolpath::Builder;

const UP: [f64; 3] = [0.0, 0.0, 1.0];

fn tau() -> f64 {
    std::f64::consts::TAU
}

/// Chamfer the top edges of `op`'s outlines and holes with a V-bit of `half_angle` (radians).
pub fn chamfer(
    b: &mut Builder,
    half_angle: f64,
    stock: &StockBox,
    safe: f64,
    op: &Chamfer,
) -> Result<(), String> {
    if op.width.is_nan() || op.width <= 0.0 {
        return Err("chamfer: the width must be more than 0".into());
    }
    if op.paths.is_empty() && op.holes.is_empty() {
        return Err("chamfer: give the outlines (paths) or the holes to chamfer".into());
    }
    let t = half_angle.dtan();
    if t.is_nan() || t <= 1e-3 || t >= 1e3 {
        return Err("chamfer: the V-bit's angle must be between 0 and 180 degrees".into());
    }
    let top = op.top.unwrap_or(stock.max[2]);
    let h = op.width / t + op.tip_clearance.max(0.0);
    let o = op.tip_clearance.max(0.0) * t;
    let z = top - h;
    let climb = op.direction != "conventional";
    let outside = op.side != "inside";
    b.comment("--- chamfer ---");
    for path in &op.paths {
        let mut p: Vec<[f64; 2]> = path.clone();
        if p.len() > 2 && p.first() == p.last() {
            p.pop();
        }
        if p.len() < 3 {
            return Err("chamfer: an outline needs three points or more".into());
        }
        // counter-clockwise, then the axis past the edge into the waste
        let area: f64 = (0..p.len())
            .map(|i| {
                let (a, c) = (p[i], p[(i + 1) % p.len()]);
                a[0] * c[1] - c[0] * a[1]
            })
            .sum();
        if area < 0.0 {
            p.reverse();
        }
        let mut lp = super::three_axis::offset_polygon(&p, if outside { o } else { -o });
        // climb: an outline clockwise, a pocket's edge counter-clockwise
        if outside == climb {
            lp.reverse();
        }
        let s = lp[0];
        b.rapid3(None, None, Some(safe));
        b.rapid3(Some(s[0]), Some(s[1]), None);
        b.rapid3(None, None, Some(top + 1.0));
        b.line3(s[0], s[1], z, UP, op.plunge_feed);
        for q in lp.iter().skip(1).chain(std::iter::once(&s)) {
            b.line3(q[0], q[1], z, UP, op.feed);
        }
        b.rapid3(None, None, Some(safe));
    }
    for hole in &op.holes {
        let [cx, cy, d] = *hole;
        let r = d / 2.0 - o;
        if r <= 0.0 {
            return Err(format!(
                "chamfer: the hole at ({cx}, {cy}) is too small ({d} mm) for this V-bit's clearance"
            ));
        }
        // climb inside a hole: counter-clockwise
        let s = if climb { 1.0 } else { -1.0 };
        let n = ((tau() * r / 0.2).ceil() as usize).clamp(24, 360);
        b.rapid3(None, None, Some(safe));
        b.rapid3(Some(cx + r), Some(cy), None);
        b.rapid3(None, None, Some(top + 1.0));
        b.line3(cx + r, cy, z, UP, op.plunge_feed);
        for k in 1..=n {
            let a = s * tau() * k as f64 / n as f64;
            b.line3(cx + r * a.dcos(), cy + r * a.dsin(), z, UP, op.feed);
        }
        b.rapid3(None, None, Some(safe));
    }
    Ok(())
}

/// Thread-mill `op`'s holes (or bosses) with a tool cutting at radius `tool_r` at its tip.
/// `part_z`: the part's top under the tool at (x, y), when known: round a boss the tool comes
/// down and goes in from the side with the most room (see [`entry_angle`]).
pub fn thread_mill(
    b: &mut Builder,
    tool_r: f64,
    stock: &StockBox,
    safe: f64,
    op: &ThreadMill,
    part_z: Option<&dyn Fn(f64, f64) -> f64>,
) -> Result<(), String> {
    if [op.pitch, op.diameter, op.depth]
        .iter()
        .any(|v| v.is_nan() || *v <= 0.0)
    {
        return Err("thread mill: the pitch, diameter and depth must be more than 0".into());
    }
    if op.points.is_empty() {
        return Err("thread mill: give the threads' centres (points)".into());
    }
    let right = match op.hand.as_str() {
        "right" => true,
        "left" => false,
        h => return Err(format!("thread mill: hand {h:?}: right or left")),
    };
    let climb = op.direction != "conventional";
    // ISO metric: 5/8 H inside a nut, 17/24 H on a bolt (H = 0.866 P)
    let h = op
        .thread_depth
        .unwrap_or(if op.internal { 0.5413 } else { 0.6134 } * op.pitch)
        .max(0.0);
    let half = op.diameter / 2.0;
    // (thread milling: "internal thread_mill doesn't check the tool fits the tap drill") inside
    // a hole the tool goes down the tap drill's hole, the thread's minor diameter, and its first
    // pass is there: a tool that wide or wider does not go in
    let minor = op.diameter - 2.0 * h;
    if op.internal && 2.0 * tool_r >= minor - 1e-9 {
        return Err(format!(
            "thread mill: the tool (Ø{:.2}) does not fit the tap drill's hole (Ø{:.2}, the {} x {} thread's minor diameter)",
            2.0 * tool_r,
            minor,
            op.diameter,
            op.pitch
        ));
    }
    // the tool centre's radius at the final pass
    let r_final = if op.internal {
        half - tool_r
    } else {
        half - h + tool_r
    };
    if r_final <= 0.0 {
        return Err(format!(
            "thread mill: the tool (Ø{:.2}) is too big for a {} mm thread",
            2.0 * tool_r,
            op.diameter
        ));
    }
    // inside a hole the tool turns counter-clockwise to climb, round a boss clockwise
    let ccw = op.internal == climb;
    let up = ccw == right;
    let passes = op.passes.max(1);
    // radial passes: from the minor (inside) or the major (outside) diameter to the depth
    let radii: Vec<f64> = (1..=passes)
        .map(|k| {
            let f = k as f64 / passes as f64;
            if op.internal {
                r_final - h * (1.0 - f)
            } else {
                r_final + h * (1.0 - f)
            }
        })
        .chain(std::iter::repeat_n(r_final, op.spring_passes as usize))
        .collect();
    let top = op.top.unwrap_or(stock.max[2]);
    // the thread's length, and half a pitch past each end
    let (z_lo, z_hi) = (top - op.depth - 0.5 * op.pitch, top + 0.5 * op.pitch);
    let turns = ((z_hi - z_lo) / op.pitch).ceil().max(1.0);
    // steps fine enough that each straight move is within 2 microns of the circle (the post
    // writes the helix as G2/G3 within its tolerance: see the planner)
    let r_max = radii.iter().cloned().fold(0.0, f64::max);
    let step = 2.0 * (1.0 - 0.002 / r_max.max(0.01)).max(-1.0).dacos();
    let seg = ((tau() / step).ceil() as usize).max(36).div_ceil(2) * 2;
    let sign = if ccw { 1.0 } else { -1.0 };
    b.comment("--- thread milling ---");
    for &[cx, cy] in &op.points {
        for &r in &radii {
            if crate::budget::over() {
                return Ok(());
            }
            let (z0, z1) = if up { (z_lo, z_hi) } else { (z_hi, z_lo) };
            // (thread milling: "external thread_mill always leads in from +X") round a boss: in
            // and out on the side with the most room; +X unless the part stands there
            let out = r + 2.0 * tool_r + 1.0;
            let (th, out) = match part_z {
                Some(pz) if !op.internal => {
                    let from = half + tool_r;
                    let (th, room) = entry_angle(pz, [cx, cy], from, out, z0.min(z1));
                    // (op test parts, bug 1: on op_block's shoulder no side was open 10 mm
                    // out, and the tool came down there anyway, in the block not yet cut)
                    // no side open all the way out: it comes down as far out as that side is
                    // open, the tool still clear of the boss
                    if room < from + 1e-9 {
                        b.warnings.push(format!(
                            "thread mill: round the boss at X{cx:.3} Y{cy:.3} no side is open: it goes in where the part stands lowest"
                        ));
                    }
                    (th, room.clamp(from, out))
                }
                _ => (0.0, out),
            };
            let at = |a: f64, z: f64| [cx + r * (th + a).dcos(), cy + r * (th + a).dsin(), z];
            let side = |d: f64| (cx + d * th.dcos(), cy + d * th.dsin());
            b.rapid3(None, None, Some(safe));
            if op.internal {
                // into the hole at its centre, then out to the thread on a half circle
                b.rapid3(Some(cx), Some(cy), None);
                b.rapid3(None, None, Some(top + 1.0));
                b.line3(cx, cy, z0, UP, op.plunge_feed);
                for k in 1..=seg / 2 {
                    let t = std::f64::consts::PI * k as f64 / (seg / 2) as f64;
                    let a = std::f64::consts::PI + sign * t;
                    let p = [cx + 0.5 * r + 0.5 * r * a.dcos(), cy + 0.5 * r * a.dsin()];
                    b.line3(p[0], p[1], z0, UP, op.feed);
                }
            } else {
                // from outside the boss, straight in
                let (ox, oy) = side(out);
                let (ix, iy) = side(r);
                b.rapid3(Some(ox), Some(oy), None);
                b.rapid3(None, None, Some(top + 1.0));
                b.line3(ox, oy, z0, UP, op.plunge_feed);
                b.line3(ix, iy, z0, UP, op.feed);
            }
            // the helix: a pitch a turn
            let n = (turns as usize) * seg;
            for k in 1..=n {
                let f = k as f64 / n as f64;
                let a = sign * tau() * turns * f;
                let p = at(a, z0 + (z1 - z0) * f);
                b.line3(p[0], p[1], p[2], UP, op.feed);
            }
            if op.internal {
                // back to the centre on a half circle
                for k in 1..=seg / 2 {
                    let t = std::f64::consts::PI * k as f64 / (seg / 2) as f64;
                    let a = sign * t;
                    let p = [cx + 0.5 * r + 0.5 * r * a.dcos(), cy + 0.5 * r * a.dsin()];
                    b.line3(p[0], p[1], z1, UP, op.feed);
                }
            } else {
                let (ox, oy) = side(out);
                b.line3(ox, oy, z1, UP, op.feed);
            }
            b.rapid3(None, None, Some(safe));
        }
    }
    Ok(())
}

/// Round a boss at `c`: the angle (degrees from +X) to come down and go in on, where the part
/// stands no higher than `z` (the tool's lowest there) for the longest way out from `from` (the
/// tool just clear of the boss) up to `out`; the first such side from +X wins a tie. Returns it
/// and how far out it is open (`out` when open all the way).
pub fn entry_angle(
    part_z: &dyn Fn(f64, f64) -> f64,
    c: [f64; 2],
    from: f64,
    out: f64,
    z: f64,
) -> (f64, f64) {
    const SIDES: usize = 24;
    let steps = ((out - from) / 0.25).ceil().max(1.0) as usize;
    let mut best = (0.0, f64::NEG_INFINITY);
    for k in 0..SIDES {
        let th = 360.0 * k as f64 / SIDES as f64;
        let (dx, dy) = (th.dcos(), th.dsin());
        // from the boss out: as far as the tool can come down and go in without meeting
        // anything on the way (just clear of the boss blocked: no room, `from` less a little)
        let mut open = out;
        for i in 0..=steps {
            let d = from + (out - from) * i as f64 / steps as f64;
            if part_z(c[0] + d * dx, c[1] + d * dy) > z + 1e-6 {
                open = if i == 0 {
                    from - 1e-6
                } else {
                    from + (out - from) * (i - 1) as f64 / steps as f64
                };
                break;
            }
        }
        if open > best.1 + 1e-9 {
            best = (th, open);
        }
        if open >= out {
            break;
        }
    }
    best
}

/// (survey item 42) A 3D chamfer on a vise: the part's sharp convex edges with a face looking up
/// (within 35°), at any height, in the op's `x_range`/`y_range` when given (else everywhere),
/// each followed with the V-bit's axis through it, its tip `width / tan(half)` below the edge:
/// a 90° bit takes `width` off the top face and as much down the wall. A stretch where the cone
/// over the edge first meets the part higher up (something in the way) is left.
#[allow(clippy::too_many_arguments)]
pub fn part_chamfer(
    b: &mut Builder,
    mesh: &crate::mesh::Mesh,
    dc: &crate::strategy::three_axis::DropCutter3,
    half: f64,
    safe: f64,
    op: &Chamfer,
) -> Result<usize, String> {
    if op.width <= 0.0 {
        return Err("chamfer: the width must be more than 0".into());
    }
    let (xr, yr) = (op.x_range, op.y_range);
    let inside = |p: [f64; 3]| {
        xr.is_none_or(|r| p[0] >= r[0].min(r[1]) - 1e-9 && p[0] <= r[0].max(r[1]) + 1e-9)
            && yr.is_none_or(|r| p[1] >= r[0].min(r[1]) - 1e-9 && p[1] <= r[0].max(r[1]) + 1e-9)
    };
    let chains = crate::strategy::rotary_deburr::sharp_edges(mesh, op.min_angle, &|mid| {
        inside(mid).then_some([0.0, 0.0, 1.0])
    });
    if chains.is_empty() {
        b.warnings.push(format!(
            "chamfer: no sharp edge with a face looking up (faces turning by {:.0}° or more)",
            op.min_angle
        ));
        return Ok(0);
    }
    let depth = op.width / half.dtan().max(1e-6);
    b.comment("--- chamfer (the part's edges, in 3D) ---");
    let step = 0.1;
    let mut done = 0;
    for chain in &chains {
        let mut pts: Vec<[f64; 3]> = vec![chain[0]];
        for w in chain.windows(2) {
            let l = ((w[1][0] - w[0][0]).powi(2)
                + (w[1][1] - w[0][1]).powi(2)
                + (w[1][2] - w[0][2]).powi(2))
            .sqrt();
            let n = (l / step).ceil().max(1.0) as usize;
            for k in 1..=n {
                let f = k as f64 / n as f64;
                pts.push([0, 1, 2].map(|i| w[0][i] + (w[1][i] - w[0][i]) * f));
            }
        }
        let mut run: Vec<[f64; 3]> = Vec::new();
        let mut flush = |b: &mut Builder, run: &mut Vec<[f64; 3]>| {
            if run.len() >= 2 {
                let p = run[0];
                b.rapid3(None, None, Some(safe));
                b.rapid3(Some(p[0]), Some(p[1]), None);
                b.rapid3(None, None, Some(p[2] + depth + 1.0));
                b.line3(p[0], p[1], p[2], UP, op.plunge_feed);
                for q in run.iter().skip(1) {
                    b.line3(q[0], q[1], q[2], UP, op.feed);
                }
                b.rapid3(None, None, Some(safe));
                done += 1;
            }
            run.clear();
        };
        for p in &pts {
            // (the cone over the edge meets the part above it: something in the way)
            let first = dc.z_at(p[0], p[1], f64::NEG_INFINITY);
            if first > p[2] + 0.05 {
                flush(b, &mut run);
                continue;
            }
            run.push([p[0], p[1], p[2] - depth]);
        }
        flush(b, &mut run);
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(diameter: f64, pitch: f64, internal: bool) -> ThreadMill {
        ThreadMill {
            tool: 1,
            leave_xy: 0.0,
            index_a: 0.0,
            points: vec![[0.0, 0.0]],
            diameter,
            pitch,
            depth: 4.0,
            top: None,
            internal,
            hand: "right".into(),
            direction: "climb".into(),
            thread_depth: None,
            passes: 2,
            spring_passes: 0,
            feed: 200.0,
            plunge_feed: 60.0,
        }
    }

    fn stock() -> StockBox {
        StockBox {
            min: [-20.0, -20.0, -10.0],
            max: [20.0, 20.0, 0.0],
        }
    }

    /// (thread milling: "internal thread_mill doesn't check the tool fits the tap drill") an M5
    /// x 1 hole (its tap drill 3.92) with a Ø4 thread mill: refused, said why; an M6 x 1 (4.92)
    /// takes it
    #[test]
    fn a_thread_mill_wider_than_the_tap_drill_is_refused() {
        let mut b = Builder::new();
        let e = thread_mill(&mut b, 2.0, &stock(), 5.0, &thread(5.0, 1.0, true), None).unwrap_err();
        assert!(
            e.contains("does not fit the tap drill's hole (Ø3.92"),
            "{e}"
        );
        let mut b = Builder::new();
        thread_mill(&mut b, 2.0, &stock(), 5.0, &thread(6.0, 1.0, true), None).unwrap();
        // round a boss the hole does not matter
        let mut b = Builder::new();
        thread_mill(&mut b, 2.0, &stock(), 5.0, &thread(5.0, 1.0, false), None).unwrap();
    }

    /// (thread milling: "external thread_mill always leads in from +X") an M6 boss with a
    /// wall standing 8 mm off it on +X (the tool's entry 9.4 out): it comes down and goes in on
    /// another side, never into the wall; open all round it goes in from +X as before
    #[test]
    fn round_a_boss_the_tool_goes_in_where_there_is_room() {
        let wall = |x: f64, _y: f64| if x > 8.0 { 0.0 } else { -10.0 };
        let mut b = Builder::new();
        thread_mill(
            &mut b,
            2.0,
            &stock(),
            5.0,
            &thread(6.0, 1.0, false),
            Some(&wall),
        )
        .unwrap();
        let low: Vec<[f64; 3]> = b
            .moves
            .iter()
            .filter_map(|m| match m {
                crate::toolpath::Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
                _ => None,
            })
            .filter(|p| p[2] < 0.0)
            .collect();
        assert!(!low.is_empty());
        let far = low
            .iter()
            .map(|p| p[0] + 2.0)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            far <= 8.0 + 1e-9,
            "the tool's edge {far} into the wall at 8"
        );
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        // open all round: +X, as before
        let open = |_x: f64, _y: f64| -10.0;
        let mut a = Builder::new();
        thread_mill(
            &mut a,
            2.0,
            &stock(),
            5.0,
            &thread(6.0, 1.0, false),
            Some(&open),
        )
        .unwrap();
        let mut c = Builder::new();
        thread_mill(&mut c, 2.0, &stock(), 5.0, &thread(6.0, 1.0, false), None).unwrap();
        assert_eq!(format!("{:?}", a.moves), format!("{:?}", c.moves));
    }
}
