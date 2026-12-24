//! (survey item 18: trochoidal slots in adaptive clearing) on the op test part `op_block`. Its
//! pockets enter on a helix (ramp 3): adaptive clearing always finds a way round there and never
//! has to slot, so `slots = "trochoidal"` leaves the flat-floor pocket's G-code as it was. The
//! open shoulder round the M6 boss (op2), cleared adaptive without a helix (plunging where it is
//! open, as the item's own fixture) at a 0.25 stepover, does slot: there the loops cut a fraction
//! of the full-width slotting and over-wide cuts, at some time. Both plan clean.

use crate::op_parts;

use marcam::{Move, Toolpath};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const R: f64 = 1.5875;

/// A sideways move: from, to (X, Y).
type Seg = ([f64; 2], [f64; 2]);

/// Cutting at each Z level, as engage2d.py measures it: each level's sideways moves cut in turn
/// on a fresh sheet (0.04 mm cells), the width each takes (removed area / length). Returns the
/// mm cut, and the mm cut over twice the stepover and as a full slot (0.9 x the tool).
fn engagement(tps: &[Toolpath], ae: f64) -> (f64, f64, f64) {
    let mut levels: BTreeMap<i64, Vec<Seg>> = BTreeMap::new();
    for tp in tps {
        let mut at: Option<[f64; 3]> = None;
        for m in &tp.moves {
            let to = match *m {
                Move::Rapid3 { x, y, z } => {
                    let p = at.unwrap_or([0.0; 3]);
                    at = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
                    continue;
                }
                Move::Line3 { x, y, z, .. } => [x, y, z],
                _ => continue,
            };
            if let Some(f) = at {
                if (to[2] - f[2]).abs() < 1e-6 && to[2] < -0.01 {
                    let k = (to[2] * 1000.0).round() as i64;
                    levels
                        .entry(k)
                        .or_default()
                        .push(([f[0], f[1]], [to[0], to[1]]));
                }
            }
            at = Some(to);
        }
    }
    const H: f64 = 0.04;
    let (nx, ny) = ((60.0 / H) as i64, (48.0 / H) as i64);
    let k = (R / H).ceil() as i64;
    let (mut cut, mut wide, mut slot) = (0.0, 0.0, 0.0);
    for mv in levels.values() {
        let mut sheet = vec![true; (nx * ny) as usize];
        for (a, b) in mv {
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < 1e-9 {
                continue;
            }
            let n = ((len / 0.05).ceil() as usize).max(1);
            let mut area = 0.0;
            for s in 1..=n {
                let t = s as f64 / n as f64;
                let (x, y) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
                let (ci, cj) = ((x / H).round() as i64, (y / H).round() as i64);
                for j in (cj - k).max(0)..=(cj + k).min(ny - 1) {
                    for i in (ci - k).max(0)..=(ci + k).min(nx - 1) {
                        let (dx, dy) = ((i - ci) as f64 * H, (j - cj) as f64 * H);
                        let cell = &mut sheet[(j * nx + i) as usize];
                        if *cell && dx * dx + dy * dy <= R * R {
                            *cell = false;
                            area += H * H;
                        }
                    }
                }
            }
            let w = area / len;
            cut += len;
            if w > 2.0 * ae {
                wide += len;
            }
            if w > 0.9 * 2.0 * R {
                slot += len;
            }
        }
    }
    (cut, wide, slot)
}

fn with(o: &Value, id: &str, slots: &str) -> Value {
    let mut o = o.clone();
    o["id"] = json!(id);
    o["adaptive"] = json!(true);
    o["slots"] = json!(slots);
    o
}

#[test]
fn op_block_trochoidal_slots() {
    let p = op_parts::project("op_block");
    // with its helix: no slot to loop, the same G-code
    let own = op_parts::op(&p, "setup1", "op3");
    let mut q = own.clone();
    q["id"] = json!("survey18_op3");
    q["slots"] = json!("trochoidal");
    let a = op_parts::run(&op_parts::only(&p, "setup1", &["op3"], &[]));
    let b = op_parts::run(&op_parts::only(&p, "setup1", &[], &[q]));
    op_parts::assert_clean(&b, "the pocket, trochoidal", 0.01);
    let body = |nc: &[String]| {
        nc.iter()
            .map(|g| {
                g.lines()
                    .skip(1)
                    .filter(|l| !l.contains("survey18") && !l.contains("op3"))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        body(&a.nc),
        body(&b.nc),
        "the pocket with its helix changed"
    );
    // the shoulder round the boss without a helix: it slots
    let mut o = op_parts::op(&p, "setup1", "op2");
    o["ramp"] = json!(0.0);
    o["stepover"] = json!(0.25);
    let ae = 0.25 * 2.0 * R;
    let mut got = Vec::new();
    for s in ["straight", "trochoidal"] {
        let r = op_parts::run(&op_parts::only(
            &p,
            "setup1",
            &[],
            &[with(&o, "survey18", s)],
        ));
        op_parts::assert_clean(&r, s, 0.01);
        let (cut, wide, slot) = engagement(&r.tps, ae);
        eprintln!(
            "{s}: {} lines, {:.0} s, cut {cut:.0} mm, over 2 x ae {wide:.0} mm, full slot {slot:.0} mm",
            r.lines, r.secs
        );
        got.push((r.secs, wide, slot));
    }
    let (b, a) = (got[0], got[1]);
    assert!(a.2 < b.2 / 5.0 && a.1 < b.1 / 3.0, "{got:?}");
    // (2.0: main's straight slotting got quicker, 2,366 s on 12-12 to 1,694 s on 12-16, the loops
    // 2,862 to 3,034 s)
    assert!(a.0 < 2.0 * b.0, "{got:?}");
    // (52 mm of full slot and 2,862 s on 12-12, 54 mm and 3,034 s on 12-16: a change of more than
    // a fifth is looked at)
    assert!((40.0..65.0).contains(&a.2), "{got:?}");
    assert!((2300.0..3450.0).contains(&a.0), "{got:?}");
}
