//! A 3D in-process stock as a tri-dexel: along each of the three axes of the part frame a
//! grid of rays `h` apart, each holding the solid's intervals along it, sorted. Cutting is a
//! boolean subtract of the tool's solid on every ray it crosses, so (unlike the radial map of
//! [`crate::sim`]) it holds holes and overhangs: a cut in from the side, a pocket under a
//! blade leaning over the hub. (Mar's impeller: the radial map could not tell what the
//! indexed roughing had taken from under the blades, so rest work on it went round air.)
//!
//! The part frame: X along the A axis, the bar from X `-length` to 0; machine frame = Rx(A)
//! part frame, the tool along machine +Z (see [`crate::kinematics`]).

/// A tool's solid: a flat end (a cylinder from its tip up) or a ball end (a capsule), `height`
/// long from the tip (its flutes, or more: what may not pass through the stock).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToolSolid {
    pub radius: f64,
    pub ball: bool,
    pub height: f64,
    /// A V-bit: the tangent of its half angle (0: none). Its tip a point, widening at that
    /// slope to its radius, a cylinder above (a flat's cylinder took the whole width off a
    /// knurl's grooves: the knob's knurl came out a smooth cone).
    pub cone: f64,
    /// A tapered ball: its ball's radius (0: not one; `ball` is false for it), `cone` the tangent
    /// of its sides' angle from the axis, tangent to the ball, up to `radius`.
    pub tip: f64,
}

/// The tri-dexel. Family `d` holds the rays along axis `d`; a ray is indexed by its other two
/// coordinates (axes `(d + 1) % 3` and `(d + 2) % 3`), each on its own grid.
#[derive(Debug, Clone)]
pub struct Dexel {
    pub h: f64,
    pub lo: [f64; 3],
    pub n: [usize; 3],
    rays: [Vec<Vec<[f32; 2]>>; 3],
    /// The bar's radius: nothing of it lies further from the axis.
    radius: f64,
    /// (A playback's colours, when kept: see [`Dexel::track_ops`]) each grid point's last
    /// cutting operation (its tag, 0: never cut), and the one cutting now.
    cut_op: Option<Vec<u16>>,
    pub op: u16,
    /// (A playback's surface, when kept: see [`Dexel::track_normals`]) each ray end's outward
    /// normal, packed ([`pack_normal`]), and above it the operation that cut it there (0: the
    /// bar's own), beside its interval.
    normals: Option<[Vec<Vec<[u64; 2]>>; 3]>,
}

/// A ray end's record holds a normal (its low 32 bits; +Z packs to 0).
const END_NORMAL: u64 = 1 << 48;

/// A unit vector in 32 bits (octahedral, 16 bits a coordinate).
fn pack_normal(n: [f64; 3]) -> u32 {
    let l = n[0].abs() + n[1].abs() + n[2].abs();
    if l < 1e-12 {
        return 0;
    }
    let (mut x, mut y) = (n[0] / l, n[1] / l);
    if n[2] < 0.0 {
        let (ox, oy) = (x, y);
        x = (1.0 - oy.abs()) * ox.signum();
        y = (1.0 - ox.abs()) * oy.signum();
    }
    let q = |v: f64| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16) as u16 as u32;
    q(x) | (q(y) << 16)
}

/// [`pack_normal`] undone (a unit vector).
pub fn unpack_normal(v: u32) -> [f64; 3] {
    let f = |b: u32| (b as u16 as i16) as f64 / 32767.0;
    let (mut x, mut y) = (f(v & 0xffff), f(v >> 16));
    let z = 1.0 - x.abs() - y.abs();
    if z < 0.0 {
        let (ox, oy) = (x, y);
        x = (1.0 - oy.abs()) * ox.signum();
        y = (1.0 - ox.abs()) * oy.signum();
    }
    let l = (x * x + y * y + z * z).sqrt().max(1e-12);
    [x / l, y / l, z / l]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn axis(d: usize) -> [f64; 3] {
    let mut e = [0.0; 3];
    e[d] = 1.0;
    e
}

/// The tool's pose in the part frame: its tip and its direction (tip to shank), from a tip at
/// machine (x, y, z) with the part turned to A `a_deg` (the tool along machine +Z).
pub fn pose(x: f64, y: f64, z: f64, a_deg: f64) -> ([f64; 3], [f64; 3]) {
    // part = Rx(-A) machine
    let (s, c) = (-a_deg).to_radians().sin_cos();
    let rot = |v: [f64; 3]| [v[0], c * v[1] - s * v[2], s * v[1] + c * v[2]];
    (rot([x, y, z]), rot([0.0, 0.0, 1.0]))
}

/// The parameters `s` (along `e` from `o`) where the line meets the solid round the segment
/// `c0`..`c0 + len * t` (`t` unit) at `r` from it: a finite cylinder (`caps`: cut square at
/// both ends) or a capsule (rounded ends). Convex: one interval, or none.
fn line_vs_segment(
    o: [f64; 3],
    e: [f64; 3],
    c0: [f64; 3],
    t: [f64; 3],
    len: f64,
    r: f64,
    caps: bool,
) -> Option<(f64, f64)> {
    let w = sub(o, c0);
    let (wt, et) = (dot(w, t), dot(e, t));
    let wp = sub(w, [t[0] * wt, t[1] * wt, t[2] * wt]);
    let ep = sub(e, [t[0] * et, t[1] * et, t[2] * et]);
    let a = dot(ep, ep);
    // the infinite cylinder
    let (mut s0, mut s1) = if a < 1e-12 {
        if dot(wp, wp) > r * r {
            return None;
        }
        (f64::NEG_INFINITY, f64::INFINITY)
    } else {
        let b = 2.0 * dot(wp, ep);
        let c = dot(wp, wp) - r * r;
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return None;
        }
        let q = disc.sqrt();
        ((-b - q) / (2.0 * a), (-b + q) / (2.0 * a))
    };
    // the slab of the segment: 0 <= u <= len
    let (u0, u1) = if et.abs() < 1e-12 {
        if wt < 0.0 || wt > len {
            (f64::INFINITY, f64::NEG_INFINITY)
        } else {
            (f64::NEG_INFINITY, f64::INFINITY)
        }
    } else {
        let (p, q) = ((0.0 - wt) / et, (len - wt) / et);
        (p.min(q), p.max(q))
    };
    let mut lo = s0.max(u0);
    let mut hi = s1.min(u1);
    if !caps {
        // (through the endless cylinder only past the segment's ends: not through the one between
        // them, and the ends' spheres alone count)
        if hi < lo {
            (lo, hi) = (f64::INFINITY, f64::NEG_INFINITY);
        }
        // the round ends: the spheres at both ends of the segment
        for c in [
            c0,
            [c0[0] + t[0] * len, c0[1] + t[1] * len, c0[2] + t[2] * len],
        ] {
            let w = sub(o, c);
            let b = dot(w, e);
            let d = b * b - (dot(w, w) - r * r);
            if d >= 0.0 {
                let q = d.sqrt();
                lo = lo.min(-b - q);
                hi = hi.max(-b + q);
            }
        }
    }
    s0 = lo;
    s1 = hi;
    (s1 > s0).then_some((s0, s1))
}

/// The parameters `s` where the line `o + s e` is inside the cone with its apex at `tip`, its
/// axis `t` (unit), widening at `k` (tan of its half angle), `from` to `len` along the axis from
/// the apex. Convex: one interval, or none.
fn line_vs_cone(
    o: [f64; 3],
    e: [f64; 3],
    tip: [f64; 3],
    t: [f64; 3],
    k: f64,
    from: f64,
    len: f64,
) -> Option<(f64, f64)> {
    // inside: |w|^2 <= (1 + k^2) (w.t)^2 with w.t >= 0, w = o - tip + s e
    let w = sub(o, tip);
    let (wt, et) = (dot(w, t), dot(e, t));
    let g = 1.0 + k * k;
    let a = dot(e, e) - g * et * et;
    let b = 2.0 * (dot(w, e) - g * wt * et);
    let c = dot(w, w) - g * wt * wt;
    // the slab from <= w.t <= len
    let (mut lo, mut hi) = if et.abs() < 1e-12 {
        if wt < from || wt > len {
            return None;
        }
        (f64::NEG_INFINITY, f64::INFINITY)
    } else {
        let (p, q) = ((from - wt) / et, (len - wt) / et);
        (p.min(q), p.max(q))
    };
    // the double cone's inside, a s^2 + b s + c <= 0, on the upper nappe (the slab keeps it)
    if a.abs() < 1e-12 {
        if b.abs() < 1e-12 {
            if c > 0.0 {
                return None;
            }
        } else if b > 0.0 {
            hi = hi.min(-c / b);
        } else {
            lo = lo.max(-c / b);
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return if a < 0.0 {
                Some((lo, hi)).filter(|(l, h)| h > l)
            } else {
                None
            };
        }
        let q = disc.sqrt();
        let (r0, r1) = {
            let (x, y) = ((-b - q) / (2.0 * a), (-b + q) / (2.0 * a));
            (x.min(y), x.max(y))
        };
        if a > 0.0 {
            lo = lo.max(r0);
            hi = hi.min(r1);
        } else {
            // outside the roots: with the slab on the upper nappe only one side can remain
            let in_lo = (lo, hi.min(r0));
            let in_hi = (lo.max(r1), hi);
            let pick = |i: (f64, f64)| (i.1 > i.0).then_some(i);
            return match (pick(in_lo), pick(in_hi)) {
                (Some(x), Some(y)) => Some((x.0.min(y.0), x.1.max(y.1))),
                (x, y) => x.or(y),
            };
        }
    }
    (hi > lo).then_some((lo, hi))
}

