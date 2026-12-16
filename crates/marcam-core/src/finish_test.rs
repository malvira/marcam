//! The finish test: a vise block with half domes standing in a pocket on its left and the same
//! settings again as dishes cut into it on its right (the part of
//! `tests/fixtures/dome_grid/ballnose_plate_2x2.scad`), and the project that cuts it with a tool
//! in a material: the block faced, the pockets and dishes roughed, then every dome and dish
//! finished with its own scallop and feed. A step 1 mm deep off the block's corner by dome (1,1)
//! says which way round the block is.

use crate::finish_bar::Bar;
use crate::finish_profile::FinishTest;
use crate::job::{Operation, ToolShape};
use crate::mesh::{Mesh, Triangle};
use crate::profiles::{MachineProfile, ToolLibrary};
use crate::project::{Project, ToolEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The block's, the domes' and the dishes' sizes (mm): X and Y from the block's middle, Z from
/// its top. The domes are on the left, the dishes on the right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    pub dome_r: f64,
    /// Of each of the two grids.
    pub cols: usize,
    pub rows: usize,
    /// Between the domes' middles.
    pub pitch: f64,
    /// From the outer domes' edges to their pocket's wall, and the walls' thickness.
    pub margin: f64,
    pub wall: f64,
    /// How far the domes' tops and the dishes' rims are below the block's top.
    pub recess: f64,
    /// Under the domes' pocket and the dishes.
    pub under: f64,
    pub corner_r: f64,
    /// The orientation mark: its legs along the block's edges, and its depth.
    pub mark: f64,
    pub mark_depth: f64,
    /// The fillets at the domes' feet and the rounding of the dishes' rims: the radius of the
    /// ball tested, so that it just traces a foot, touching it all along (0: sharp).
    pub fillet: f64,
    /// Facets round a dome.
    pub segments: usize,
}

impl Default for Plate {
    fn default() -> Self {
        Plate {
            dome_r: 5.0,
            cols: 2,
            rows: 2,
            pitch: 14.0,
            margin: 5.0,
            wall: 8.0,
            recess: 1.0,
            under: 5.0,
            corner_r: 3.0,
            mark: 6.0,
            mark_depth: 1.0,
            fillet: 1.5875,
            segments: 160,
        }
    }
}

type P2 = [f64; 2];

impl Plate {
    /// The flat round the domes, or (`dish`) round the dishes' rims.
    pub fn floor(&self, dish: bool) -> f64 {
        if dish {
            -self.recess
        } else {
            -(self.dome_r + self.recess)
        }
    }
    /// The lowest cut.
    pub fn lowest(&self) -> f64 {
        -(self.dome_r + self.recess)
    }
    pub fn bottom(&self) -> f64 {
        self.lowest() - self.under
    }
    /// Half a pocket's size.
    pub fn pocket(&self) -> P2 {
        [self.cols, self.rows]
            .map(|n| 0.5 * (n - 1) as f64 * self.pitch + self.dome_r + self.margin)
    }
    /// Half the block's size.
    pub fn block(&self) -> P2 {
        let [x, y] = self.pocket();
        [2.0 * x + 1.5 * self.wall, y + self.wall]
    }
    /// How far from a dome's (a dish's) middle its fillet meets the flat.
    pub fn foot(&self) -> f64 {
        (self.dome_r * self.dome_r + 2.0 * self.dome_r * self.fillet).sqrt()
    }
    /// What a flat of diameter `d` leaves over the floor halfway between two domes: as low as its
    /// edge clears both.
    pub fn left_between(&self, d: f64) -> f64 {
        let q = 0.5 * (self.pitch - d);
        let (r, f, x) = (self.dome_r, self.fillet, self.foot());
        if q >= x {
            0.0
        } else if q >= r * x / (r + f) {
            f - (f * f - (x - q).powi(2)).max(0.0).sqrt()
        } else {
            (r * r - q.max(0.0).powi(2)).max(0.0).sqrt()
        }
    }
    /// A dome's outline from its foot to its top, or a dish's from its rim to its bottom: how far
    /// from its middle, how high over the flat round it.
    fn outline(&self, dish: bool) -> Vec<P2> {
        use std::f64::consts::{FRAC_PI_2, PI, TAU};
        let (r, f, x) = (self.dome_r, self.fillet, self.foot());
        // (as fine as the domes are round)
        let steps = |a: f64, r: f64| {
            ((a / TAU * self.segments as f64 * (r / self.dome_r).sqrt()).ceil() as usize).max(2)
        };
        // the fillet meets the dome so high
        let t = f.atan2(x);
        let mut out = vec![[x, 0.0]];
        if f > 0.0 {
            // (round its own middle, f above the flat by a dome, below it by a dish)
            let a = FRAC_PI_2 - t;
            let n = steps(a, f).max(16);
            for k in 1..=n {
                let v = FRAC_PI_2 + a * k as f64 / n as f64;
                let p = [x + f * v.cos(), f * v.sin()];
                // a dish's rim: up from below; a dome's foot: the same, the other way up
                out.push(if dish {
                    [p[0], p[1] - f]
                } else {
                    [p[0], f - p[1]]
                });
            }
            debug_assert!((FRAC_PI_2 + a - (PI - t)).abs() < 1e-9);
        }
        let n = steps(FRAC_PI_2 - t, r).max(8);
        for k in 1..=n {
            let v = t + (FRAC_PI_2 - t) * k as f64 / n as f64;
            let z = r * v.sin();
            out.push([
                if k == n { 0.0 } else { r * v.cos() },
                if dish { -z } else { z },
            ]);
        }
        out
    }
    /// The middle of a grid's pocket along X.
    pub fn middle(&self, dish: bool) -> f64 {
        let x = self.pocket()[0] + 0.5 * self.wall;
        if dish {
            x
        } else {
            -x
        }
    }
    /// A dome's or a dish's middle: column along X, row along Y, both from 0.
    pub fn dome(&self, dish: bool, col: usize, row: usize) -> P2 {
        [
            self.middle(dish) + (col as f64 - 0.5 * (self.cols - 1) as f64) * self.pitch,
            (row as f64 - 0.5 * (self.rows - 1) as f64) * self.pitch,
        ]
    }

