//! The finish test: a vise block with a grid of half domes in a pocket (the part of
//! `tests/fixtures/dome_grid/ballnose_dome_grid.scad`), and the project that cuts it with a tool
//! in a material: the block faced, the pocket roughed, then every dome finished with its own
//! scallop and feed. A step 1 mm deep off the block's corner by dome (1,1) says which way round
//! the block is.

use crate::finish_profile::FinishTest;
use crate::job::{Operation, ToolShape};
use crate::mesh::{Mesh, Triangle};
use crate::profiles::{MachineProfile, ToolLibrary};
use crate::project::{Project, ToolEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The block's and the domes' sizes (mm): X and Y from the block's middle, Z from its top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DomeGrid {
    pub dome_r: f64,
    pub cols: usize,
    pub rows: usize,
    /// Between the domes' middles.
    pub pitch: f64,
    /// From the outer domes' edges to the pocket's wall, and the wall's thickness.
    pub margin: f64,
    pub wall: f64,
    /// How far the domes' tops are below the block's.
    pub recess: f64,
    /// Under the pocket's floor.
    pub under: f64,
    pub corner_r: f64,
    /// The orientation mark: its legs along the block's edges, and its depth.
    pub mark: f64,
    pub mark_depth: f64,
    /// Facets round a dome.
    pub segments: usize,
}

impl Default for DomeGrid {
    fn default() -> Self {
        DomeGrid {
            dome_r: 5.0,
            cols: 4,
            rows: 3,
            pitch: 14.0,
            margin: 5.0,
            wall: 8.0,
            recess: 1.0,
            under: 5.0,
            corner_r: 3.0,
            mark: 6.0,
            mark_depth: 1.0,
            segments: 160,
        }
    }
}

type P2 = [f64; 2];

impl DomeGrid {
    pub fn floor(&self) -> f64 {
        -(self.dome_r + self.recess)
    }
    pub fn bottom(&self) -> f64 {
        self.floor() - self.under
    }
    /// Half the pocket's size.
    pub fn pocket(&self) -> P2 {
        [self.cols, self.rows]
            .map(|n| 0.5 * (n - 1) as f64 * self.pitch + self.dome_r + self.margin)
    }
    /// Half the block's size.
    pub fn block(&self) -> P2 {
        self.pocket().map(|v| v + self.wall)
    }
    /// A dome's middle: column along X, row along Y, both from 0.
    pub fn dome(&self, col: usize, row: usize) -> P2 {
        [
            (col as f64 - 0.5 * (self.cols - 1) as f64) * self.pitch,
            (row as f64 - 0.5 * (self.rows - 1) as f64) * self.pitch,
        ]
    }