impl ToolSolid {
    /// Its normal bite (mm3 per mm of travel): buried to its centre, a ball's half disc, a
    /// flat's square of its radius by its width.
    pub fn normal_bite(&self) -> f64 {
        if self.tip > 0.0 {
            0.5 * std::f64::consts::PI * self.tip * self.tip
        } else if self.ball {
            0.5 * std::f64::consts::PI * self.radius * self.radius
        } else {
            2.0 * self.radius * self.radius
        }
    }

    /// What cuts of `c`, `height` long.
    pub fn of_cutter(c: &crate::dropcutter::Cutter, height: f64) -> ToolSolid {
        use crate::det::Det;
        use crate::dropcutter::Cutter;
        let flat = |radius: f64| ToolSolid {
            radius,
            ball: false,
            height,
            cone: 0.0,
            tip: 0.0,
        };
        match *c {
            // (survey item 41: a bull nose simulated square, as before)
            Cutter::Flat { radius } | Cutter::Bull { radius, .. } => flat(radius),
            Cutter::Ball { radius } => ToolSolid {
                ball: true,
                ..flat(radius)
            },
            Cutter::Cone { radius, half_angle } => ToolSolid {
                cone: half_angle.tan(),
                ..flat(radius)
            },
            Cutter::TaperedBall {
                tip_radius,
                half_angle,
                radius,
            } if half_angle > 1e-9 && radius > tip_radius => ToolSolid {
                cone: half_angle.dtan(),
                tip: tip_radius,
                ..flat(radius)
            },
            // (no taper: a ball the tip's size)
            Cutter::TaperedBall { tip_radius, .. } => ToolSolid {
                ball: true,
                ..flat(tip_radius)
            },
        }
    }

    /// A tapered ball's cone along its axis from the tip: where its point would be, where it starts
    /// (tangent to the ball) and where it reaches the radius.
    pub fn taper(&self) -> (f64, f64, f64) {
        let k = self.cone;
        let sn = k / (1.0 + k * k).sqrt();
        let apex = self.tip * (1.0 - 1.0 / sn);
        (apex, self.tip * (1.0 - sn), apex + self.radius / k)
    }

    /// `by` thicker all round (thinner, below 0), its tip to be moved as much back along it (or
    /// on): a ball's, and a tapered ball's sides, are exactly so; a flat's end and a V's as it was.
    pub fn grown(&self, by: f64) -> ToolSolid {
        ToolSolid {
            radius: (self.radius + by).max(0.01),
            tip: if self.tip > 0.0 {
                (self.tip + by).max(0.005)
            } else {
                0.0
            },
            ..*self
        }
    }

    /// Where the line `o + s e` passes through the tool at tip `tip`, direction `dir` (unit).
    pub fn along(
        &self,
        tip: [f64; 3],
        dir: [f64; 3],
        o: [f64; 3],
        e: [f64; 3],
    ) -> Option<(f64, f64)> {
        if self.tip > 0.0 {
            // (convex: its ball, its cone and the cylinder above; the line's intervals joined)
            let up = |z: f64| [0, 1, 2].map(|k| tip[k] + dir[k] * z);
            let (apex, zt, zc) = self.taper();
            let top = zc.min(self.height);
            let ball = line_vs_segment(o, e, up(self.tip), dir, 0.0, self.tip, false);
            let cone = (top > zt)
                .then(|| line_vs_cone(o, e, up(apex), dir, self.cone, zt - apex, top - apex))
                .flatten();
            let cyl = (self.height > zc + 1e-12)
                .then(|| line_vs_segment(o, e, up(zc), dir, self.height - zc, self.radius, true))
                .flatten();
            [ball, cone, cyl]
                .into_iter()
                .flatten()
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        } else if self.ball {
            let c0 = [
                tip[0] + dir[0] * self.radius,
                tip[1] + dir[1] * self.radius,
                tip[2] + dir[2] * self.radius,
            ];
            line_vs_segment(
                o,
                e,
                c0,
                dir,
                (self.height - self.radius).max(0.0),
                self.radius,
                false,
            )
        } else if self.cone > 0.0 {
            // (convex: the cone below where it reaches its radius, the cylinder above; the
            // line's interval through each, joined)
            let ac = (self.radius / self.cone).min(self.height);
            let cyl = (self.height > ac + 1e-12).then(|| {
                let c0 = [
                    tip[0] + dir[0] * ac,
                    tip[1] + dir[1] * ac,
                    tip[2] + dir[2] * ac,
                ];
                line_vs_segment(o, e, c0, dir, self.height - ac, self.radius, true)
            });
            let cone = line_vs_cone(o, e, tip, dir, self.cone, 0.0, ac);
            match (cyl.flatten(), cone) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                (a, b) => a.or(b),
            }
        } else {
            line_vs_segment(o, e, tip, dir, self.height, self.radius, true)
        }
    }

    /// Its surface's outward normal at `q` (a point on it), at tip `tip`, direction `dir`
    /// (unit): a ball's from its centre, a V-bit's cone across its slope, else the flat end, the
    /// side or the top, whichever `q` is nearest.
    pub fn normal_at(&self, tip: [f64; 3], dir: [f64; 3], q: [f64; 3]) -> [f64; 3] {
        let unit = |v: [f64; 3]| {
            let l = dot(v, v).sqrt();
            if l < 1e-12 {
                dir
            } else {
                [v[0] / l, v[1] / l, v[2] / l]
            }
        };
        let v = sub(q, tip);
        let t = dot(v, dir);
        let rv = [v[0] - dir[0] * t, v[1] - dir[1] * t, v[2] - dir[2] * t];
        let rho = dot(rv, rv).sqrt();
        let radial = unit(rv);
        let top = (t - self.height).abs();
        if self.tip > 0.0 {
            let (_, zt, zc) = self.taper();
            if t < zt {
                let c = [0, 1, 2].map(|k| tip[k] + dir[k] * self.tip);
                return unit(sub(q, c));
            }
            if top < 1e-6 && rho < self.radius.min(self.cone * (t - self.taper().0)) - 1e-6 {
                return dir;
            }
            return if t <= zc + 1e-9 {
                unit([0, 1, 2].map(|k| radial[k] - dir[k] * self.cone))
            } else {
                radial
            };
        }
        if self.ball {
            if t < self.radius {
                let c = [
                    tip[0] + dir[0] * self.radius,
                    tip[1] + dir[1] * self.radius,
                    tip[2] + dir[2] * self.radius,
                ];
                return unit(sub(q, c));
            }
            return if top < (rho - self.radius).abs() {
                dir
            } else {
                radial
            };
        }
        if self.cone > 0.0 {
            let ac = (self.radius / self.cone).min(self.height);
            if t <= ac + 1e-9 {
                // (the cone: rho = k t; its gradient across)
                return unit([
                    radial[0] - dir[0] * self.cone,
                    radial[1] - dir[1] * self.cone,
                    radial[2] - dir[2] * self.cone,
                ]);
            }
        }
        let (bottom, side) = (t.abs(), (rho - self.radius).abs());
        if bottom <= side && bottom <= top {
            [-dir[0], -dir[1], -dir[2]]
        } else if top <= side {
            dir
        } else {
            radial
        }
    }

    /// The box round the tool at a pose.
    fn bounds(&self, tip: [f64; 3], dir: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let top = [
            tip[0] + dir[0] * self.height,
            tip[1] + dir[1] * self.height,
            tip[2] + dir[2] * self.height,
        ];
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for k in 0..3 {
            lo[k] = tip[k].min(top[k]) - self.radius;
            hi[k] = tip[k].max(top[k]) + self.radius;
        }
        (lo, hi)
    }
}

impl Dexel {
    /// A round bar of `radius` on the A axis, X from `-length` to 0, rays `h` apart.
    pub fn bar(radius: f64, length: f64, h: f64) -> Dexel {
        Dexel::bar_within(
            radius,
            length,
            h,
            [f64::NEG_INFINITY; 3],
            [f64::INFINITY; 3],
        )
    }

