//! The finish test's bar (the part of `tests/fixtures/dome_bar/ballnose_dome_bar.scad`): the plate
//! of domes and dishes ([`crate::finish_test::Plate`]) wrapped round a bar on the 4th axis. From
//! its free end (X0, the part on X-): a collar with a notch over dome 1 (A0), a groove with half
//! domes on its floor all round, a land, a band with as many dishes, a collar.

#[allow(unused_imports)]
use crate::det::Det;
use crate::mesh::{Mesh, Triangle};
use std::f64::consts::{FRAC_PI_2, TAU};

/// The bar's sizes (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// The stock's radius: the collars' and the land's.
    pub radius: f64,
    pub dome_r: f64,
    /// Domes round the bar, and as many dishes.
    pub around: usize,
    /// How far the domes' tops and the dishes' rims are below the stock's surface.
    pub recess: f64,
    /// The fillets at the domes' feet and the rounding of the dishes' rims: the ball's radius.
    pub fillet: f64,
    /// Along X, from a dome's middle to the groove's walls, a dish's to the band's ends.
    pub groove: f64,
    pub band: f64,
    pub collar: [f64; 2],
    pub land: f64,
    /// The notch's floor: how wide, how deep.
    pub mark: [f64; 2],
    /// Facets along a cell's edge round the bar, and along X.
    pub facets: [usize; 2],
}

type P3 = [f64; 3];

impl Bar {
    /// For a ball of radius `r`, `around` domes on a bar of radius `radius`, the notch to be cut by a
    /// flat of diameter `flat`.
    pub fn new(radius: f64, r: f64, around: usize, flat: f64) -> Result<Bar, String> {
        let dome_r = 4.0f64;
        if r > 0.8 * dome_r {
            return Err(format!(
                "finish test: a ball of {:.1} mm does not fit the dishes ({:.0} mm)",
                2.0 * r,
                2.0 * dome_r
            ));
        }
        let foot = (dome_r * dome_r + 2.0 * dome_r * r).sqrt();
        let b = Bar {
            radius,
            dome_r,
            around,
            recess: 0.7,
            fillet: r,
            groove: (dome_r + 5.0).max((foot + r + 1.0).ceil()),
            band: (dome_r + 3.0).max((foot + 1.0).ceil()),
            collar: [6.0, 4.0],
            land: 4.0,
            mark: [flat + 1.2, 1.0],
            facets: [(160 / around.max(1)).max(24), 22],
        };
        // (the domes' fillets, and the ball between two, with half a millimetre of floor)
        let least = |bar: f64| {
            let g = Bar { radius: bar, ..b };
            g.floor() > 2.0 && g.reach(false) + 0.25 / g.floor() < g.half()
        };
        if !least(radius) {
            let fits = (2..400).map(|k| 0.5 * k as f64).find(|&v| least(v));
            return Err(format!(
                "finish test: {around} domes do not fit round a {} mm bar{}",
                (2.0 * radius * 1e4).round() / 1e4,
                fits.map_or(String::new(), |v| format!("; {} mm or more", 2.0 * v))
            ));
        }
        Ok(b)
    }

    /// The radius of the dishes' rims and the domes' tops; of the groove's floor.
    pub fn rim(&self) -> f64 {
        self.radius - self.recess
    }
    pub fn floor(&self) -> f64 {
        self.rim() - self.dome_r
    }
    pub fn length(&self) -> f64 {
        self.collar[0] + 2.0 * self.groove + self.land + 2.0 * self.band + self.collar[1]
    }
    /// A grid's middle along X, its cells' half length there.
    pub fn middle(&self, dish: bool) -> (f64, f64) {
        let g = -self.collar[0] - self.groove;
        if dish {
            (g - self.groove - self.land - self.band, self.band)
        } else {
            (g, self.groove)
        }
    }
    /// Half a cell round the bar (radians).
    fn half(&self) -> f64 {
        0.5 * TAU / self.around as f64
    }
    /// The A (degrees) a cell is under the tool at.
    pub fn a(&self, k: usize) -> f64 {
        360.0 * k as f64 / self.around as f64
    }
    /// How far round the bar (radians) a cell's fillet reaches.
    fn reach(&self, dish: bool) -> f64 {
        let (c, r, s) = self.rolling(dish, FRAC_PI_2);
        (c[1] / (r + s * self.fillet)).clamp(-1.0, 1.0).dasin()
    }