    /// The part.
    pub fn mesh(&self) -> Mesh {
        let mut t: Vec<Triangle> = Vec::new();
        let up = |p: P2, z: f64| [p[0], p[1], z];
        let [bx, by] = self.block();
        let [px, py] = self.pocket();
        let (zf, zb, zm) = (self.floor(), self.bottom(), -self.mark_depth);
        // the block's outline, anticlockwise from its marked corner, and its top's
        let c = [[-bx, -by], [bx, -by], [bx, by], [-bx, by]];
        let (ma, mb) = ([-bx + self.mark, -by], [-bx, -by + self.mark]);
        let top: Vec<P2> = vec![ma, c[1], c[2], c[3], mb];
        // the bottom, and the sides (the two by the mark: lower as far as it goes)
        t.push([up(c[0], zb), up(c[2], zb), up(c[1], zb)]);
        t.push([up(c[0], zb), up(c[3], zb), up(c[2], zb)]);
        let mut wall = |a: P2, b: P2, lo: f64, hi: f64| {
            t.push([up(a, lo), up(b, lo), up(b, hi)]);
            t.push([up(a, lo), up(b, hi), up(a, hi)]);
        };
        wall(c[0], ma, zb, zm);
        wall(ma, c[1], zb, zm);
        wall(ma, c[1], zm, 0.0);
        wall(c[1], c[2], zb, 0.0);
        wall(c[2], c[3], zb, 0.0);
        wall(c[3], mb, zb, zm);
        wall(c[3], mb, zm, 0.0);
        wall(mb, c[0], zb, zm);
        // the mark's floor and its wall
        wall(mb, ma, zm, 0.0);
        t.push([up(c[0], zm), up(ma, zm), up(mb, zm)]);
        // the pocket's outline
        let r = self.corner_r.min(self.margin);
        let mut pocket: Vec<P2> = Vec::new();
        for (k, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            for i in 0..=12 {
                let a = (90.0 * k as f64 + 7.5 * i as f64).to_radians();
                pocket.push([sx * (px - r) + r * a.cos(), sy * (py - r) + r * a.sin()]);
            }
        }
        ring(&mut t, &top, 0.0, &pocket, 0.0, [0.0; 2]);
        ring(&mut t, &pocket, 0.0, &pocket, zf, [0.0; 2]);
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
                let m = self.dome(col, row);
                let around: Vec<P2> = square.iter().map(|p| [p[0] + m[0], p[1] + m[1]]).collect();
                let circle = |z: f64, r: f64| -> (Vec<P2>, f64) {
                    (
                        (0..n)
                            .map(|i| {
                                let a = (i as f64 / n as f64 - 0.125) * std::f64::consts::TAU;
                                [m[0] + r * a.cos(), m[1] + r * a.sin()]
                            })
                            .collect(),
                        z,
                    )
                };
                let foot = circle(zf, self.dome_r);
                ring(&mut t, &around, zf, &foot.0, zf, m);
                // the dome, latitude by latitude
                let lat = n / 4;
                let mut below = foot;
                for k in 1..lat {
                    let a = k as f64 / lat as f64 * std::f64::consts::FRAC_PI_2;
                    let next = circle(zf + self.dome_r * a.sin(), self.dome_r * a.cos());
                    ring(&mut t, &below.0, below.1, &next.0, next.1, m);
                    below = next;
                }
                let tip = up(m, zf + self.dome_r);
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
                out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            }
        };
        edge([hx, -hy], [hx, hy], side * self.rows, &mut round);
        edge([hx, hy], [-hx, hy], side * self.cols, &mut round);
        edge([-hx, hy], [-hx, -hy], side * self.rows, &mut round);
        edge([-hx, -hy], [hx, -hy], side * self.cols, &mut round);
        ring(&mut t, &pocket, zf, &round, zf, [0.0; 2]);
        t.retain(|t| {
            let d = |a: [f64; 3], b: [f64; 3]| (0..3).any(|k| (a[k] - b[k]).abs() > 1e-9);
            d(t[0], t[1]) && d(t[1], t[2]) && d(t[2], t[0])
        });
        Mesh {
            triangles: t,
            faces: Vec::new(),
        }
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
}
fn default_plunge() -> f64 {
    300.0
}
fn default_scallops() -> Vec<f64> {
    vec![0.002, 0.005, 0.01, 0.02]
}
fn default_feeds() -> Vec<f64> {
    vec![0.6, 1.0, 1.5]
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

impl FinishTestWizard {
    /// The grid for a ball of this radius: the domes far enough apart for it.
    fn grid(&self, r: f64) -> DomeGrid {
        let g = DomeGrid {
            cols: self.scallops.len(),
            rows: self.feeds.len(),
            ..DomeGrid::default()
        };
        // (where the ball stands at a dome's foot, a millimetre of floor between two)
        let foot = (g.dome_r * g.dome_r + 2.0 * g.dome_r * r).sqrt();
        DomeGrid {
            pitch: g.pitch.max((2.0 * foot + 1.0).ceil()),
            margin: g.margin.max((foot - g.dome_r + r + 1.0).ceil()),
            corner_r: g.corner_r.max((r + 1.0).ceil()),
            ..g
        }
    }

    pub fn run(
        &self,
        libraries: &[ToolLibrary],
        machine: Option<&MachineProfile>,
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
        let g = self.grid(radius);
        let test = FinishTest {
            tool: 2,
            radius,
            dome_radius: g.dome_r,
            material: self.material.trim().into(),
            rpm: self.rpm as f64,
            feed: self.feed,
            scallops: self.scallops.clone(),
            feeds: self.feeds.clone(),
            grades: Vec::new(),
        };
        test.validate()?;
        let mut notes = Vec::new();
        let gap = g.pitch - 2.0 * g.dome_r;
        if flat + 0.4 > gap {
            notes.push(format!(
                "the {flat} mm flat does not fit between the domes ({gap:.1} mm apart): the ball takes what it leaves there; a smaller one roughs better"
            ));
        }
        let [bx, by] = g.block();
        let mesh = g.mesh();
        p.models = vec![serde_json::from_value(json!({
            "id": "part", "name": "Finish test block", "kind": "mesh", "file": FILE
        }))
        .map_err(|e| e.to_string())?];
        let mut setup = json!({
            "id": "finish_test", "name": "Finish test", "kind": "vise",
            "stock": {"shape": "box", "min": [-bx, -by, g.bottom()], "max": [bx, by, self.over.max(0.0)]},
            "material": test.material, "clearance": 5.0,
            "holding": {"kind": "vise", "tailstock": false},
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
        rough.push(add(
            "rough3d",
            1,
            "Rough the pocket and the mark",
            json!({"x_range": [-bx, bx], "y_range": [-by, by], "floor": g.floor(),
                   "leave_z": 0.15, "leave_xy": 0.15}),
        )?);
        let mut finish = Vec::new();
        let h = 0.5 * g.pitch;
        for (r, f) in self.feeds.iter().enumerate() {
            for (c, s) in self.scallops.iter().enumerate() {
                let [x, y] = g.dome(c, r);
                finish.push(add(
                    "raster3d",
                    2,
                    &format!("Dome {},{}: {s} mm, {:.0}%", c + 1, r + 1, 100.0 * f),
                    json!({"x_range": [x - h, x + h], "y_range": [y - h, y + h],
                           "scallop": s, "angle": 0.0, "pattern": "one_way",
                           "direction": "climb", "sample": 0.15, "tolerance": 0.0005,
                           "smoothing": 0.0005, "step_down": 50.0, "floor": g.floor(),
                           "leave_z": 0.0, "leave_xy": 0.0, "lead_in": 0.3, "rest_tool": 0,
                           "feed": (self.feed * f).round().max(1.0), "plunge_feed": self.plunge_feed}),
                )?);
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
            out("finish_test_2_domes", "Finish test: the domes", finish)?,
        ];
        debug_assert!(s
            .operations
            .iter()
            .any(|o| matches!(o.op, Operation::Raster3d(_))));
        p.finish_test = Some(test);
        Ok(FinishTestProject {
            project: p,
            file: FILE.into(),
            mesh,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_closed_and_as_big_as_the_scad() {
        let g = DomeGrid::default();
        let m = g.mesh();
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!((lo, hi), ([-39.0, -32.0, -11.0], [39.0, 32.0, 0.0]));
        // its volume: the block less the pocket (rounded corners) and the mark, plus the domes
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
        let want = 78.0 * 64.0 * 11.0 - (62.0 * 48.0 - (4.0 - pi) * 9.0) * 6.0 - 18.0
            + 12.0 * 2.0 / 3.0 * pi * 125.0;
        assert!((v / want - 1.0).abs() < 1e-3, "{v} {want}");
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