    /// [`Dexel::bar`] with only the rays that pass through the box `lo`..`hi` (on the same
    /// grid): what is in the box, for less.
    pub fn bar_within(radius: f64, length: f64, h: f64, lo: [f64; 3], hi: [f64; 3]) -> Dexel {
        let full = [-length - h, -radius - h, -radius - h];
        let full_n = [
            ((length + 2.0 * h) / h).ceil() as usize + 1,
            ((2.0 * radius + 2.0 * h) / h).ceil() as usize + 1,
            ((2.0 * radius + 2.0 * h) / h).ceil() as usize + 1,
        ];
        let skip = [0, 1, 2].map(|k| {
            let s = ((lo[k] - full[k]) / h).floor().clamp(0.0, 1e9) as usize;
            s.min(full_n[k] - 1)
        });
        let lo = [0, 1, 2].map(|k| full[k] + skip[k] as f64 * h);
        let n = [0, 1, 2].map(|k| {
            let want = (((hi[k] - lo[k]) / h).ceil().max(0.0) + 1.0).min(1e9) as usize;
            want.clamp(1, full_n[k] - skip[k])
        });
        let mut dx = Dexel {
            h,
            lo,
            n,
            rays: [Vec::new(), Vec::new(), Vec::new()],
            radius,
            cut_op: None,
            op: 0,
            normals: None,
        };
        let inside_yz = |y: f64, z: f64| y * y + z * z <= radius * radius;
        for d in 0..3 {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            let mut rays = vec![Vec::new(); n[a] * n[b]];
            for ia in 0..n[a] {
                for ib in 0..n[b] {
                    let (ca, cb) = (dx.coord(a, ia), dx.coord(b, ib));
                    let mut p = [0.0; 3];
                    p[a] = ca;
                    p[b] = cb;
                    let iv = match d {
                        // along X: the bar's length where (y, z) is inside its circle
                        0 => inside_yz(p[1], p[2]).then_some([-length, 0.0]),
                        // along Y or Z: the chord through the circle, X inside the bar
                        _ => {
                            let other = if d == 1 { p[2] } else { p[1] };
                            let x = p[0];
                            let half = radius * radius - other * other;
                            ((-length..=0.0).contains(&x) && half > 0.0)
                                .then(|| [-half.sqrt(), half.sqrt()])
                        }
                    };
                    if let Some([s, t]) = iv {
                        rays[ia * n[b] + ib].push([s as f32, t as f32]);
                    }
                }
            }
            dx.rays[d] = rays;
        }
        dx
    }

    /// Keep of the stock only what is inside the closed `solid` (its rays cut to where they
    /// cross it, inside by even-odd): a stock from a file (a flat blank on a fixture), not the
    /// round bar round it. Before any cut or tracking.
    pub fn carve(&mut self, solid: &crate::Mesh) {
        assert!(self.normals.is_none() && self.cut_op.is_none());
        // (off the grid's lines by a hair: a ray through an edge or a corner of two triangles
        // crosses one of them, not both or neither)
        const JA: f64 = 1.234_567e-7;
        const JB: f64 = 0.765_432_1e-7;
        for d in 0..3 {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            let mut hits: Vec<Vec<f64>> = vec![Vec::new(); self.rays[d].len()];
            for t in &solid.triangles {
                let (pa, pb) = (t.map(|v| v[a]), t.map(|v| v[b]));
                let den = (pa[1] - pa[0]) * (pb[2] - pb[0]) - (pa[2] - pa[0]) * (pb[1] - pb[0]);
                if den.abs() < 1e-18 {
                    continue;
                }
                let ra = self.range(
                    a,
                    pa.iter().fold(f64::INFINITY, |m, &v| m.min(v)) - JA,
                    pa.iter().fold(f64::NEG_INFINITY, |m, &v| m.max(v)) - JA,
                );
                let rb = self.range(
                    b,
                    pb.iter().fold(f64::INFINITY, |m, &v| m.min(v)) - JB,
                    pb.iter().fold(f64::NEG_INFINITY, |m, &v| m.max(v)) - JB,
                );
                for ia in ra {
                    for ib in rb.clone() {
                        let (ca, cb) = (self.coord(a, ia) + JA, self.coord(b, ib) + JB);
                        // (barycentric, in the plane across the ray)
                        let u =
                            ((ca - pa[0]) * (pb[2] - pb[0]) - (pa[2] - pa[0]) * (cb - pb[0])) / den;
                        let v =
                            ((pa[1] - pa[0]) * (cb - pb[0]) - (ca - pa[0]) * (pb[1] - pb[0])) / den;
                        if u < 0.0 || v < 0.0 || u + v > 1.0 {
                            continue;
                        }
                        let s = t[0][d] + u * (t[1][d] - t[0][d]) + v * (t[2][d] - t[0][d]);
                        hits[ia * self.n[b] + ib].push(s);
                    }
                }
            }
            for (ray, h) in self.rays[d].iter_mut().zip(hits.iter_mut()) {
                if ray.is_empty() {
                    continue;
                }
                h.sort_by(f64::total_cmp);
                let mut out = Vec::new();
                for w in h.as_chunks::<2>().0 {
                    for &[s, t] in ray.iter() {
                        let (lo, hi) = ((s as f64).max(w[0]), (t as f64).min(w[1]));
                        if hi > lo {
                            out.push([lo as f32, hi as f32]);
                        }
                    }
                }
                out.sort_by(|p, q| p[0].total_cmp(&q[0]));
                *ray = out;
            }
        }
    }

    fn coord(&self, k: usize, i: usize) -> f64 {
        self.lo[k] + i as f64 * self.h
    }

    fn range(&self, k: usize, lo: f64, hi: f64) -> std::ops::Range<usize> {
        let i0 = ((lo - self.lo[k]) / self.h).ceil().max(0.0) as usize;
        let i1 = ((hi - self.lo[k]) / self.h).floor();
        if i1 < 0.0 {
            return 0..0;
        }
        i0..(i1 as usize).min(self.n[k] - 1) + 1
    }

    /// Each ray the tool crosses, and where along it: `f(family, ray, from, to)`.
    fn crossing(
        &self,
        tool: &ToolSolid,
        tip: [f64; 3],
        dir: [f64; 3],
        mut f: impl FnMut(usize, usize, f64, f64),
    ) {
        let (lo, hi) = tool.bounds(tip, dir);
        for d in 0..3 {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            for ia in self.range(a, lo[a], hi[a]) {
                for ib in self.range(b, lo[b], hi[b]) {
                    let mut o = [0.0; 3];
                    o[a] = self.coord(a, ia);
                    o[b] = self.coord(b, ib);
                    if let Some((s0, s1)) = tool.along(tip, dir, o, axis(d)) {
                        f(d, ia * self.n[b] + ib, s0, s1);
                    }
                }
            }
        }
    }