    /// The middle of the ball rolling round the dome's foot (the dish's rim) in the direction
    /// `psi` from its middle (0: along X), the bar's radius there, and 1 outside, -1 inside: in the
    /// dome's own frame (X from its middle, round the bar, out from the axis).
    fn rolling(&self, dish: bool, psi: f64) -> (P3, f64, f64) {
        let (r, s) = if dish {
            (self.rim(), -1.0)
        } else {
            (self.floor(), 1.0)
        };
        let (sin, cos) = psi.dsin_cos();
        let (f, big) = (self.fillet, self.dome_r + self.fillet);
        let up = |d: f64| ((r + s * f).powi(2) - (d * sin).powi(2)).max(0.0).sqrt();
        let (mut lo, mut hi) = (0.5 * self.dome_r, 1.6 * big);
        for _ in 0..60 {
            let d = 0.5 * (lo + hi);
            if d * d + (up(d) - r).powi(2) > big * big {
                hi = d;
            } else {
                lo = d;
            }
        }
        let d = 0.5 * (lo + hi);
        ([d * cos, d * sin, up(d)], r, s)
    }

    /// A cell's lines from its middle out: in the direction `psi`, to `(u, t)` on its edge (along X,
    /// and the angle round the bar).
    fn line(&self, dish: bool, psi: f64, edge: [f64; 2]) -> Vec<P3> {
        let (c, r, s) = self.rolling(dish, psi);
        let up = if dish { -1.0 } else { 1.0 };
        let unit = |v: P3| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            v.map(|q| q / l)
        };
        // (from a direction to another, `t` of the way)
        let turn = |a: P3, b: P3, t: f64| {
            let w = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
                .clamp(-1.0, 1.0)
                .dacos();
            if w < 1e-9 {
                return a;
            }
            let (p, q) = (((1.0 - t) * w).dsin() / w.dsin(), (t * w).dsin() / w.dsin());
            [0, 1, 2].map(|k| p * a[k] + q * b[k])
        };
        let to = unit([c[0], c[1], c[2] - r]);
        let (n, m, k) = (28usize, 10usize, 5usize);
        let mut out = Vec::new();
        // the sphere, from its pole
        for i in 1..=n {
            let d = turn([0.0, 0.0, up], to, i as f64 / n as f64);
            out.push([
                self.dome_r * d[0],
                self.dome_r * d[1],
                r + self.dome_r * d[2],
            ]);
        }
        // the fillet, from the sphere to the bar
        let from = to.map(|v| -v);
        let l = c[1].dhypot(c[2]);
        let onto = [0.0, -s * c[1] / l, -s * c[2] / l];
        for i in 1..=m {
            let d = turn(from, onto, i as f64 / m as f64);
            out.push([0, 1, 2].map(|q| c[q] + self.fillet * d[q]));
        }
        // the bar, to the cell's edge
        let (u0, t0) = (c[0], c[1].datan2(c[2]));
        for i in 1..=k {
            let f = i as f64 / k as f64;
            let (sin, cos) = (t0 + (edge[1] - t0) * f).dsin_cos();
            out.push([u0 + (edge[0] - u0) * f, r * sin, r * cos]);
        }
        out
    }

    /// The part.
    pub fn mesh(&self) -> Mesh {
        let mut t: Vec<Triangle> = Vec::new();
        let quad = |t: &mut Vec<Triangle>, a: P3, b: P3, c: P3, d: P3| {
            t.push([a, b, c]);
            t.push([a, c, d]);
        };
        let [side, nx] = self.facets;
        let cols = side * self.around;
        let angle = |j: usize| -self.half() + TAU * j as f64 / cols as f64;
        let at = |x: f64, r: f64, a: f64| {
            let (s, c) = a.dsin_cos();
            [x, r * s, r * c]
        };
        // a band between two lines round the bar, the second further along X (or a wall)
        let even = |r: f64| vec![r; cols];
        let strip = |t: &mut Vec<Triangle>, (xa, ra): (f64, &[f64]), (xb, rb): (f64, &[f64])| {
            for j in 0..cols {
                let n = (j + 1) % cols;
                quad(
                    t,
                    at(xa, ra[j], angle(j)),
                    at(xb, rb[j], angle(j)),
                    at(xb, rb[n], angle(n)),
                    at(xa, ra[n], angle(n)),
                );
            }
        };
        let (bar, rim, floor, none) = (
            even(self.radius),
            even(self.rim()),
            even(self.floor()),
            even(0.0),
        );
        // (the front collar, its notch over A0: its floor flat, its sides a facet wide)
        let notch: Vec<f64> = (0..cols)
            .map(|j| {
                let a = angle(j);
                let low = self.radius - self.mark[1];
                if (a.dsin() * low).abs() <= 0.5 * self.mark[0] && a.dcos() > 0.0 {
                    low / a.dcos()
                } else {
                    self.radius
                }
            })
            .collect();
        let end = -self.length();
        let ((xg, g), (xd, d)) = (self.middle(false), self.middle(true));
        for (a, b) in [
            ((end, &none), (end, &bar)),
            ((end, &bar), (xd - d, &bar)),
            ((xd - d, &bar), (xd - d, &rim)),
            ((xd + d, &rim), (xd + d, &bar)),
            ((xd + d, &bar), (xg - g, &bar)),
            ((xg - g, &bar), (xg - g, &floor)),
            ((xg + g, &floor), (xg + g, &notch)),
            ((xg + g, &notch), (0.0, &notch)),
            ((0.0, &notch), (0.0, &none)),
        ] {
            strip(&mut t, (a.0, a.1.as_slice()), (b.0, b.1.as_slice()));
        }
        // the cells
        for dish in [false, true] {
            let (x0, h) = self.middle(dish);
            let (half, r) = (self.half(), if dish { self.rim() } else { self.floor() });
            // its edge, anticlockwise as seen from outside
            let part = |k: usize, n: usize, v: f64| -v + 2.0 * v * k as f64 / n as f64;
            let mut edge: Vec<[f64; 2]> = Vec::new();
            edge.extend((0..side).map(|k| [h, part(k, side, half)]));
            edge.extend((0..nx).map(|k| [-part(k, nx, h), half]));
            edge.extend((0..side).map(|k| [-h, -part(k, side, half)]));
            edge.extend((0..nx).map(|k| [part(k, nx, h), -half]));
            let lines: Vec<Vec<P3>> = edge
                .iter()
                .map(|e| self.line(dish, (r * e[1]).datan2(e[0]), *e))
                .collect();
            let pole = [0.0, 0.0, r + if dish { -self.dome_r } else { self.dome_r }];
            for k in 0..self.around {
                let (s, c) = (TAU * k as f64 / self.around as f64).dsin_cos();
                let put = |p: P3| [x0 + p[0], p[1] * c + p[2] * s, p[2] * c - p[1] * s];
                for i in 0..lines.len() {
                    let (a, b) = (&lines[i], &lines[(i + 1) % lines.len()]);
                    t.push([put(pole), put(a[0]), put(b[0])]);
                    for q in 1..a.len() {
                        quad(&mut t, put(a[q - 1]), put(a[q]), put(b[q]), put(b[q - 1]));
                    }
                }
            }
        }
        t.retain(|t| {
            let d = |a: P3, b: P3| (0..3).any(|k| (a[k] - b[k]).abs() > 1e-9);
            d(t[0], t[1]) && d(t[1], t[2]) && d(t[2], t[0])
        });
        Mesh {
            triangles: t,
            faces: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn the_bar_is_closed_and_the_same_as_the_scads() {
        let b = Bar::new(12.7, 3.175 / 2.0, 4, 3.175).unwrap();
        assert_eq!(b.length(), 46.0);
        assert_eq!((b.middle(false).0, b.middle(true).0), (-15.0, -35.0));
        let m = b.mesh();
        // every edge has its other side
        let key = |p: P3| p.map(|v| (v * 1e5).round() as i64);
        let mut edges: HashMap<([i64; 3], [i64; 3]), i32> = HashMap::new();
        for t in &m.triangles {
            for k in 0..3 {
                let (p, q) = (key(t[k]), key(t[(k + 1) % 3]));
                *edges.entry((p, q)).or_default() += 1;
                *edges.entry((q, p)).or_default() -= 1;
            }
        }
        assert!(edges.values().all(|&v| v == 0));
        // the surface everywhere, against the OpenSCAD part (but for its notch)
        let stl = include_bytes!("../../../tests/fixtures/dome_bar/dome_bar.stl");
        let scad = Mesh::from_bytes(stl).unwrap();
        let drop = |m: &Mesh| {
            crate::dropcutter::DropCutter::new(m, crate::dropcutter::Cutter::Ball { radius: 0.5 })
        };
        let (p, q) = (drop(&m), drop(&scad));
        let mut worst = (0.0f64, 0.0, 0.0);
        for i in 0..450 {
            for j in 0..360 {
                let (x, a) = (-45.8 + 0.1 * i as f64, j as f64 + 0.3);
                // (not at the walls)
                if [-42.0, -28.0, -24.0, -6.0f64]
                    .iter()
                    .any(|w| (x - w).abs() < 0.8)
                    || (x > -7.0 && !(20.0..340.0).contains(&a))
                {
                    continue;
                }
                let e = (p.radius_at(x, a, 0.0) - q.radius_at(x, a, 0.0)).abs();
                if e > worst.0 {
                    worst = (e, x, a);
                }
            }
        }
        assert!(worst.0 < 0.02, "{worst:?}");
    }

    #[test]
    fn a_bar_too_thin_is_refused_with_one_that_fits() {
        let e = Bar::new(8.0, 3.175 / 2.0, 4, 3.175).unwrap_err();
        assert!(e.contains("do not fit") && e.contains("mm or more"), "{e}");
        assert!(Bar::new(12.7, 4.0, 4, 3.175)
            .unwrap_err()
            .contains("dishes"));
        assert!(Bar::new(25.0, 3.0, 4, 6.0).is_ok());
    }
}