    /// The part.
    pub fn mesh(&self) -> Mesh {
        let mut t: Vec<Triangle> = Vec::new();
        let up = |p: P2, z: f64| [p[0], p[1], z];
        let [bx, by] = self.block();
        let (zb, zm) = (self.bottom(), -self.mark_depth);
        // the block's outline, anticlockwise from its marked corner, its two halves meeting at
        // X0
        let c = [[-bx, -by], [bx, -by], [bx, by], [-bx, by]];
        let (f, k) = ([0.0, -by], [0.0, by]);
        let (ma, mb) = ([-bx + self.mark, -by], [-bx, -by + self.mark]);
        for (a, b) in [(c[0], k), (f, c[2])] {
            let (p, q) = ([b[0], a[1]], [a[0], b[1]]);
            t.push([up(a, zb), up(b, zb), up(p, zb)]);
            t.push([up(a, zb), up(q, zb), up(b, zb)]);
        }
        let mut wall = |a: P2, b: P2, lo: f64, hi: f64| {
            t.push([up(a, lo), up(b, lo), up(b, hi)]);
            t.push([up(a, lo), up(b, hi), up(a, hi)]);
        };
        // (the two sides by the mark: lower as far as it goes)
        wall(c[0], ma, zb, zm);
        wall(ma, f, zb, zm);
        wall(ma, f, zm, 0.0);
        wall(f, c[1], zb, 0.0);
        wall(c[1], c[2], zb, 0.0);
        wall(c[2], k, zb, 0.0);
        wall(k, c[3], zb, 0.0);
        wall(c[3], mb, zb, zm);
        wall(c[3], mb, zm, 0.0);
        wall(mb, c[0], zb, zm);
        // the mark's floor and its wall
        wall(mb, ma, zm, 0.0);
        t.push([up(c[0], zm), up(ma, zm), up(mb, zm)]);
        self.grid(&mut t, false, &[ma, f, k, c[3], mb]);
        self.grid(&mut t, true, &[f, c[1], c[2], k]);
        t.retain(|t| {
            let d = |a: [f64; 3], b: [f64; 3]| (0..3).any(|k| (a[k] - b[k]).abs() > 1e-9);
            d(t[0], t[1]) && d(t[1], t[2]) && d(t[2], t[0])
        });
        Mesh {
            triangles: t,
            faces: Vec::new(),
        }
    }