    /// The tool at a pose cut to the part of it inside the bar's radius (None: none of it).
    pub fn within_bar(&self, t: &ToolSolid, tip: [f64; 3], dir: [f64; 3]) -> Option<ToolSolid> {
        // (along the tool from its tip: where it leaves the bar's cylinder, grown by its radius)
        let r = self.radius + t.radius + self.h;
        let (py, pz, dy, dz) = (tip[1], tip[2], dir[1], dir[2]);
        let a = dy * dy + dz * dz;
        let b = 2.0 * (py * dy + pz * dz);
        let c = py * py + pz * pz - r * r;
        if a < 1e-12 {
            // (along the axis: in or out all its length)
            return (c <= 0.0).then_some(*t);
        }
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return None;
        }
        let q = disc.sqrt();
        let (s0, s1) = ((-b - q) / (2.0 * a), (-b + q) / (2.0 * a));
        if s1 < 0.0 || s0 > t.height {
            return None;
        }
        // (the tip end kept as it is: a tool reaching in from outside keeps all of it)
        Some(ToolSolid {
            height: t.height.min(s1.max(0.0)).max(t.radius.min(t.height)),
            ..*t
        })
    }

    /// The memory it holds (bytes, about): its rays and its colours.
    pub fn bytes(&self) -> usize {
        let rays: usize = self
            .rays
            .iter()
            .flatten()
            .map(|r| 24 + 8 * r.capacity())
            .sum();
        let normals: usize = self.normals.as_ref().map_or(0, |nm| {
            nm.iter().flatten().map(|r| 24 + 16 * r.capacity()).sum()
        });
        rays + normals + self.cut_op.as_ref().map_or(0, |o| 2 * o.len())
    }

    /// Keep which operation last cut at each grid point (the playback's colours by operation);
    /// [`SurfaceMesh::ops`] then says it at each vertex.
    pub fn track_ops(&mut self) {
        self.cut_op = Some(vec![0; self.n[0] * self.n[1] * self.n[2]]);
    }

    /// Keep each ray end's outward normal (the playback's surface drawn with its creases: see
    /// [`Dexel::surface_mesh`]): the bar's own (its ends along X, its round side), then the
    /// tool's surface wherever a cut ends a ray. Only [`Dexel::subtract`] keeps them up.
    pub fn track_normals(&mut self) {
        let mut all: [Vec<Vec<[u64; 2]>>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for d in 0..3 {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            all[d] = self.rays[d]
                .iter()
                .enumerate()
                .map(|(k, ray)| {
                    let mut p = [0.0; 3];
                    p[a] = self.coord(a, k / self.n[b]);
                    p[b] = self.coord(b, k % self.n[b]);
                    ray.iter()
                        .map(|&[s0, s1]| {
                            let at = |sv: f32, sign: f64| {
                                if d == 0 {
                                    return pack_normal([sign, 0.0, 0.0]) as u64 | END_NORMAL;
                                }
                                let mut q = p;
                                q[d] = sv as f64;
                                pack_normal([0.0, q[1], q[2]]) as u64 | END_NORMAL
                            };
                            [at(s0, -1.0), at(s1, 1.0)]
                        })
                        .collect()
                })
                .collect();
        }
        self.normals = Some(all);
    }

    /// Takes the tool at a pose out of the stock; returns the volume taken (mm3, the mean of
    /// the three families' estimates).
    pub fn subtract(&mut self, tool: &ToolSolid, tip: [f64; 3], dir: [f64; 3]) -> f64 {
        let mut cuts: Vec<(usize, usize, f64, f64)> = Vec::new();
        self.crossing(tool, tip, dir, |d, k, s0, s1| cuts.push((d, k, s0, s1)));
        let mut taken = 0.0;
        let (n, lo, h, op) = (self.n, self.lo, self.h, self.op);
        for (d, k, s0, s1) in cuts {
            // (the surface kept: the ends the cut makes face into the tool)
            if let Some(nm) = self.normals.as_mut() {
                let ray = &self.rays[d][k];
                let (f0, f1) = (s0 as f32, s1 as f32);
                if !ray.is_empty() && ray.iter().any(|&[a, b]| b > f0 && a < f1) {
                    let (a, b) = ((d + 1) % 3, (d + 2) % 3);
                    let mut p = [0.0; 3];
                    p[a] = lo[a] + (k / n[b]) as f64 * h;
                    p[b] = lo[b] + (k % n[b]) as f64 * h;
                    let face = |sv: f64| {
                        let mut q = p;
                        q[d] = sv;
                        let t = tool.normal_at(tip, dir, q);
                        pack_normal([-t[0], -t[1], -t[2]]) as u64 | (op as u64) << 32 | END_NORMAL
                    };
                    let (e0, e1) = (face(s0), face(s1));
                    let old = &nm[d][k];
                    let mut out_n = Vec::with_capacity(ray.len() + 1);
                    for (i, &[ra, rb]) in ray.iter().enumerate() {
                        let [na, nb] = old.get(i).copied().unwrap_or([0, 0]);
                        if rb <= f0 || ra >= f1 {
                            out_n.push([na, nb]);
                            continue;
                        }
                        if ra < f0 {
                            out_n.push([na, e0]);
                        }
                        if rb > f1 {
                            out_n.push([e1, nb]);
                        }
                    }
                    nm[d][k] = out_n;
                }
            }
            let ray = &mut self.rays[d][k];
            if ray.is_empty() {
                continue;
            }
            let (s0, s1) = (s0 as f32, s1 as f32);
            // (most rays the tool crosses it has already cleared: nothing to take, nothing made
            // again; a long playback's seek spent most of its time copying them)
            if !ray.iter().any(|&[a, b]| b > s0 && a < s1) {
                continue;
            }
            let mut out: Vec<[f32; 2]> = Vec::with_capacity(ray.len() + 1);
            for &[a, b] in ray.iter() {
                if b <= s0 || a >= s1 {
                    out.push([a, b]);
                    continue;
                }
                taken += (b.min(s1) - a.max(s0)) as f64;
                // (the grid points along the ray it took: cut by this operation)
                if let Some(ops) = self.cut_op.as_mut() {
                    let (ab, bb) = ((d + 1) % 3, (d + 2) % 3);
                    let mut g = [0usize; 3];
                    g[ab] = k / n[bb];
                    g[bb] = k % n[bb];
                    let i0 = (((a.max(s0) as f64) - lo[d]) / h).ceil().max(0.0) as usize;
                    let i1 = (((b.min(s1) as f64) - lo[d]) / h).floor();
                    if i1 >= 0.0 {
                        for i in i0..=(i1 as usize).min(n[d] - 1) {
                            g[d] = i;
                            ops[(g[0] * n[1] + g[1]) * n[2] + g[2]] = op;
                        }
                    }
                }
                if a < s0 {
                    out.push([a, s0]);
                }
                if b > s1 {
                    out.push([s1, b]);
                }
            }
            *ray = out;
        }
        taken * self.h * self.h / 3.0
    }

    /// As [`Dexel::subtract`], keeping each ray it changed as it was in `log`, for
    /// [`Dexel::restore`].
    pub fn subtract_logged(
        &mut self,
        tool: &ToolSolid,
        tip: [f64; 3],
        dir: [f64; 3],
        log: &mut Vec<(usize, usize, Vec<[f32; 2]>)>,
    ) -> f64 {
        // (the normals not kept up here: dropped rather than wrong)
        self.normals = None;
        let mut cuts: Vec<(usize, usize, f64, f64)> = Vec::new();
        self.crossing(tool, tip, dir, |d, k, s0, s1| cuts.push((d, k, s0, s1)));
        let mut taken = 0.0;
        for (d, k, s0, s1) in cuts {
            let ray = &self.rays[d][k];
            let (s0, s1) = (s0 as f32, s1 as f32);
            if !ray.iter().any(|&[a, b]| b > s0 && a < s1) {
                continue;
            }
            let mut out: Vec<[f32; 2]> = Vec::with_capacity(ray.len() + 1);
            for &[a, b] in ray.iter() {
                if b <= s0 || a >= s1 {
                    out.push([a, b]);
                    continue;
                }
                taken += (b.min(s1) - a.max(s0)) as f64;
                if a < s0 {
                    out.push([a, s0]);
                }
                if b > s1 {
                    out.push([s1, b]);
                }
            }
            log.push((d, k, std::mem::replace(&mut self.rays[d][k], out)));
        }
        taken * self.h * self.h / 3.0
    }

    /// Puts back what [`Dexel::subtract_logged`] took, latest first.
    pub fn restore(&mut self, log: Vec<(usize, usize, Vec<[f32; 2]>)>) {
        for (d, k, ray) in log.into_iter().rev() {
            self.rays[d][k] = ray;
        }
    }

    /// The stock inside the tool at a pose (mm3, as [`Dexel::subtract`] would take), without
    /// taking it.
    pub fn inside(&self, tool: &ToolSolid, tip: [f64; 3], dir: [f64; 3]) -> f64 {
        let mut v = 0.0;
        self.crossing(tool, tip, dir, |d, k, s0, s1| {
            for &[a, b] in &self.rays[d][k] {
                let (a, b) = (a as f64, b as f64);
                if b > s0 && a < s1 {
                    v += b.min(s1) - a.max(s0);
                }
            }
        });
        v * self.h * self.h / 3.0
    }

    /// The stock's volume (mm3, the mean of the three families').
    pub fn volume(&self) -> f64 {
        let mut v = 0.0;
        for fam in &self.rays {
            for ray in fam {
                for &[a, b] in ray {
                    v += (b - a) as f64;
                }
            }
        }
        v * self.h * self.h / 3.0
    }

    /// Where along the ray from the axis at X `x`, part angle `phi_deg` (0: +Y, 90: +Z), the
    /// stock ends furthest out (0: none), up to `r_max`: sampled every `step` mm on the
    /// nearest rays.
    pub fn radial_top(&self, x: f64, phi_deg: f64, r_max: f64, step: f64) -> f64 {
        let (s, c) = phi_deg.to_radians().sin_cos();
        let mut r = r_max;
        while r > 0.0 {
            if self.solid_at([x, r * c, r * s]) {
                return r;
            }
            r -= step;
        }
        0.0
    }

    /// Seen from above with the part turned to A `a_deg` (the tool along machine +Z): the
    /// stock's top and bottom on the vertical line through machine (x, y), between `z_lo`
    /// and `z_hi`, sampled every `step` mm; None where the line misses it.
    pub fn column(
        &self,
        x: f64,
        y: f64,
        a_deg: f64,
        z_lo: f64,
        z_hi: f64,
        step: f64,
    ) -> Option<(f64, f64)> {
        let at = |z: f64| {
            let (p, _) = pose(x, y, z, a_deg);
            self.solid_at(p)
        };
        let mut top = None;
        let mut z = z_hi;
        while z >= z_lo {
            if at(z) {
                top = Some(z);
                break;
            }
            z -= step;
        }
        let top = top?;
        let mut z = z_lo;
        while z <= top {
            if at(z) {
                return Some((top, z));
            }
            z += step;
        }
        Some((top, top))
    }

    /// The stock's surface as the rays see it: each interval's two ends, in the part frame.
    /// (Intervals less than a ray's spacing apart count as one: a tool grazing a ray leaves a
    /// hairline gap in it, not a surface; a check of what is left read those inside the part
    /// as stock left on it.)
    pub fn surface_points(&self) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for d in 0..3 {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            for (k, ray) in self.rays[d].iter().enumerate() {
                let (ia, ib) = (k / self.n[b], k % self.n[b]);
                let mut merged: Vec<[f32; 2]> = Vec::with_capacity(ray.len());
                for &[s0, s1] in ray {
                    match merged.last_mut() {
                        Some(m) if (s0 - m[1]) < self.h as f32 => m[1] = m[1].max(s1),
                        _ => merged.push([s0, s1]),
                    }
                }
                for &[s0, s1] in &merged {
                    for s in [s0, s1] {
                        let mut p = [0.0; 3];
                        p[a] = self.coord(a, ia);
                        p[b] = self.coord(b, ib);
                        p[d] = s as f64;
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    /// The stock's surface as a triangle mesh (surface nets on the rays' grid): a vertex in
    /// each cell the surface passes through, at the mean of where it crosses the cell's edges
    /// (each edge lies on a ray, so where is exact, not guessed), and two triangles across
    /// each edge it crosses, wound outward. Gaps in a ray narrower than half its spacing
    /// (a tool grazing it) are closed first.
    pub fn surface_mesh(&self) -> SurfaceMesh {
        self.surface_mesh_region([0, 0, 0], self.n)
    }

    /// [`Dexel::surface_mesh`], `units` of work ([`crate::work`]) told as its rows are made.
    pub fn surface_mesh_working(&self, units: usize) -> SurfaceMesh {
        self.mesh_region([0, 0, 0], self.n, units)
    }

    /// [`Dexel::surface_mesh`] of a region only: the triangles across the edges from the grid
    /// points `lo` (in) to `hi` (out), each axis; the regions of a partition of the grid give
    /// the whole surface between them (a playback remeshes only where the tool went).
    pub fn surface_mesh_region(&self, lo: [usize; 3], hi: [usize; 3]) -> SurfaceMesh {
        self.mesh_region(lo, hi, 0)
    }

    fn mesh_region(&self, lo: [usize; 3], hi: [usize; 3], units: usize) -> SurfaceMesh {
        let n = self.n;
        let h = self.h;
        let hi = [0, 1, 2].map(|k| hi[k].min(n[k]));
        let mut out = SurfaceMesh::default();
        if (0..3).any(|k| lo[k] >= hi[k]) {
            return out;
        }
        // the points looked at: the region, two before it and two after (the cells round its
        // edges, and theirs beside them: a vertex is smoothed towards its neighbours')
        let b0 = [0, 1, 2].map(|k| lo[k].saturating_sub(2));
        let b1 = [0, 1, 2].map(|k| (hi[k] + 2).min(n[k]));
        let span = [0, 1, 2].map(|k| b1[k] - b0[k]);
        // (a ray's intervals, gaps under half a cell closed, and their ends' normals when kept)
        let merge = |ray: &[[f32; 2]], nm: Option<&Vec<[u64; 2]>>| {
            let mut m: Vec<[f32; 2]> = Vec::with_capacity(ray.len());
            let mut mn: Vec<[u64; 2]> = Vec::with_capacity(ray.len());
            for (i, &[s0, s1]) in ray.iter().enumerate() {
                let e = nm.and_then(|v| v.get(i).copied()).unwrap_or([0, 0]);
                match m.last_mut() {
                    Some(l) if s0 - l[1] < 0.5 * h as f32 => {
                        if s1 > l[1] {
                            l[1] = s1;
                            if let Some(ln) = mn.last_mut() {
                                ln[1] = e[1];
                            }
                        }
                    }
                    _ => {
                        m.push([s0, s1]);
                        mn.push(e);
                    }
                }
            }
            (m, mn)
        };
        let kept = self.normals.as_ref();
        // the rays of each family through the box, gaps closed: keyed by their two indices
        let mut ends: [Vec<Vec<[u64; 2]>>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let rays: [Vec<Vec<[f32; 2]>>; 3] = [0, 1, 2].map(|d| {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            let mut v = Vec::with_capacity(span[a] * span[b]);
            let mut vn = Vec::with_capacity(span[a] * span[b]);
            for ia in b0[a]..b1[a] {
                for ib in b0[b]..b1[b] {
                    let k = ia * n[b] + ib;
                    let (m, mn) = merge(&self.rays[d][k], kept.map(|nm| &nm[d][k]));
                    v.push(m);
                    vn.push(mn);
                }
            }
            ends[d] = vn;
            v
        });
        let ends = ends;
        let ray = |d: usize, g: [usize; 3]| {
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            &rays[d][(g[a] - b0[a]) * span[b] + (g[b] - b0[b])]
        };
        // the box's points inside (from the X rays)
        let idx =
            |g: [usize; 3]| ((g[0] - b0[0]) * span[1] + (g[1] - b0[1])) * span[2] + (g[2] - b0[2]);
        let mut inside = vec![0u64; (span[0] * span[1] * span[2]).div_ceil(64)];
        for j in b0[1]..b1[1] {
            for k in b0[2]..b1[2] {
                for &[s0, s1] in ray(0, [b0[0], j, k]) {
                    let i0 = ((((s0 as f64) - self.lo[0]) / h).ceil().max(0.0) as usize).max(b0[0]);
                    let i1 = (((s1 as f64) - self.lo[0]) / h).floor();
                    if i1 < 0.0 {
                        continue;
                    }
                    for i in i0..=(i1 as usize).min(b1[0] - 1) {
                        let q = idx([i, j, k]);
                        inside[q / 64] |= 1 << (q % 64);
                    }
                }
            }
        }
        let at = |g: [usize; 3]| {
            let q = idx(g);
            inside[q / 64] >> (q % 64) & 1 == 1
        };
        // where the surface crosses the edge from grid point g along axis d, and (its ends'
        // normals kept) the surface's normal there and the operation that cut it
        let ends_kept = kept.is_some();
        let crossing = |d: usize, g: [usize; 3]| -> ([f64; 3], Option<[f64; 3]>, Option<u16>) {
            let mut p = [0, 1, 2].map(|c| self.coord(c, g[c]));
            let (lo_d, hi_d) = (p[d], p[d] + h);
            let mut s = lo_d + 0.5 * h;
            let mut best = f64::INFINITY;
            let mut normal = None;
            let mut by = None;
            let (a, b) = ((d + 1) % 3, (d + 2) % 3);
            let idx = (g[a] - b0[a]) * span[b] + (g[b] - b0[b]);
            for (i, &[s0, s1]) in rays[d][idx].iter().enumerate() {
                for (e, end) in [(s0 as f64, 0), (s1 as f64, 1)] {
                    if e >= lo_d - 1e-9 && e <= hi_d + 1e-9 {
                        let off = (e - (lo_d + 0.5 * h)).abs();
                        if off < best {
                            best = off;
                            s = e;
                            let e = ends[d][idx].get(i).map(|en| en[end]).filter(|_| ends_kept);
                            normal = e
                                .filter(|&v| v & END_NORMAL != 0)
                                .map(|v| unpack_normal(v as u32));
                            by = e.map(|v| (v >> 32) as u16);
                        }
                    }
                }
            }
            p[d] = s.clamp(lo_d, hi_d);
            (p, normal, by)
        };
        // a cell's point, before smoothing: the mean of its edges' crossings; its normal for
        // the shading, the mean of theirs (the tool's surface, when the ends keep it); and the
        // operation that cut most of them, when kept (made when first wanted)
        type Based = ([f64; 3], Option<[f64; 3]>, Option<u16>);
        let mut based: std::collections::HashMap<[usize; 3], Based> = Default::default();
        let mut base = |c: [usize; 3]| -> Based {
            if let Some(&v) = based.get(&c) {
                return v;
            }
            let mut sum = [0.0; 3];
            let mut cnt = 0.0;
            let mut nsum = [0.0f64; 3];
            let mut byc: Vec<u16> = Vec::new();
            let mut all = ends_kept;
            for d in 0..3 {
                let (a, b) = ((d + 1) % 3, (d + 2) % 3);
                for (ua, ub) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let mut g0 = c;
                    g0[a] += ua;
                    g0[b] += ub;
                    let mut g1 = g0;
                    g1[d] += 1;
                    if at(g0) != at(g1) {
                        let (p, nrm, by) = crossing(d, g0);
                        byc.extend(by);
                        for t in 0..3 {
                            sum[t] += p[t];
                            nsum[t] += nrm.map_or(0.0, |v| v[t]);
                        }
                        all &= nrm.is_some();
                        cnt += 1.0;
                    }
                }
            }
            let mean = if cnt > 0.0 {
                sum.map(|v| v / cnt)
            } else {
                [0, 1, 2].map(|t| self.coord(t, c[t]) + 0.5 * h)
            };
            let nl = dot(nsum, nsum).sqrt();
            let normal = (all && cnt > 0.0 && nl > 1e-6).then(|| nsum.map(|v| v / nl));
            byc.sort_unstable();
            let mut most = None;
            let (mut best, mut run) = (0usize, 0usize);
            for (i, &o) in byc.iter().enumerate() {
                run = if i > 0 && byc[i - 1] == o { run + 1 } else { 1 };
                if run >= best {
                    best = run;
                    most = Some(o);
                }
            }
            let v = (mean, normal, most);
            based.insert(c, v);
            v
        };
        let mut vert: std::collections::HashMap<[usize; 3], u32> = Default::default();
        // a cell's vertex: its point halfway to the mean of its neighbours' (the cells beside
        // it the surface runs on into), kept in the cell: the grid's terracing smoothed off, the
        // same in every tile
        let mut vertex = |out: &mut SurfaceMesh, c: [usize; 3]| -> u32 {
            if let Some(&v) = vert.get(&c) {
                return v;
            }
            let (own, normal, most) = base(c);
            let mut p = own;
            // (its shading normal likewise: its own and its neighbours', the tool's marks under
            // a cell (a ball's scallops caught at one grid point and not the next) smoothed off)
            let mut nsum = normal.unwrap_or([0.0; 3]);
            {
                let (mut sum, mut cnt) = ([0.0; 3], 0.0);
                for t in 0..3 {
                    let (a, b) = ((t + 1) % 3, (t + 2) % 3);
                    for up in [false, true] {
                        // (the face between them, and its cell beyond, inside the grid)
                        if (!up && c[t] == 0) || (up && c[t] + 2 >= n[t]) {
                            continue;
                        }
                        let mut nb = c;
                        nb[t] = if up { c[t] + 1 } else { c[t] - 1 };
                        if (0..3).any(|k| nb[k] < b0[k] || nb[k] + 1 >= b1[k]) {
                            continue;
                        }
                        let face = if up { c[t] + 1 } else { c[t] };
                        let mut joined = false;
                        for (e, o) in [(a, b), (b, a)] {
                            for uo in [0, 1] {
                                let mut g0 = c;
                                g0[t] = face;
                                g0[o] = c[o] + uo;
                                let mut g1 = g0;
                                g1[e] += 1;
                                joined |= at(g0) != at(g1);
                            }
                        }
                        if joined {
                            let (q, qn, _) = base(nb);
                            for k in 0..3 {
                                sum[k] += q[k];
                                nsum[k] += qn.map_or(0.0, |v| v[k]);
                            }
                            cnt += 1.0;
                        }
                    }
                }
                if cnt > 0.0 {
                    p = [0, 1, 2].map(|k| {
                        let lo = self.coord(k, c[k]);
                        (0.5 * own[k] + 0.5 * sum[k] / cnt).clamp(lo, lo + h)
                    });
                }
            }
            let v = (out.positions.len() / 3) as u32;
            out.positions.extend(p.map(|x| x as f32));
            if ends_kept {
                let l = dot(nsum, nsum).sqrt();
                let nv = if normal.is_some() && l > 1e-6 {
                    nsum.map(|v| v / l)
                } else {
                    [0.0; 3]
                };
                out.normals.extend(nv.map(|x| x as f32));
            }
            // (its colour: the operation that cut most of its crossings, when the ray ends keep
            // it; else the latest that cut a corner of its cell, a finish thinner than the grid
            // then caught at some corners and not others: its edge sawn)
            if let (Some(_), Some(m)) = (self.cut_op.as_ref(), most) {
                out.ops.push(m);
            } else if let Some(ops) = self.cut_op.as_ref() {
                let mut o = 0u16;
                for (ua, ub, uc) in [
                    (0, 0, 0),
                    (1, 0, 0),
                    (0, 1, 0),
                    (1, 1, 0),
                    (0, 0, 1),
                    (1, 0, 1),
                    (0, 1, 1),
                    (1, 1, 1),
                ] {
                    let g = [c[0] + ua, c[1] + ub, c[2] + uc];
                    if g[0] < n[0] && g[1] < n[1] && g[2] < n[2] {
                        o = o.max(ops[(g[0] * n[1] + g[1]) * n[2] + g[2]]);
                    }
                }
                out.ops.push(o);
            }
            vert.insert(c, v);
            v
        };
        let rows = hi[0] - lo[0];
        for i in lo[0]..hi[0] {
            if units > 0 {
                let r = i - lo[0];
                crate::work(units * (r + 1) / rows - units * r / rows);
            }
            for j in lo[1]..hi[1] {
                for k in lo[2]..hi[2] {
                    let g = [i, j, k];
                    let here = at(g);
                    for d in 0..3 {
                        if g[d] + 1 >= n[d] {
                            continue;
                        }
                        let mut g1 = g;
                        g1[d] += 1;
                        if here == at(g1) {
                            continue;
                        }
                        let (a, b) = ((d + 1) % 3, (d + 2) % 3);
                        // (the four cells round the edge inside the grid)
                        if g[a] == 0 || g[b] == 0 || g[a] + 1 >= n[a] || g[b] + 1 >= n[b] {
                            continue;
                        }
                        // the four cells round the edge, counter-clockwise about +d
                        let cell = |ua: usize, ub: usize| {
                            let mut c = g;
                            c[a] = g[a] - 1 + ua;
                            c[b] = g[b] - 1 + ub;
                            c
                        };
                        let q = [
                            vertex(&mut out, cell(0, 0)),
                            vertex(&mut out, cell(1, 0)),
                            vertex(&mut out, cell(1, 1)),
                            vertex(&mut out, cell(0, 1)),
                        ];
                        // (outward: +d where the stock ends going up d)
                        if here {
                            out.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
                        } else {
                            out.indices.extend([q[0], q[2], q[1], q[0], q[3], q[2]]);
                        }
                    }
                }
            }
        }
        out
    }

    /// Whether a point is in the stock (the X-family ray nearest it).
    pub fn solid_at(&self, p: [f64; 3]) -> bool {
        let iy = ((p[1] - self.lo[1]) / self.h).round();
        let iz = ((p[2] - self.lo[2]) / self.h).round();
        if iy < 0.0 || iz < 0.0 || iy as usize >= self.n[1] || iz as usize >= self.n[2] {
            return false;
        }
        let k = iy as usize * self.n[2] + iz as usize;
        let x = p[0] as f32;
        self.rays[0][k].iter().any(|&[a, b]| a <= x && x <= b)
    }
}

/// A rapid into the stock by less than this (mm) is clear of it: the tool along a wall it cut,
/// the stock's rays and the sampling of the cut leaving thousandths of it.
pub const GRAZE: f64 = 0.01;

/// A triangle mesh: xyz per vertex, three vertices a triangle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfaceMesh {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    /// Each vertex's last cutting operation (tag; 0: uncut), when the stock keeps them.
    pub ops: Vec<u16>,
    /// Each vertex's normal for the shading (xyz; zero: none, the triangles' to be taken),
    /// when the stock keeps its surface's normals.
    pub normals: Vec<f32>,
}

/// What a replay of moves through the stock found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Replay {
    /// Rapid moves that would pass through the stock (more than a trace): their move index
    /// and program.
    pub rapid_hits: Vec<(u16, usize)>,
    /// Rapid moves not through it by the slack but into it by more than [`GRAZE`]: a graze.
    pub rapid_grazes: Vec<(u16, usize)>,
    /// Per operation (its tag, as [`crate::sim::Segment::op`]): the biggest bite, stock taken
    /// per mm of travel (mm3/mm), and the move index where.
    pub worst_bite: Vec<(u16, f64, usize)>,
    /// Per operation, the feed moves that take more than [`HEAVY`] times their tool's normal
    /// bite ([`ToolSolid::normal_bite`]).
    pub heavy: Vec<Heavy>,
}

/// A feed move taking more than this many times its tool's normal bite is overloaded: said
/// (Mar's impeller-6, its roughing stopped where its tool reaches: the ball finish after it
/// took up to 5.7 times its bite).
pub const HEAVY: f64 = 2.0;

/// An operation's overloaded moves (see [`Replay::heavy`]).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Heavy {
    pub program: u16,
    /// Operation id + 1, as [`crate::sim::Segment::op`].
    pub op: u16,
    pub tool: u32,
    /// Feed moves over [`HEAVY`] times the normal bite.
    pub moves: usize,
    /// The most, as a multiple of the normal bite, and its move.
    pub worst: f64,
    pub worst_move: usize,
    pub first_move: usize,
    /// The first of them ([`FEW`] at most) and how much each takes: looked at again on finer rays.
    #[serde(skip)]
    pub first: Vec<(usize, f64)>,
}

/// An operation with no more overloaded moves than this has them looked at again on finer rays:
/// a shallow ramp that crosses a layer of rays takes all of it in one step.
pub const FEW: usize = 3;

/// The tool's tip and direction a fraction `f` along a move from `from`.
pub fn seg_at(seg: &crate::sim::Segment, from: [f64; 3], f: f64) -> ([f64; 3], [f64; 3]) {
    let p = [0, 1, 2].map(|k| from[k] + (seg.to[k] - from[k]) * f);
    match seg.index_a {
        // (a pose that turns as it goes: A from where it started)
        Some(a) => pose(
            p[0],
            p[1],
            p[2],
            seg.a_from.map_or(a, |a0| a0 + (a - a0) * f),
        ),
        None => pose(p[0], 0.0, p[1], p[2]),
    }
}

/// The box round the tool `t` all along a move (sampled at most 0.25 mm apart), grown by
/// `margin`.
pub fn sweep_box(
    seg: &crate::sim::Segment,
    t: &ToolSolid,
    margin: f64,
) -> Option<([f64; 3], [f64; 3])> {
    let from = seg.from?;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let (a, _) = seg_at(seg, from, 0.0);
    let (b, _) = seg_at(seg, from, 1.0);
    let chord = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
    let turn = match seg.index_a {
        Some(a) => seg.a_from.map_or(0.0, |a0| (a - a0).abs()),
        None => (seg.to[2] - from[2]).abs(),
    };
    let reach = from[1].abs().max(seg.to[1].abs()) + t.height + t.radius;
    let n = ((chord.max(turn.to_radians() * reach) / 0.25).ceil() as usize).clamp(1, 100_000);
    for i in 0..=n {
        let (tip, dir) = seg_at(seg, from, i as f64 / n as f64);
        let (l, h) = t.bounds(tip, dir);
        for k in 0..3 {
            lo[k] = lo[k].min(l[k] - margin);
            hi[k] = hi[k].max(h[k] + margin);
        }
    }
    Some((lo, hi))
}

/// A move's length as the tool's tip travels it (the arc at its radius for turns), from `from`.
pub fn seg_len(seg: &crate::sim::Segment, from: [f64; 3]) -> f64 {
    match seg.index_a {
        Some(_) => (0..3)
            .map(|k| (seg.to[k] - from[k]).powi(2))
            .sum::<f64>()
            .sqrt(),
        None => {
            let arc = 0.5 * (from[1] + seg.to[1]).abs() * (seg.to[2] - from[2]).to_radians().abs();
            ((seg.to[0] - from[0]).powi(2) + (seg.to[1] - from[1]).powi(2))
                .sqrt()
                .max(arc)
        }
    }
}

/// Replays `segs` (in order) through the stock: feed moves take the tool out of it, sampled
/// at most `step` mm apart; rapids must pass clear of it (`slack` mm narrower and higher).
pub fn replay(
    dx: &mut Dexel,
    segs: &[crate::sim::Segment],
    tool_for: &dyn Fn(u32) -> Option<ToolSolid>,
    step: f64,
    slack: f64,
) -> Replay {
    let mut out = Replay::default();
    // (a bite is what the tool takes per mm its tip moved since the last place it cut from)
    let mut last: Option<[f64; 3]> = None;
    for (k, seg) in segs.iter().enumerate() {
        crate::work(1);
        crate::phase_step("stock cut", k, segs.len());
        let (Some(from), Some(t)) = (seg.from, seg.tool.and_then(tool_for)) else {
            continue;
        };
        // tip and direction at a parameter along the move
        let at = |f: f64| seg_at(seg, from, f);
        let len = seg_len(seg, from);
        let n = ((len / step).ceil() as usize).max(1);
        let d = len / n as f64;
        if seg.rapid {
            // (the tool thinned by `by` and lifted as much: in the stock deeper than that)
            let into = |by: f64| {
                let thin = t.grown(-by);
                (0..=n).any(|i| {
                    let (tip, dir) = at(i as f64 / n as f64);
                    let tip = [
                        tip[0] + dir[0] * by,
                        tip[1] + dir[1] * by,
                        tip[2] + dir[2] * by,
                    ];
                    dx.inside(&thin, tip, dir) > 1e-3
                })
            };
            if into(slack) {
                out.rapid_hits.push((seg.program, seg.move_index));
            } else if slack > GRAZE && into(GRAZE) {
                out.rapid_grazes.push((seg.program, seg.move_index));
            }
            last = Some(at(1.0).0);
            continue;
        }
        let _ = d;
        dx.op = seg.op;
        let mut most = 0.0f64;
        for i in 1..=n {
            let (tip, dir) = at(i as f64 / n as f64);
            let moved = last.map_or(step, |q: [f64; 3]| {
                ((tip[0] - q[0]).powi(2) + (tip[1] - q[1]).powi(2) + (tip[2] - q[2]).powi(2)).sqrt()
            });
            last = Some(tip);
            // (only as much of the tool as reaches into the bar: the rest of its length, out
            // past the bar's radius, takes nothing, and its rays cost as much as any)
            let Some(tc) = dx.within_bar(&t, tip, dir) else {
                continue;
            };
            let bite = dx.subtract(&tc, tip, dir) / moved.max(0.05);
            most = most.max(bite);
            match out.worst_bite.iter_mut().find(|w| w.0 == seg.op) {
                Some(w) if bite > w.1 => *w = (seg.op, bite, seg.move_index),
                Some(_) => {}
                None => out.worst_bite.push((seg.op, bite, seg.move_index)),
            }
        }
        // (more than HEAVY times its tool's normal bite: counted, with the worst and the first)
        let ratio = most / t.normal_bite();
        if ratio > HEAVY {
            match out
                .heavy
                .iter_mut()
                .find(|h| h.program == seg.program && h.op == seg.op)
            {
                Some(h) => {
                    h.moves += 1;
                    if h.first.len() < FEW {
                        h.first.push((seg.move_index, ratio));
                    }
                    if ratio > h.worst {
                        h.worst = ratio;
                        h.worst_move = seg.move_index;
                    }
                }
                None => out.heavy.push(Heavy {
                    program: seg.program,
                    op: seg.op,
                    tool: seg.tool.unwrap_or(0),
                    moves: 1,
                    worst: ratio,
                    worst_move: seg.move_index,
                    first_move: seg.move_index,
                    first: vec![(seg.move_index, ratio)],
                }),
            }
        }
    }
    out
}

/// The tool's poses along a move (tip and direction, the part's frame), at most `step` mm
/// of the tip's travel apart, both ends included (only its end when where it starts is not
/// known).
pub fn seg_poses(seg: &crate::sim::Segment, step: f64) -> Vec<([f64; 3], [f64; 3])> {
    let Some(from) = seg.from else {
        return vec![seg_at(seg, seg.to, 1.0)];
    };
    let n = ((seg_len(seg, from) / step.max(1e-3)).ceil() as usize).max(1);
    (0..=n)
        .map(|k| seg_at(seg, from, k as f64 / n as f64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_carved_to_a_solid_keeps_only_the_solid() {
        // (a flat blank above the axis on a block of a fixture, two closed boxes touching)
        let cuboid = |lo: [f64; 3], hi: [f64; 3]| {
            let p = |k: usize| [0, 1, 2].map(|c| if k >> c & 1 == 0 { lo[c] } else { hi[c] });
            [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ]
            .iter()
            .flat_map(|f| [[p(f[0]), p(f[1]), p(f[2])], [p(f[0]), p(f[2]), p(f[3])]])
            .collect::<Vec<_>>()
        };
        let mut t = cuboid([-60.0, -20.0, 6.0], [-10.0, 20.0, 15.0]);
        t.extend(cuboid([-62.0, -12.0, -6.0], [-8.0, 12.0, 6.0]));
        let solid = crate::Mesh {
            triangles: t,
            faces: vec![],
        };
        let r = solid.max_radius();
        let mut dx = Dexel::bar(r, 62.0, 0.2);
        let bar = dx.volume();
        dx.carve(&solid);
        let want = 50.0 * 40.0 * 9.0 + 54.0 * 24.0 * 12.0;
        let got = dx.volume();
        assert!(
            (got - want).abs() < 0.01 * want,
            "{got} vs {want} (the bar {bar})"
        );
        // (inside the blank and the block, not the air round them)
        assert!(dx.solid_at([-35.0, 0.0, 10.0]) && dx.solid_at([-35.0, 0.0, 0.0]));
        assert!(!dx.solid_at([-35.0, 0.0, -10.0]) && !dx.solid_at([-35.0, 15.0, 0.0]));
    }

    #[test]
    fn a_v_bit_is_a_cone_to_its_radius() {
        // (the knob's knurl: a V-bit taken as a flat cylinder cut its grooves away) a 90
        // degree V-bit, Ø3.175, tip at the origin pointing down -Z (its axis +Z): a line up Z
        // at x enters it where the cone has widened to x, a line beyond its radius misses
        let t = ToolSolid {
            radius: 1.5875,
            ball: false,
            height: 10.0,
            cone: 1.0,
            tip: 0.0,
        };
        let at = |x: f64| t.along([0.0; 3], [0.0, 0.0, 1.0], [x, 0.0, -5.0], [0.0, 0.0, 1.0]);
        let (s0, s1) = at(0.5).unwrap();
        assert!(
            (s0 - 5.5).abs() < 1e-9 && (s1 - 15.0).abs() < 1e-9,
            "{s0} {s1}"
        );
        let (s0, _) = at(1.5).unwrap();
        assert!((s0 - 6.5).abs() < 1e-9, "{s0}");
        assert!(at(1.6).is_none());
        // across, at height 1 (the cone 1 wide there): from -1 to 1
        let (s0, s1) = t
            .along([0.0; 3], [0.0, 0.0, 1.0], [-5.0, 0.0, 1.0], [1.0, 0.0, 0.0])
            .unwrap();
        assert!(
            (s0 - 4.0).abs() < 1e-9 && (s1 - 6.0).abs() < 1e-9,
            "{s0} {s1}"
        );
    }

    #[test]
    fn a_bar_holds_its_volume_and_a_plunge_takes_the_tool_s() {
        let (r, l) = (10.0, 30.0);
        let mut d = Dexel::bar(r, l, 0.1);
        let v = d.volume();
        let exact = std::f64::consts::PI * r * r * l;
        assert!((v - exact).abs() < 0.01 * exact, "{v} vs {exact}");
        // a flat Ø4 tool down from above the bar to 2 mm under its top at X -15 (A 0)
        let t = ToolSolid {
            radius: 2.0,
            ball: false,
            height: 20.0,
            cone: 0.0,
            tip: 0.0,
        };
        let (tip, dir) = pose(-15.0, 0.0, 8.0, 0.0);
        let inside = d.inside(&t, tip, dir);
        let taken = d.subtract(&t, tip, dir);
        assert!((inside - taken).abs() < 1e-3 * taken, "{inside} {taken}");
        // the cylinder's volume above z 8 in the bar: about pi 2^2 2 (the top is curved)
        assert!(taken > 20.0 && taken < 26.0, "{taken}");
        assert!(
            (d.volume() - (v - taken)).abs() < 0.02 * taken,
            "{} {} {}",
            d.volume(),
            v,
            taken
        );
        // nothing left where it was
        assert!(d.inside(&t, tip, dir) < 1e-4);
        // turned to A 90 the same tool comes down from +Y (part frame): a second hole
        let (tip2, dir2) = pose(-15.0, 0.0, 8.0, 90.0);
        assert!(
            (dir2[1] - 1.0).abs() < 1e-9 || (dir2[1] + 1.0).abs() < 1e-9,
            "{dir2:?}"
        );
        assert!(d.subtract(&t, tip2, dir2) > 20.0);
    }

    #[test]
    fn a_cut_from_the_side_leaves_the_stock_above_it() {
        // (what the radial map could not hold) a ball across the bar at X -10 at 4 mm from
        // the axis, coming in from the side (along Y): under it the stock stays, above it too
        let mut d = Dexel::bar(10.0, 20.0, 0.1);
        let t = ToolSolid {
            radius: 1.5,
            ball: true,
            height: 30.0,
            cone: 0.0,
            tip: 0.0,
        };
        // the tool along -Y (part frame), its tip at y -2, z 4: a horizontal hole at z 4
        let tip = [-10.0, -2.0, 4.0];
        let dir = [0.0, -1.0, 0.0];
        d.subtract(&t, tip, dir);
        assert!(!d.solid_at([-10.0, -5.0, 4.0]));
        assert!(d.solid_at([-10.0, -5.0, 7.0]));
        assert!(d.solid_at([-10.0, -5.0, 1.0]));
        // along the ray from the axis at phi -90 (towards -Z), and at 90 (+Z): stock to 10
        assert!((d.radial_top(-10.0, 90.0, 12.0, 0.05) - 10.0).abs() < 0.2);
    }

    /// The stock's surface for the view (Mar: "there is no way these weird rectangular spiky
    /// slices would happen"): a bar with a slot cut across it, as a closed mesh (each edge of
    /// two triangles), every vertex on the bar or the slot, none sticking out of it.
    #[test]
    fn the_surface_is_closed_and_on_the_stock() {
        let mut d = Dexel::bar(10.0, 20.0, 0.25);
        let t = ToolSolid {
            radius: 2.0,
            ball: true,
            height: 20.0,
            cone: 0.0,
            tip: 0.0,
        };
        for i in 0..=60 {
            let (tip, dir) = pose(-15.0 + i as f64 * 0.1, 0.0, 6.0, 30.0);
            d.subtract(&t, tip, dir);
        }
        let m = d.surface_mesh();
        assert!(m.indices.len() > 3000, "{} triangles", m.indices.len() / 3);
        let mut edges: std::collections::HashMap<(u32, u32), i32> = Default::default();
        for f in m.indices.chunks(3) {
            for k in 0..3 {
                let (a, b) = (f[k], f[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        assert!(
            edges.values().all(|&c| c == 2),
            "open or overused edges: {}",
            edges.values().filter(|&&c| c != 2).count()
        );
        for v in m.positions.chunks(3) {
            let r = ((v[1] * v[1] + v[2] * v[2]) as f64).sqrt();
            assert!(r <= 10.0 + 0.3 && v[0] >= -20.3 && v[0] <= 0.3, "{v:?}");
        }
        // in tiles (as a playback remeshes them): the same triangles between them
        let mut tiles = 0;
        let t = 16;
        for i in (0..d.n[0]).step_by(t) {
            for j in (0..d.n[1]).step_by(t) {
                for k in (0..d.n[2]).step_by(t) {
                    tiles += d
                        .surface_mesh_region([i, j, k], [i + t, j + t, k + t])
                        .indices
                        .len();
                }
            }
        }
        assert_eq!(tiles, m.indices.len());
    }

    /// (Mar: the simulation's jagged edges) a flat end mill's pocket, drawn from the ray ends'
    /// kept normals and operations: every vertex (smoothed) within 0.6 of a cell of the cut; the
    /// floor shaded flat up and the wall across, from the tool's own surface; and a finish
    /// thinner than the grid (0.1 mm at 0.25) coloured all its own, not caught at some grid
    /// points and not others (its edge sawn). The normals round trip through their 32 bits.
    #[test]
    fn a_pocket_is_drawn_from_the_tool_s_surface() {
        for n in [
            [0.3, -0.5, 0.81],
            [0.0, 0.0, -1.0],
            [-1.0, 0.0, 0.0],
            [0.6, 0.0, -0.8],
        ] {
            let l = dot(n, n).sqrt();
            let n = n.map(|v| v / l);
            let m = unpack_normal(pack_normal(n));
            assert!(dot(m, n) > 1.0 - 1e-8, "{n:?} {m:?}");
        }
        let h = 0.25;
        let t = ToolSolid {
            radius: 3.0,
            ball: false,
            height: 20.0,
            cone: 0.0,
            tip: 0.0,
        };
        let c = [-10.0, 0.37];
        let mut d = Dexel::bar(10.0, 20.0, h);
        d.track_ops();
        d.track_normals();
        d.op = 2;
        d.subtract(&t, [c[0], c[1], 5.13], [0.0, 0.0, 1.0]);
        // (the finish: 0.1 mm off the floor, inside the wall)
        let floor = 5.03;
        d.op = 3;
        let finish = ToolSolid { radius: 2.5, ..t };
        d.subtract(&finish, [c[0], c[1], floor], [0.0, 0.0, 1.0]);
        let m = d.surface_mesh();
        assert_eq!(m.normals.len(), m.positions.len());
        assert_eq!(m.ops.len(), m.positions.len() / 3);
        let (mut worst, mut floors, mut walls) = (0.0f64, 0, 0);
        for (k, v) in m.positions.chunks(3).enumerate() {
            let (x, y, z) = (v[0] as f64, v[1] as f64, v[2] as f64);
            let nv = [0, 1, 2].map(|i| m.normals[3 * k + i] as f64);
            let rho = ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt();
            // (the pocket, away from the bar's round top and the finish's step)
            if rho > t.radius + 1.0 || z < floor - 1.0 || (y * y + z * z).sqrt() > 9.0 {
                continue;
            }
            let wall = t.radius;
            let off = if z >= floor && rho <= wall {
                (wall - rho).min(z - floor)
            } else if z >= floor {
                rho - wall
            } else if rho <= wall {
                floor - z
            } else {
                (rho - wall).hypot(floor - z)
            };
            // (the finish's step, 0.1 down at radius 2.5, lies inside that: the floor's)
            worst = worst.max(off.min((z - 5.13).abs().max(rho - 2.5)).max(0.0));
            if rho < 2.0 && (z - floor).abs() < 0.5 * h {
                floors += 1;
                assert!(nv[2] > 0.999, "the floor at {v:?}: {nv:?}");
                assert_eq!(m.ops[k], 3, "the finished floor at {v:?}");
            }
            if (rho - wall).abs() < 0.5 * h && z > 6.0 && z < 8.0 {
                walls += 1;
                let inward = [(c[0] - x) / rho, (c[1] - y) / rho, 0.0];
                assert!(dot(nv, inward) > 0.98, "the wall at {v:?}: {nv:?}");
                assert_eq!(m.ops[k], 2, "the roughed wall at {v:?}");
            }
        }
        assert!(floors > 100 && walls > 50, "{floors} {walls}");
        // (the floor's corner into the wall rounded off inside its cell, its worst)
        assert!(worst < 0.6 * h, "a vertex {worst} off the cut");
    }
}
