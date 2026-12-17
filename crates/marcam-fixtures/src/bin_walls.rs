//! A storage bin like Mar's Gridfinity one (2026-12-14: its walls could not be picked for a
//! contour), open side up: 41.5 x 41.5, 25 high, centred on X0 Y0, its foot on Z0. Rounded
//! corners (radius 4 at the full size). From the foot up, outside: a 0.8 mm 45-degree chamfer, a
//! vertical band 1.8 high (Z0.8..2.6), a 2.15 mm 45-degree chamfer out to the full size, the
//! vertical outer wall (Z4.75..25). Inside: a pocket 1.2 in from the outside, its vertical wall
//! from the top down to Z6.5, a 0.5 mm 45-degree chamfer to its floor at Z6.

use marcam::Mesh;

const HALF: f64 = 20.75;
const CORNER: f64 = 4.0;
/// Segments per round corner.
const SEG: usize = 12;

/// The rounded square `inset` in from the full size, at `z`, counter-clockwise from above.
fn ring(inset: f64, z: f64) -> Vec<[f64; 3]> {
    let h = HALF - inset;
    let r = (CORNER - inset).max(0.5);
    let c = h - r;
    let mut out = Vec::new();
    for (q, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        for k in 0..=SEG {
            let a = std::f64::consts::FRAC_PI_2 * (q as f64 + k as f64 / SEG as f64);
            out.push([sx * c + r * a.cos(), sy * c + r * a.sin(), z]);
        }
    }
    out
}

/// The band between two rings of one count, facing out (`out`) or in.
fn loft(t: &mut Vec<[[f64; 3]; 3]>, lo: &[[f64; 3]], hi: &[[f64; 3]], out: bool) {
    let n = lo.len();
    for i in 0..n {
        let j = (i + 1) % n;
        if out {
            t.push([lo[i], lo[j], hi[j]]);
            t.push([lo[i], hi[j], hi[i]]);
        } else {
            t.push([lo[i], hi[j], lo[j]]);
            t.push([lo[i], hi[i], hi[j]]);
        }
    }
}

/// A flat cap over a ring, facing up (`up`) or down.
fn cap(t: &mut Vec<[[f64; 3]; 3]>, r: &[[f64; 3]], up: bool) {
    let z = r[0][2];
    let c = [0.0, 0.0, z];
    let n = r.len();
    for i in 0..n {
        let j = (i + 1) % n;
        t.push(if up { [c, r[i], r[j]] } else { [c, r[j], r[i]] });
    }
}

pub fn mesh() -> Mesh {
    let mut t = Vec::new();
    // the outside, from the foot up: (inset, z)
    let outside = [
        (2.95, 0.0),
        (2.15, 0.8),
        (2.15, 2.6),
        (0.0, 4.75),
        (0.0, 25.0),
    ];
    let rings: Vec<Vec<[f64; 3]>> = outside.iter().map(|&(i, z)| ring(i, z)).collect();
    cap(&mut t, &rings[0], false);
    for w in rings.windows(2) {
        loft(&mut t, &w[0], &w[1], true);
    }
    // the pocket, from its rim down
    let inside = [(1.2, 25.0), (1.2, 6.5), (1.7, 6.0)];
    let pr: Vec<Vec<[f64; 3]>> = inside.iter().map(|&(i, z)| ring(i, z)).collect();
    // the top: between the outer wall's top and the pocket's rim
    let (o, p) = (&rings[rings.len() - 1], &pr[0]);
    for i in 0..o.len() {
        let j = (i + 1) % o.len();
        t.push([o[i], o[j], p[j]]);
        t.push([o[i], p[j], p[i]]);
    }
    for w in pr.windows(2) {
        // (lower ring second: the walls face into the pocket)
        loft(&mut t, &w[1], &w[0], false);
    }
    cap(&mut t, &pr[pr.len() - 1], true);
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}