    /// One half's top (its outline `top`), its pocket and its domes or dishes.
    fn grid(&self, t: &mut Vec<Triangle>, dish: bool, top: &[P2]) {
        let up = |p: P2, z: f64| [p[0], p[1], z];
        let [px, py] = self.pocket();
        let (cx, zf) = (self.middle(dish), self.floor(dish));
        let about = [cx, 0.0];
        let r = self.corner_r.min(self.margin);
        let mut pocket: Vec<P2> = Vec::new();
        for (k, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            for i in 0..=12 {
                let a = (90.0 * k as f64 + 7.5 * i as f64).to_radians();
                pocket.push([
                    cx + sx * (px - r) + r * a.cos(),
                    sy * (py - r) + r * a.sin(),
                ]);
            }
        }
        // (Mar's plate: a long edge fanned out from its end, over the pocket's corner) the block's
        // edges as fine as what is inside them
        let fine: Vec<P2> = (0..top.len())
            .flat_map(|i| {
                let (a, b) = (top[i], top[(i + 1) % top.len()]);
                (0..48).map(move |k| {
                    let f = k as f64 / 48.0;
                    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
                })
            })
            .collect();
        let mut pocket: Vec<P2> = (0..pocket.len())
            .flat_map(|i| {
                let (a, b) = (pocket[i], pocket[(i + 1) % pocket.len()]);
                let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / 0.8).ceil().max(1.0) as usize;
                (0..n).map(move |k| {
                    let f = k as f64 / n as f64;
                    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
                })
            })
            .collect();
        pocket.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
        ring(t, &fine, 0.0, &pocket, 0.0, about);
        ring(t, &pocket, 0.0, &pocket, zf, about);
        // the floor: a square round each dome, and what is round them all
        let n = self.segments.next_multiple_of(4);
        let half = 0.5 * self.pitch;
        let side = n / 4;
        let square: Vec<P2> = (0..n)
            .map(|i| {
                let (k, f) = (i / side, (i % side) as f64 / side as f64);
                let v = -half + self.pitch * f;
                [[half, v], [-v, half], [-half, -v], [v, -half]][k]
            })
            .collect();
        for row in 0..self.rows {
            for col in 0..self.cols {
                let m = self.dome(dish, col, row);
                let around: Vec<P2> = square.iter().map(|p| [p[0] + m[0], p[1] + m[1]]).collect();
                let circle = |r: f64| -> Vec<P2> {
                    (0..n)
                        .map(|i| {
                            let a = (i as f64 / n as f64 - 0.125) * std::f64::consts::TAU;
                            [m[0] + r * a.cos(), m[1] + r * a.sin()]
                        })
                        .collect()
                };
                let outline = self.outline(dish);
                let mut below = (circle(outline[0][0]), zf);
                ring(t, &around, zf, &below.0, zf, m);
                // the dome (the dish), from its foot (its rim) to its tip
                for p in &outline[1..outline.len() - 1] {
                    let next = (circle(p[0]), zf + p[1]);
                    ring(t, &below.0, below.1, &next.0, next.1, m);
                    below = next;
                }
                let tip = up(m, zf + outline[outline.len() - 1][1]);
                for i in 0..n {
                    t.push([
                        up(below.0[i], below.1),
                        up(below.0[(i + 1) % n], below.1),
                        tip,
                    ]);
                }
            }
        }
        // (with the squares' own points on it: no cracks)
        let (hx, hy) = (self.cols as f64 * half, self.rows as f64 * half);
        let mut round: Vec<P2> = Vec::new();
        let edge = |a: P2, b: P2, n: usize, out: &mut Vec<P2>| {
            for i in 0..n {
                let f = i as f64 / n as f64;
                out.push([cx + a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            }
        };
        edge([hx, -hy], [hx, hy], side * self.rows, &mut round);
        edge([hx, hy], [-hx, hy], side * self.cols, &mut round);
        edge([-hx, hy], [-hx, -hy], side * self.rows, &mut round);
        edge([-hx, -hy], [hx, -hy], side * self.cols, &mut round);
        ring(t, &pocket, zf, &round, zf, about);
    }
}

/// A band between two closed lines round `about` (each anticlockwise, star-shaped about it), the
/// outer at `zo`, the inner at `zi`: facing up (or inwards, for a wall going down inwards).
fn ring(t: &mut Vec<Triangle>, outer: &[P2], zo: f64, inner: &[P2], zi: f64, about: P2) {
    let sorted = |v: &[P2]| -> Vec<(f64, P2)> {
        let mut out: Vec<(f64, P2)> = v
            .iter()
            .map(|p| ((p[1] - about[1]).atan2(p[0] - about[0]), *p))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    let (o, i) = (sorted(outer), sorted(inner));
    let at = |v: &[(f64, P2)], k: usize| {
        let (a, p) = v[k % v.len()];
        (a + (k / v.len()) as f64 * std::f64::consts::TAU, p)
    };
    let (mut a, mut b) = (0, 0);
    let up = |p: P2, z: f64| [p[0], p[1], z];
    while a < o.len() || b < i.len() {
        let (pa, pb) = (at(&o, a).1, at(&i, b).1);
        let (na, nb) = (at(&o, a + 1), at(&i, b + 1));
        if b >= i.len() || (a < o.len() && na.0 <= nb.0) {
            t.push([up(pa, zo), up(na.1, zo), up(pb, zi)]);
            a += 1;
        } else {
            t.push([up(pa, zo), up(nb.1, zi), up(pb, zi)]);
            b += 1;
        }
    }
}

/// The most the flat may leave for the ball to finish in one pass, of the ball's diameter: more, and
/// the ball roughs what it left first.
const MOST_LEFT: f64 = 0.35;

/// What the wizard asks: the tool tested, the material, a flat tool for the roughing, and the
/// test's settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FinishTestWizard {
    /// The ball (or tapered ball), as a project names a tool (its number set here).
    pub ball: Value,
    /// The flat tool that faces and roughs.
    pub flat: Value,
    pub material: String,
    pub rpm: u32,
    /// The ball's feed at 100% (mm/min), and how fast it goes down.
    pub feed: f64,
    #[serde(default = "default_plunge")]
    pub plunge_feed: f64,
    #[serde(default = "default_scallops")]
    pub scallops: Vec<f64>,
    #[serde(default = "default_feeds")]
    pub feeds: Vec<f64>,
    /// Stock above the block's top, faced off (mm).
    #[serde(default = "default_over")]
    pub over: f64,
    #[serde(default)]
    pub machine: Option<String>,
    /// On a bar of this diameter on the 4th axis, not a block in a vise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar: Option<f64>,
    /// The domes' and dishes' diameter, of a plate made elsewhere (the page's
    /// `finish_test_plate.scad`, see [`FinishTestWizard::run_on`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dome_d: Option<f64>,
}

/// A cell's faces and its pick's signature.
type Cell = (Vec<String>, Value);

/// The plate's pockets as the page picks them (each pocket of the part seen from above, and the mark): the face
/// ids that bound them, and their picks' signatures.
fn pockets_of(mesh: &Mesh) -> (Vec<String>, Vec<Value>) {
    let list = crate::pickables::pickables(
        mesh,
        crate::pickables::Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let mut faces: Vec<String> = Vec::new();
    let mut sigs = Vec::new();
    // (and the mark: a round one, a blind hole or pocket; the wizard's own plate's, a corner cut
    // down, a flat face below the top)
    let top = mesh.bounds().map_or(0.0, |(_, hi)| hi[2]);
    let below =
        |x: &crate::pickables::Pickable| x.data["z"].as_f64().is_some_and(|z| z < top - 1e-6);
    for x in list
        .iter()
        .filter(|x| x.kind == "pocket" || x.kind == "hole" || (x.kind == "flat_face" && below(x)))
    {
        for f in x.bounds() {
            if !faces.contains(&f) {
                faces.push(f);
            }
        }
        sigs.push(x.signature.clone());
    }
    (faces, sigs)
}

/// A plate made elsewhere (Mar: the .scad, its cells in walls of their own): each dome's and each
/// dish's cell, found among the part's pockets, picked by its operation.
struct Cells {
    /// Of the domes, then of the dishes: [column along X][row along Y].
    domes: Vec<Vec<Cell>>,
    dishes: Vec<Vec<Cell>>,
    /// The deepest pocket floor.
    lowest: f64,
}

impl Cells {
    /// The cells of `mesh` (Z up, the domes on the -X side, the dishes on the +X side): `cols` x
    /// `rows` of each, the biggest pocket at each place (a dish's cell, not its bowl).
    fn find(mesh: &Mesh, cols: usize, rows: usize) -> Result<Cells, String> {
        use crate::pickables::Pickable;
        let list = crate::pickables::pickables(
            mesh,
            crate::pickables::Frame::Xyz {
                index_a: 0.0,
                sides: false,
                more: false,
            },
        );
        // each pocket's middle and size, from its outline
        let mut at: Vec<(P2, f64, &Pickable)> = Vec::new();
        for x in list.iter().filter(|x| x.kind == "pocket") {
            let Some(o) = x.data["outline"].as_array() else {
                continue;
            };
            let pts: Vec<P2> = o
                .iter()
                .filter_map(|q| Some([q[0].as_f64()?, q[1].as_f64()?]))
                .collect();
            if pts.is_empty() {
                continue;
            }
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for q in &pts {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
            let mid = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
            let size = (hi[0] - lo[0]) * (hi[1] - lo[1]);
            match at
                .iter_mut()
                .find(|(m, _, _)| (m[0] - mid[0]).hypot(m[1] - mid[1]) < 1.0)
            {
                Some(e) if e.1 < size => *e = (mid, size, x),
                Some(_) => {}
                None => at.push((mid, size, x)),
            }
        }
        let side = |dish: bool| -> Result<Vec<Vec<Cell>>, String> {
            let mut v: Vec<&(P2, f64, &Pickable)> =
                at.iter().filter(|(m, _, _)| (m[0] > 0.0) == dish).collect();
            if v.len() != cols * rows {
                return Err(format!(
                    "finish test: the plate has {} {} cells, not {} ({} x {})",
                    v.len(),
                    if dish { "dish" } else { "dome" },
                    cols * rows,
                    cols,
                    rows
                ));
            }
            // by X, then each column by Y
            v.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
            let mut out = Vec::new();
            for c in 0..cols {
                let mut col: Vec<_> = v[c * rows..(c + 1) * rows].to_vec();
                col.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
                out.push(
                    col.into_iter()
                        .map(|(_, _, x)| (x.bounds(), x.signature.clone()))
                        .collect(),
                );
            }
            Ok(out)
        };
        let lowest = at
            .iter()
            .filter_map(|(_, _, x)| x.data["floor"].as_f64())
            .fold(0.0, f64::min);
        Ok(Cells {
            domes: side(false)?,
            dishes: side(true)?,
            lowest,
        })
    }
}
fn default_plunge() -> f64 {
    300.0
}
fn default_scallops() -> Vec<f64> {
    // (round the stock adaptive finish's 0.0063)
    vec![0.004, 0.01]
}
fn default_feeds() -> Vec<f64> {
    vec![1.0, 1.3]
}
fn default_over() -> f64 {
    0.5
}

/// What it made.
#[derive(Debug, Clone)]
pub struct FinishTestProject {
    pub project: Project,
    /// The part's file, its name as the project has it.
    pub file: String,
    pub mesh: Mesh,
    pub notes: Vec<String>,
}

/// The part's file name.
pub const FILE: &str = "finish_test.stl";

/// The bar held by the chuck besides the part (mm).
const HELD: f64 = 15.0;

impl FinishTestWizard {
    /// The block for a ball of this radius: the domes far enough apart for it.
    fn plate(&self, r: f64) -> Result<Plate, String> {
        let g = Plate {
            cols: self.scallops.len(),
            rows: self.feeds.len(),
            ..Plate::default()
        };
        if r > 0.8 * g.dome_r {
            return Err(format!(
                "finish test: a ball of {:.1} mm does not fit the dishes ({:.0} mm)",
                2.0 * r,
                2.0 * g.dome_r
            ));
        }
        // (where the ball stands at a dome's foot, a millimetre of floor between two)
        let foot = (g.dome_r * g.dome_r + 2.0 * g.dome_r * r).sqrt();
        Ok(Plate {
            pitch: g.pitch.max((2.0 * foot + 1.0).ceil()),
            margin: g.margin.max((foot - g.dome_r + r + 1.0).ceil()),
            corner_r: g.corner_r.max((r + 1.0).ceil()),
            fillet: r,
            ..g
        })
    }

    pub fn run(
        &self,
        libraries: &[ToolLibrary],
        machine: Option<&MachineProfile>,
    ) -> Result<FinishTestProject, String> {
        self.run_on(libraries, machine, None)
    }

    /// As [`FinishTestWizard::run`], on a plate made elsewhere when `given` (Mar: the page's
    /// `finish_test_plate.scad`, rendered at the person's stock and the ball's radius): the stock
    /// its box, flush; each dome's and dish's operation a pick of its own cell, the whole block its
    /// box.
    pub fn run_on(
        &self,
        libraries: &[ToolLibrary],
        machine: Option<&MachineProfile>,
        given: Option<&Mesh>,
    ) -> Result<FinishTestProject, String> {
        let numbered = |v: &Value, n: u32| -> Result<ToolEntry, String> {
            let mut v = v.clone();
            v["number"] = json!(n);
            serde_json::from_value(v).map_err(|e| format!("finish test: tool: {e}"))
        };
        if self.material.trim().is_empty() {
            return Err("finish test: name the material (the profile is kept for it)".into());
        }
        let mut p = Project {
            schema_version: crate::project::PROJECT_SCHEMA.into(),
            name: format!("Finish test, {}", self.material.trim()),
            models: Vec::new(),
            tools: vec![numbered(&self.flat, 1)?, numbered(&self.ball, 2)?],
            unindexed: Vec::new(),
            setups: Vec::new(),
            finish_test: None,
            features: Vec::new(),
        };
        // the tools as they are cut with
        let shapes = p.tool_shapes(libraries)?;
        let radius = match shapes[1] {
            ToolShape::Ball { diameter } => 0.5 * diameter,
            ToolShape::TaperedBall { tip_diameter, .. } => 0.5 * tip_diameter,
            _ => return Err("finish test: the tool tested is a ball or a tapered ball".into()),
        };
        let ToolShape::Flat { diameter: flat } = shapes[0] else {
            return Err("finish test: it is roughed with a flat end mill".into());
        };
        let test = FinishTest {
            tool: 2,
            radius,
            dome_radius: 0.0,
            material: self.material.trim().into(),
            rpm: self.rpm as f64,
            feed: self.feed,
            scallops: self.scallops.clone(),
            feeds: self.feeds.clone(),
            adaptive: true,
            dishes: true,
            bar: self.bar.is_some(),
            grades: Vec::new(),
        };
        if let Some(d) = self.bar {
            return self.run_bar(d, p, test, flat, libraries, machine);
        }
        let g = self.plate(radius)?;
        let cells = match given {
            Some(m) => Some(Cells::find(m, self.scallops.len(), self.feeds.len())?),
            None => None,
        };
        let test = FinishTest {
            dome_radius: match (&cells, self.dome_d) {
                (Some(_), Some(d)) => 0.5 * d,
                _ => g.dome_r,
            },
            ..test
        };
        test.validate()?;
        let notes = Vec::new();
        // (Mar: "the 3.175 mm flat is too big for the plate's cells", refused) a flat bigger than the
        // ball roughs what it can reach; what it leaves, where it cannot get in (between the domes
        // and the walls, in the cells' corners: Mar's 6 mm flat left 3 mm standing between the
        // domes), is roughed again with the ball from the stock the flat left, so each dome's and
        // dish's finish cuts the same thin layer as after a flat that fits
        let left = g.left_between(flat);
        let rest = flat > 2.0 * radius + 1e-9
            || (cells.is_none()
                && (left > MOST_LEFT * 2.0 * radius || flat > 2.0 * (g.corner_r - 0.15)));
        let (mesh, [x0, y0, z0], [x1, y1, _]) = match given {
            Some(m) => {
                let (lo, hi) = m.bounds().ok_or("finish test: the plate is empty")?;
                // (an STL's single precision: 31.899999618 is 31.9)
                let r = |v: [f64; 3]| v.map(|x| (x * 1e4).round() / 1e4);
                (m.clone(), r(lo), r(hi))
            }
            None => {
                let [bx, by] = g.block();
                (g.mesh(), [-bx, -by, g.bottom()], [bx, by, 0.0])
            }
        };
        let lowest = cells.as_ref().map_or(g.lowest(), |c| c.lowest);
        p.models = vec![serde_json::from_value(json!({
            "id": "part", "name": "Finish test block", "kind": "mesh", "file": FILE
        }))
        .map_err(|e| e.to_string())?];
        let mut setup = json!({
            "id": "finish_test", "name": "Finish test", "kind": "vise",
            "stock": {"shape": "box", "min": [x0, y0, z0], "max": [x1, y1, self.over.max(0.0)]},
            "material": test.material, "clearance": 5.0,
            "holding": {"kind": "vise", "tailstock": false},
            "post": {"zero": crate::work_zero::WorkZero::vise_default()},
            "part": ["part"], "spindle_rpm": self.rpm, "operations": [], "outputs": []
        });
        if let Some(m) = &self.machine {
            setup["machine"] = json!(m);
        }
        p.setups = vec![serde_json::from_value(setup).map_err(|e| e.to_string())?];
        let part = mesh.clone();
        let meshes = move |_: &str| Some(part.clone());
        // each operation from its defaults (the tools' cutting data), with what the test sets
        let mut ops: Vec<Value> = Vec::new();
        let mut add = |kind: &str, tool: u32, name: &str, set: Value| -> Result<String, String> {
            let mut o = p.op_defaults(
                kind,
                "finish_test",
                Some(tool),
                &[],
                libraries,
                machine,
                &meshes,
            )?;
            for (k, v) in set.as_object().into_iter().flatten() {
                o[k.as_str()] = v.clone();
            }
            let id = format!("op{}", ops.len() + 1);
            o["id"] = json!(id);
            o["name"] = json!(name);
            let problems = crate::ops::check(&o, None);
            if !problems.is_empty() {
                return Err(format!("finish test: {}", problems.join("; ")));
            }
            ops.push(o);
            Ok(id)
        };
        let mut rough = Vec::new();
        if self.over > 0.0 {
            rough.push(add("face", 1, "Face the top", json!({"depth": self.over}))?);
        }
        // (Mar: "the roughing op should default to an adaptive rough with each pocket picked as a
        // geometry") adaptive, a steady load, on the plate's pockets as picked in the page: their
        // faces, and their picks' signatures (found again if the plate changes). (The wizard's own
        // plate "as before": its mark a corner cut down, not a pocket; roughed in rows as before.)
        let (faces, sigs) = if cells.is_some() {
            pockets_of(&mesh)
        } else {
            (Vec::new(), Vec::new())
        };
        let mut set = if cells.is_some() {
            json!({"x_range": [x0, x1], "y_range": [y0, y1], "floor": lowest,
                   "pattern": "adaptive", "leave_z": 0.15, "leave_xy": 0.15})
        } else {
            // (rows a quarter of the flat apart: further, they leave 2 mm on the fronts and backs of
            // the domes and dishes, for the ball to take in one pass)
            json!({"x_range": [x0, x1], "y_range": [y0, y1], "floor": lowest,
                   "stepover": (25.0 * flat).round() / 100.0, "leave_z": 0.15, "leave_xy": 0.15})
        };
        // (set on it once the operations are made, as the cells' picks are)
        let rough_id = add(
            "rough3d",
            1,
            "Rough the pockets, the dishes and the mark",
            set.take(),
        )?;
        rough.push(rough_id.clone());
        let mut finish = Vec::new();
        if rest {
            // (with the ball, first in its own file: no tool change more)
            finish.push(add(
                "rough3d",
                2,
                "Rough what the flat left",
                json!({"x_range": [x0, x1], "y_range": [y0, y1], "floor": lowest, "rest": true,
                       "leave_z": 0.15, "leave_xy": 0.15}),
            )?);
        }
        let mut picked: Vec<(String, Cell)> = Vec::new();
        let h = 0.5 * g.pitch;
        for dish in [false, true] {
            let what = if dish { "Dish" } else { "Dome" };
            for (r, f) in self.feeds.iter().enumerate() {
                for (c, s) in self.scallops.iter().enumerate() {
                    let [x, y] = g.dome(dish, c, r);
                    let mut set = json!({
                        "x_range": [x - h, x + h], "y_range": [y - h, y + h],
                        "finish": crate::strategy::adaptive_finish::finish_for(*s),
                        "no_profile": true, "floor": lowest,
                        "leave_z": 0.0, "leave_xy": 0.0,
                        "feed": (self.feed * f).round().max(1.0),
                        "plunge_feed": self.plunge_feed});
                    // (a plate made elsewhere: its cell picked, the whole block its box)
                    let cell = cells
                        .as_ref()
                        .map(|k| (if dish { &k.dishes } else { &k.domes })[c][r].clone());
                    if cell.is_some() {
                        set["x_range"] = json!([x0, x1]);
                        set["y_range"] = json!([y0, y1]);
                    }
                    // (adaptive finishing as it comes: the operation the test is for)
                    let id = add(
                        "adaptive_finish",
                        2,
                        &format!("{what} {},{}: {s} mm, {:.0}%", c + 1, r + 1, 100.0 * f),
                        set,
                    )?;
                    if let Some(cell) = cell {
                        picked.push((id.clone(), cell));
                    }
                    finish.push(id);
                }
            }
        }
        // (the ball's rest roughing in the domes' file: its plunge as the finishes', or the file's
        // check took its slower one for theirs, and flagged every finish's descent)
        if rest {
            let plunge = ops
                .iter()
                .find(|o| finish.get(1).is_some_and(|f| o["id"] == f.as_str()))
                .map(|o| o["plunge_feed"].clone());
            if let (Some(p), Some(o)) = (
                plunge,
                ops.iter_mut().find(|o| o["id"] == finish[0].as_str()),
            ) {
                o["plunge_feed"] = p;
            }
        }
        // (the roughing's pockets, picked as the page picks them)
        if !faces.is_empty() {
            if let Some(o) = ops.iter_mut().find(|o| o["id"] == rough_id.as_str()) {
                o["geometry"] = json!([{"kind": "faces", "model": "part", "ids": faces}]);
                o["picks"] = json!(sigs);
            }
        }
        // (each picked cell: its faces, and the pick's signature, as a pick in the page sets them)
        for (id, (faces, sig)) in picked {
            if let Some(o) = ops.iter_mut().find(|o| o["id"] == id.as_str()) {
                o["geometry"] = json!([{"kind": "faces", "model": "part", "ids": faces}]);
                o["picks"] = json!([sig]);
            }
        }
        let s = &mut p.setups[0];
        s.operations = ops
            .into_iter()
            .map(|o| serde_json::from_value(o).map_err(|e| format!("finish test: {e}")))
            .collect::<Result<_, String>>()?;
        let out = |name: &str, title: &str, ids: Vec<String>| -> Result<_, String> {
            serde_json::from_value(json!({"name": name, "title": title, "operations": ids}))
                .map_err(|e| e.to_string())
        };
        s.outputs = vec![
            out("finish_test_1_rough", "Finish test: face and rough", rough)?,
            out(
                "finish_test_2_domes",
                "Finish test: the domes and dishes",
                finish,
            )?,
        ];
        debug_assert!(s
            .operations
            .iter()
            .any(|o| matches!(o.op, Operation::AdaptiveFinish(_))));
        p.finish_test = Some(test);
        Ok(FinishTestProject {
            project: p,
            file: FILE.into(),
            mesh,
            notes,
        })
    }

    /// The same on a bar on the 4th axis: `p` with its tools, `test` with its settings.
    fn run_bar(
        &self,
        diameter: f64,
        mut p: Project,
        mut test: FinishTest,
        flat: f64,
        libraries: &[ToolLibrary],
        machine: Option<&MachineProfile>,
    ) -> Result<FinishTestProject, String> {
        if machine.is_some_and(|m| m.kinematics.rotary.is_empty()) {
            return Err("finish test: a bar takes a machine with a 4th axis".into());
        }
        if flat > 2.04 * test.radius {
            return Err(format!(
                "finish test: the {flat} mm flat is too big to rough between the domes: one no bigger than the ball ({:.3} mm)",
                2.0 * test.radius
            ));
        }
        let cells = self.scallops.len() * self.feeds.len();
        let g = Bar::new(0.5 * diameter, test.radius, cells, flat)?;
        test.dome_radius = g.dome_r;
        test.validate()?;
        let mesh = g.mesh();
        p.models = vec![serde_json::from_value(json!({
            "id": "part", "name": "Finish test bar", "kind": "mesh", "file": FILE
        }))
        .map_err(|e| e.to_string())?];
        let mut setup = json!({
            "id": "finish_test", "name": "Finish test", "kind": "rotary",
            "stock": {"shape": "cylinder", "radius": g.radius, "length": g.length() + HELD},
            "material": test.material, "clearance": 3.0,
            "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": ["part"], "spindle_rpm": self.rpm, "operations": [], "outputs": []
        });
        if let Some(m) = &self.machine {
            setup["machine"] = json!(m);
        }
        p.setups = vec![serde_json::from_value(setup).map_err(|e| e.to_string())?];
        let part = mesh.clone();
        let meshes = move |_: &str| Some(part.clone());
        let mut ops: Vec<Value> = Vec::new();
        let mut add = |kind: &str, tool: u32, name: &str, set: Value| -> Result<String, String> {
            let mut o = p.op_defaults(
                kind,
                "finish_test",
                Some(tool),
                &[],
                libraries,
                machine,
                &meshes,
            )?;
            for (k, v) in set.as_object().into_iter().flatten() {
                o[k.as_str()] = v.clone();
            }
            let id = format!("op{}", ops.len() + 1);
            o["id"] = json!(id);
            o["name"] = json!(name);
            let problems = crate::ops::check(&o, None);
            if !problems.is_empty() {
                return Err(format!("finish test: {}", problems.join("; ")));
            }
            ops.push(o);
            Ok(id)
        };
        let rough = vec![add(
            "rotary_rough",
            1,
            "Rough the bar",
            json!({"x_range": [-g.length(), 0.0], "leave_radial": 0.15, "leave_axial": 0.15}),
        )?];
        let mut finish = Vec::new();
        let half = 180.0 / cells as f64;
        for dish in [false, true] {
            let what = if dish { "Dish" } else { "Dome" };
            let (x, h) = g.middle(dish);
            for (r, f) in self.feeds.iter().enumerate() {
                for (c, s) in self.scallops.iter().enumerate() {
                    let k = r * self.scallops.len() + c;
                    let a = g.a(k);
                    finish.push(add(
                        "rotary_adaptive_finish",
                        2,
                        &format!("{what} {} (A{a:.0}): {s} mm, {:.0}%", k + 1, 100.0 * f),
                        json!({"x_range": [x - h, x + h], "a_range": [a - half, a + half],
                               "finish": crate::strategy::adaptive_finish::finish_for(*s),
                               "no_profile": true, "leave_radial": 0.0, "leave_axial": 0.0,
                               "feed": (self.feed * f).round().max(1.0),
                               "plunge_feed": self.plunge_feed}),
                    )?);
                }
            }
        }
        let s = &mut p.setups[0];
        s.operations = ops
            .into_iter()
            .map(|o| serde_json::from_value(o).map_err(|e| format!("finish test: {e}")))
            .collect::<Result<_, String>>()?;
        let out = |name: &str, title: &str, ids: Vec<String>| -> Result<_, String> {
            serde_json::from_value(json!({"name": name, "title": title, "operations": ids}))
                .map_err(|e| e.to_string())
        };
        s.outputs = vec![
            out("finish_test_1_rough", "Finish test: rough the bar", rough)?,
            out(
                "finish_test_2_domes",
                "Finish test: the domes and dishes",
                finish,
            )?,
        ];
        p.finish_test = Some(test);
        Ok(FinishTestProject {
            project: p,
            file: FILE.into(),
            mesh,
            notes: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_closed_and_as_big_as_the_scad() {
        let g = Plate::default();
        let m = g.mesh();
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!((lo, hi), ([-46.0, -25.0, -11.0], [46.0, 25.0, 0.0]));
        // its volume: the block less the pockets (rounded corners), the mark and the dishes,
        // plus the domes
        let v: f64 = m
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = *t;
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum();
        let pi = std::f64::consts::PI;
        let pocket = 34.0 * 34.0 - (4.0 - pi) * 9.0;
        // (a dome over its pocket's floor, a dish under its own: rings of its true outline)
        let round = |dish: bool| -> f64 {
            let (r, f, x) = (g.dome_r, g.fillet, g.foot());
            let meet = r * x / (r + f);
            let n = 200_000;
            (0..n)
                .map(|k| {
                    let q = x * (k as f64 + 0.5) / n as f64;
                    let z = if q < meet {
                        (r * r - q * q).sqrt()
                    } else {
                        f - (f * f - (x - q).powi(2)).max(0.0).sqrt()
                    };
                    2.0 * pi * q * z * x / n as f64
                })
                .sum::<f64>()
                * if dish { -1.0 } else { 1.0 }
        };
        let want = 92.0 * 50.0 * 11.0 - pocket * 7.0 - 18.0 + 4.0 * (round(false) + round(true));
        assert!((v / want - 1.0).abs() < 1e-3, "{v} {want}");
        // the height everywhere, against the true shape (the volume alone: triangles lying over a
        // pocket and back cancel out)
        let dc = crate::strategy::three_axis::DropCutter3::new(
            &m,
            crate::dropcutter::Cutter::Flat { radius: 0.5 },
        );
        let height = |x: f64, y: f64| -> Option<f64> {
            if x + y < -71.0 + g.mark - 0.05 {
                return Some(-g.mark_depth);
            }
            if x + y < -71.0 + g.mark + 0.05 {
                return None;
            }
            let dish = x > 0.0;
            let (u, v) = ((x - g.middle(dish)).abs(), y.abs());
            let (p, r) = (g.pocket()[0], g.corner_r);
            let c = [(u - (p - r)).max(0.0), (v - (p - r)).max(0.0)];
            let off = c[0].hypot(c[1]) - r + if u < p - r && v < p - r { -1.0 } else { 0.0 };
            if off.abs() < 0.03 {
                return None;
            }
            if off > 0.0 {
                return Some(0.0);
            }
            let zf = g.floor(dish);
            for col in 0..2 {
                for row in 0..2 {
                    let o = g.dome(dish, col, row);
                    let d = (x - o[0]).hypot(y - o[1]);
                    let (r, f, w) = (g.dome_r, g.fillet, g.foot());
                    if d < w {
                        let up = if d < r * w / (r + f) {
                            (r * r - d * d).sqrt()
                        } else {
                            f - (f * f - (w - d).powi(2)).max(0.0).sqrt()
                        };
                        // (steep: the facets' own)
                        let steep = (d - r * w / (r + f)).abs() < 0.3;
                        return (!steep).then_some(if dish { zf - up } else { zf + up });
                    }
                }
            }
            Some(zf)
        };
        let mut worst = (0.0f64, [0.0; 2]);
        let mut n = 0;
        for i in 0..920 {
            for q in 0..500 {
                let (x, y) = (-45.95 + 0.1 * i as f64, -24.95 + 0.1 * q as f64);
                if let Some(z) = height(x, y) {
                    let e = (dc.part_top(x, y, -20.0) - z).abs();
                    n += 1;
                    if e > worst.0 {
                        worst = (e, [x, y]);
                    }
                }
            }
        }
        assert!(n > 400_000 && worst.0 < 0.02, "{n} {worst:?}");
        // (closed: as much facing up as down, left as right)
        let mut sum = [0.0f64; 3];
        for t in &m.triangles {
            let (u, w) = (
                [0, 1, 2].map(|k| t[1][k] - t[0][k]),
                [0, 1, 2].map(|k| t[2][k] - t[0][k]),
            );
            let n = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            for k in 0..3 {
                sum[k] += n[k];
            }
        }
        assert!(sum.iter().all(|s| s.abs() < 1e-6), "{sum:?}");
    }
}
