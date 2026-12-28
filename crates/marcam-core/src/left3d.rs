//! What is left on the finished part, in 3D: every program replayed through a tri-dexel stock
//! ([`crate::dexel`]), then each point of the stock's surface measured against the part's
//! mesh. The radial map ([`crate::sim`]) sees only the highest stock along each ray from the
//! axis: a wall radiating from it (an impeller's blade face) can be left 0.5 mm proud without
//! it showing (Mar's impeller-v3). Points a ball of the finishing tool's radius cannot reach
//! (inside corners narrower than it) are counted apart.

use crate::det::Det;
use crate::dexel::{replay, Dexel, ToolSolid};
use crate::job::{Job, ToolShape};
use crate::{Mesh, Toolpath};

/// The stock left on the part's surfaces after a job.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Left3d {
    /// Stock surface points measured (on the part's own X length).
    pub points: usize,
    /// How many are more than 0.05, 0.1, 0.2 and 0.5 mm from the part (reachable ones).
    pub over: [usize; 4],
    /// The most left where the tool can reach (mm), and where: (X, radius, part angle deg).
    pub max_left: f64,
    pub max_at: Option<[f64; 3]>,
    /// Points left more than 0.05 mm where a ball of `reach_r` cannot reach (inside corners).
    pub unreachable: usize,
    /// The deepest of those (mm).
    pub max_unreachable: f64,
    /// Up to 20 of the worst reachable points: (left mm, X, radius, part angle deg).
    pub worst: Vec<[f64; 4]>,
    /// Stock surface points more than 0.05 mm inside the part (on the inner side of its
    /// nearest face): the tri-dexel's rays end there where a tool only grazed another family
    /// of them, not stock left (a gouge would show in the gouge check).
    pub inside: usize,
    /// Points left more than 0.05 mm where no tool square to X reaches (the shank above the
    /// ball meets the part: under an overhang): a 4-axis machine cannot finish them. Material
    /// LEFT on the part, never a cut into it (that is the gouge check's): "left under an
    /// overhang".
    pub undercut: usize,
    pub max_undercut: f64,
    #[serde(skip)]
    max_undercut_seen: f64,
    /// Where the deepest of those is: (X, radius, part angle deg).
    pub undercut_at: Option<[f64; 3]>,
    /// Of the reachable points left over 0.05 mm: those a tool over the axis cannot reach (its
    /// shank along the radius meets the part) but one offset in Y can; the most left there.
    pub needs_offset: usize,
    pub max_needs_offset: f64,
    /// Measured in the part's frame: the stock started from a file's solid (or one carried),
    /// not a round bar, and only its points inside the part's box were measured (a flat part on
    /// a fixture: the fixture and the bar round it are not material left on the part).
    pub part_frame: bool,
    /// Where the most left is, in the part's frame (X, Y, Z).
    pub max_xyz: Option<[f64; 3]>,
    /// The part's mesh as the measure needs it (outward faces): its edges not shared by
    /// two faces (0: closed), its shared edges whose two faces run them the same way (0:
    /// consistently wound), and the volume its faces bound by their winding as the measure takes
    /// it ([`outward_volume`]: about the axis on a rotary, under the faces in a vise's block;
    /// negative: inside out, read turned the right way round).
    pub mesh: MeshCheck,
}

/// Whether a mesh is closed and its faces wound consistently outward.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct MeshCheck {
    pub open_edges: usize,
    pub flipped_edges: usize,
    pub volume: f64,
}

impl MeshCheck {
    /// The sign that turns the faces' winding normals outward (-1: the mesh is wound inside out).
    pub fn out_sign(&self) -> f64 {
        if self.volume < 0.0 {
            -1.0
        } else {
            1.0
        }
    }

    /// [`Self::out_sign`] where every face is wound the same way, else 0: a face's normal says
    /// nothing of its side then (a reversed patch reads inside out), so nothing may be let
    /// through on it ([`crate::strategy::Beside::out`]).
    pub fn faces_out(&self) -> f64 {
        if self.flipped_edges > 0 {
            0.0
        } else {
            self.out_sign()
        }
    }

    /// Whether the mesh is inside out, open or inconsistently wound: what to warn of before
    /// reading "outside" by a face's normal (a planned pick, `check-picks`).
    pub fn unsound(&self) -> bool {
        !self.sound() || self.volume < 0.0
    }

    /// Whether "outside" can be told by the nearest face's normal.
    pub fn sound(&self) -> bool {
        self.open_edges == 0 && self.flipped_edges == 0 && self.volume != 0.0
    }
}

/// Check `mesh` (vertices matched within a micron).
pub fn check_mesh(mesh: &Mesh) -> MeshCheck {
    let key = |p: [f64; 3]| [0, 1, 2].map(|k| (p[k] * 1000.0).round() as i64);
    let mut edges: std::collections::HashMap<([i64; 3], [i64; 3]), (i32, i32)> = Default::default();
    let mut volume = 0.0;
    for t in &mesh.triangles {
        volume += dot(
            t[0],
            [
                t[1][1] * t[2][2] - t[1][2] * t[2][1],
                t[1][2] * t[2][0] - t[1][0] * t[2][2],
                t[1][0] * t[2][1] - t[1][1] * t[2][0],
            ],
        ) / 6.0;
        for k in 0..3 {
            let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
            if a == b {
                continue;
            }
            // (counted by the edge's ends in order: forward and backward)
            let e = if a < b { (a, b) } else { (b, a) };
            let c = edges.entry(e).or_insert((0, 0));
            if a < b {
                c.0 += 1;
            } else {
                c.1 += 1;
            }
        }
    }
    let (mut open, mut flipped) = (0, 0);
    for &(f, r) in edges.values() {
        if f + r != 2 {
            open += 1;
        } else if f != 1 {
            flipped += 1;
        }
    }
    MeshCheck {
        open_edges: open,
        flipped_edges: flipped,
        volume,
    }
}

/// The volume a part mesh's faces bound by their winding, as the measures of what is left on it
/// take it to turn its faces outward (negative: wound inside out). For a closed mesh both rules
/// give its volume. For an open one (a relief: a surface, not a solid) the rule follows the
/// setup, the side the tool comes from:
/// - `block` (a vise's block, 3-axis): the volume under the faces down to their lowest point
///   (each face's area seen from above, signed by its winding, times its centre's height over
///   that point), positive for a surface facing up wherever it is placed. About the origin, a
///   relief facing up below Z0 (the plaque in its vise) read inside out: its stock over it as
///   cut into it, a cut into it as stock over it.
/// - else (round a rotary axis, X): the volume about the origin, on that axis, as
///   [`check_mesh`] gives it: positive for a surface facing away from the axis, a patch of one
///   too, on whatever side of the axis it lies (under the axis, the rule above reads it inside
///   out).
pub fn outward_volume(mesh: &Mesh, block: bool) -> f64 {
    if !block {
        return mesh
            .triangles
            .iter()
            .map(|t| {
                dot(
                    t[0],
                    [
                        t[1][1] * t[2][2] - t[1][2] * t[2][1],
                        t[1][2] * t[2][0] - t[1][0] * t[2][2],
                        t[1][0] * t[2][1] - t[1][1] * t[2][0],
                    ],
                ) / 6.0
            })
            .sum();
    }
    let low = mesh
        .triangles
        .iter()
        .flatten()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    mesh.triangles
        .iter()
        .map(|t| {
            let (a, b, c) = (t[0], t[1], t[2]);
            let area = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0;
            area * ((a[2] + b[2] + c[2]) / 3.0 - low)
        })
        .sum()
}

/// The sign that turns a part mesh's winding normals outward for the measures of what is left on
/// it and of gouges into it (-1: wound inside out): [`outward_volume`]'s.
pub fn out_sign(mesh: &Mesh, block: bool) -> f64 {
    if outward_volume(mesh, block) < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// [`out_sign`] for a job's part: by the volume under it in a vise's block, about the axis on a
/// rotary.
pub fn out_sign_for(job: &Job, mesh: &Mesh) -> f64 {
    out_sign(mesh, job.stock_box.is_some())
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The point of triangle `t` nearest `p` (Ericson, Real-Time Collision Detection 5.1.5).
pub(crate) fn closest(p: [f64; 3], t: &[[f64; 3]; 3]) -> [f64; 3] {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let lerp = |u: [f64; 3], v: [f64; 3], s: f64| {
        [
            u[0] + (v[0] - u[0]) * s,
            u[1] + (v[1] - u[1]) * s,
            u[2] + (v[2] - u[2]) * s,
        ]
    };
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return lerp(a, b, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return lerp(a, c, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return lerp(b, c, (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ]
}

/// The part's triangles in cubes of `cell` mm, for nearest-point queries out to `reach`.
pub(crate) struct Near<'a> {
    mesh: &'a Mesh,
    lo: [f64; 3],
    cell: f64,
    reach: i64,
    cells: std::collections::HashMap<[i64; 3], Vec<u32>>,
}

impl<'a> Near<'a> {
    pub(crate) fn new(mesh: &'a Mesh, cell: f64, reach_mm: f64) -> Near<'a> {
        let (lo, _) = mesh.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
        let mut n = Near {
            mesh,
            lo,
            cell,
            reach: (reach_mm / cell).ceil() as i64,
            cells: Default::default(),
        };
        for (i, t) in mesh.triangles.iter().enumerate() {
            let mn = [0, 1, 2].map(|k| t[0][k].min(t[1][k]).min(t[2][k]));
            let mx = [0, 1, 2].map(|k| t[0][k].max(t[1][k]).max(t[2][k]));
            let (a, b) = (n.key(mn), n.key(mx));
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        n.cells.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        n
    }

    fn key(&self, p: [f64; 3]) -> [i64; 3] {
        [0, 1, 2].map(|k| ((p[k] - self.lo[k]) / self.cell).floor() as i64)
    }

    /// The nearest point of the part to `p` within the reach, its distance and the outward
    /// normal there (None: nothing within it): on an edge or a corner, its triangles' normals each
    /// by the angle it takes of the surface there, which says right which side of the part `p` is
    /// on (one triangle's, whichever was looked at first, said a point outside a sharp edge was
    /// inside: no material left there).
    pub(crate) fn nearest(&self, p: [f64; 3]) -> Option<(f64, [f64; 3], [f64; 3])> {
        self.nearest_cells(p, self.reach)
    }

    /// [`Near::nearest`], looked for only as far as `reach_mm` (at most the reach it was made
    /// with): a nearer surface is found all the same; one further may be.
    pub(crate) fn nearest_within(
        &self,
        p: [f64; 3],
        reach_mm: f64,
    ) -> Option<(f64, [f64; 3], [f64; 3])> {
        let r = ((reach_mm / self.cell).ceil() as i64).clamp(0, self.reach);
        self.nearest_cells(p, r)
    }

    fn nearest_cells(&self, p: [f64; 3], r: i64) -> Option<(f64, [f64; 3], [f64; 3])> {
        let k = self.key(p);
        // (the nearest point, the normals' sum there)
        let mut best: Option<(f64, [f64; 3], [f64; 3])> = None;
        let mut seen: Vec<u32> = Vec::new();
        for x in -r..=r {
            for y in -r..=r {
                for z in -r..=r {
                    let Some(v) = self.cells.get(&[k[0] + x, k[1] + y, k[2] + z]) else {
                        continue;
                    };
                    for &i in v {
                        let t = &self.mesh.triangles[i as usize];
                        let q = closest(p, t);
                        let d = dot(sub(p, q), sub(p, q)).sqrt();
                        let same = 1e-9 * (1.0 + d);
                        match &mut best {
                            Some(b) if d > b.0 + same => continue,
                            // (the same point of another triangle; one in two cells, once)
                            Some(b)
                                if d >= b.0 - same
                                    && dot(sub(q, b.1), sub(q, b.1)).sqrt() <= 1e-6 =>
                            {
                                if !seen.contains(&i) {
                                    seen.push(i);
                                    let n = angled_normal(t, q);
                                    for (a, v) in b.2.iter_mut().zip(n) {
                                        *a += v;
                                    }
                                }
                            }
                            // (as near, somewhere else: the first one's)
                            Some(b) if d >= b.0 => continue,
                            _ => {
                                seen.clear();
                                seen.push(i);
                                best = Some((d, q, angled_normal(t, q)));
                            }
                        }
                    }
                }
            }
        }
        best.map(|(d, q, n)| {
            let l = dot(n, n).sqrt().max(1e-12);
            (d, q, [n[0] / l, n[1] / l, n[2] / l])
        })
    }
}

/// A triangle's unit normal by how much of the surface round its point `q` it takes: all of it
/// (2 pi) inside it, half on an edge, its angle at a corner. (Zero: it has no area.)
fn angled_normal(t: &crate::mesh::Triangle, q: [f64; 3]) -> [f64; 3] {
    let cross = |u: [f64; 3], v: [f64; 3]| {
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    };
    let len = |v: [f64; 3]| dot(v, v).sqrt();
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let l = len(n);
    if l < 1e-15 {
        return [0.0; 3];
    }
    let mut weight = std::f64::consts::TAU;
    for k in 0..3 {
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        if len(sub(q, a)) <= 1e-7 {
            let (u, v) = (sub(b, a), sub(c, a));
            weight = len(cross(u, v)).datan2(dot(u, v));
            break;
        }
        // (on the edge from a to b)
        let e = sub(b, a);
        let el = len(e);
        if el > 1e-12 && len(cross(e, sub(q, a))) / el <= 1e-7 {
            weight = std::f64::consts::PI;
        }
    }
    n.map(|v| v / l * weight)
}

/// The tool's solid for the replay: a ball's or a flat's, as long as its flutes (or 20 mm).
pub fn solid(job: &Job, t: u32) -> Option<ToolSolid> {
    let d = job.tool(t)?;
    let height = d.flute_length.unwrap_or(20.0).max(5.0);
    Some(match d.shape {
        ToolShape::Ball { diameter } => ToolSolid {
            radius: diameter / 2.0,
            ball: true,
            height,
            cone: 0.0,
            tip: 0.0,
        },
        ToolShape::Flat { diameter } => ToolSolid {
            radius: diameter / 2.0,
            ball: false,
            height,
            cone: 0.0,
            tip: 0.0,
        },
        // (its own ball and cone; one the planner refuses: a ball of its size)
        ToolShape::TaperedBall { diameter, .. } => match crate::cutter_for(t, d.shape) {
            Ok(c) => ToolSolid::of_cutter(&c, height),
            Err(_) => ToolSolid {
                radius: diameter / 2.0,
                ball: true,
                height,
                cone: 0.0,
                tip: 0.0,
            },
        },
        // (its cone: a knurl's grooves V-shaped as cut)
        ToolShape::Vbit { diameter, angle } => ToolSolid {
            radius: diameter.unwrap_or(3.175) / 2.0,
            ball: false,
            height,
            cone: (angle / 2.0).to_radians().tan(),
            tip: 0.0,
        },
    })
}

/// The simulated stock in 3D, for the view: the surface of a tri-dexel of the bar (`h` mm
/// apart) every program cut, and at each of its vertices what is left over the part (mm;
/// negative inside it, overcut, as deep as it is in, to the reach, but 0 where an intended
/// feature (a knurl, an engraving: `intended_tags`) cut it; NaN past the part's ends or
/// with no part). Not a radial map: a
/// blade over a hollow stays a blade and the hollow stays hollow (Mar's impeller: the radial
/// map's one radius a ray filled under its leaning blades and stepped along their edges).
pub struct StockSurface {
    pub mesh: crate::dexel::SurfaceMesh,
    pub left: Vec<f32>,
    pub h: f64,
}

/// The stock a rotary job starts from, as a tri-dexel of `h` mm: its bar, or (a stock from a
/// file, or carried as a solid: a flat blank on a fixture) only what is inside that solid, and
/// the solid (None: a round bar).
fn start(job: &Job, h: f64) -> (Dexel, Option<std::sync::Arc<Mesh>>) {
    let mut dx = Dexel::bar(job.stock.radius, job.stock.length, h);
    let solid = job
        .carried
        .as_ref()
        .and_then(|c| crate::carry::solid_of(c))
        .filter(|m| !m.triangles.is_empty());
    if let Some(m) = &solid {
        dx.carve(m);
    }
    (dx, solid)
}

/// Whether a stock point is measured against the part: on its own X length (`slack` mm either
/// way), and (a stock not a round bar: `stock`, its starting solid) not a point of that solid's
/// own surface, uncut, outside the part's box: the fixture and the blank round the part, which
/// no operation was to cut, are not material left on it. (Cut there, it is: a floor left high
/// over the part's top.)
fn on_part(p: [f64; 3], lo: [f64; 3], hi: [f64; 3], stock: Option<&Near>, slack: f64) -> bool {
    if p[0] < lo[0] - slack || p[0] > hi[0] + slack {
        return false;
    }
    let Some(s) = stock else { return true };
    let in_box = (1..3).all(|k| p[k] >= lo[k] - 0.05 && p[k] <= hi[k] + 0.05);
    in_box || s.nearest_within(p, 0.01).is_none_or(|(d, _, _)| d > UNCUT)
}

/// A stock point this near its starting solid's surface (mm) is uncut: the rays end on it.
const UNCUT: f64 = 1e-3;

/// See [`StockSurface`].
pub fn stock_surface(job: &Job, tps: &[Toolpath], mesh: Option<&Mesh>, h: f64) -> StockSurface {
    let (mut dx, from_solid) = start(job, h);
    // (who cut each place kept: inside the part where a knurl, an engraving or the like cut it is
    // intended, no overcut; as the simulation's gouges, `intended_tags`)
    dx.track_ops();
    let intended = crate::intended_tags(job, tps);
    // (its work: each move replayed, then the surface made and measured, a quarter as much
    // each)
    let segs: Vec<_> = tps
        .iter()
        .map(|tp| crate::sim::segments(std::slice::from_ref(tp)))
        .collect();
    let moves: usize = segs.iter().map(Vec::len).sum();
    let began = crate::work_begin(moves + moves / 2);
    for sg in &segs {
        replay(&mut dx, sg, &|t| solid(job, t), h, 0.15);
    }
    let surf = dx.surface_mesh_working(moves / 4);
    let mut left = vec![f32::NAN; surf.positions.len() / 3];
    let per = (left.len() / (moves / 4).max(1)).max(1);
    if let Some(m) = mesh.filter(|m| !m.triangles.is_empty()) {
        let near = Near::new(m, 1.0, 2.0);
        let out_sign = out_sign_for(job, m);
        let (lo, hi) = m.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
        let stock = from_solid.as_deref().map(|s| Near::new(s, 1.0, 0.01));
        for (v, l) in left.iter_mut().enumerate() {
            if v % per == 0 {
                crate::work(1);
            }
            let p = [0, 1, 2].map(|k| surf.positions[3 * v + k] as f64);
            if !on_part(p, lo, hi, stock.as_ref(), h) {
                continue;
            }
            *l = match near.nearest(p) {
                Some((d, q, n)) => {
                    let n = n.map(|c| c * out_sign);
                    if dot(sub(p, q), n) <= 0.0 {
                        if surf.ops.get(v).is_some_and(|o| intended.contains(o)) {
                            0.0
                        } else {
                            -d as f32
                        }
                    } else {
                        d as f32
                    }
                }
                None => 2.0,
            };
        }
    }
    crate::work_end(began);
    StockSurface {
        mesh: surf,
        left,
        h,
    }
}

/// Replay `tps` (a rotary job on its bar) through a tri-dexel of `h` mm and measure what is
/// left on `mesh`'s surfaces. `reach_r`: the finishing ball's radius, for the inside corners
/// it cannot reach.
pub fn left_in_3d(job: &Job, tps: &[Toolpath], mesh: &Mesh, h: f64, reach_r: f64) -> Left3d {
    let (mut dx, from_solid) = start(job, h);
    for tp in tps {
        let segs = crate::sim::segments(std::slice::from_ref(tp));
        replay(&mut dx, &segs, &|t| solid(job, t), h, 0.15);
    }
    let near = Near::new(mesh, 1.0, 2.0);
    // (a mesh wound inside out: its normals read the other way; the volume reported, the one the
    // sign is taken from)
    let block = job.stock_box.is_some();
    let check = MeshCheck {
        volume: outward_volume(mesh, block),
        ..check_mesh(mesh)
    };
    let out_sign = out_sign(mesh, block);
    let (lo, hi) = mesh.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
    let mut out = Left3d {
        points: 0,
        over: [0; 4],
        max_left: 0.0,
        max_at: None,
        unreachable: 0,
        max_unreachable: 0.0,
        worst: Vec::new(),
        inside: 0,
        undercut: 0,
        max_undercut: 0.0,
        max_undercut_seen: 0.0,
        undercut_at: None,
        needs_offset: 0,
        max_needs_offset: 0.0,
        mesh: check,
        part_frame: from_solid.is_some(),
        max_xyz: None,
    };
    let mut worst: Vec<[f64; 4]> = Vec::new();
    let stock = from_solid.as_deref().map(|s| Near::new(s, 1.0, 0.01));
    for p in dx.surface_points() {
        // (the part's own length: not the bar behind it, nor the face the parting leaves)
        if !on_part(p, lo, hi, stock.as_ref(), -0.05) {
            continue;
        }
        out.points += 1;
        let (d, q, n) = match near.nearest(p) {
            Some(v) => v,
            None => (2.0, p, [0.0; 3]),
        };
        if d <= 0.05 {
            continue;
        }
        // (inside the part: on the inner side of its nearest face)
        let n = [n[0] * out_sign, n[1] * out_sign, n[2] * out_sign];
        if dot(sub(p, q), n) <= 0.0 {
            out.inside += 1;
            continue;
        }
        // (an inside corner narrower than the ball: a ball touching the part at the nearest
        // point would be in the part elsewhere)
        let c = [
            q[0] + n[0] * reach_r,
            q[1] + n[1] * reach_r,
            q[2] + n[2] * reach_r,
        ];
        let blocked = near
            .nearest(c)
            .is_some_and(|(dc, _, _)| dc < reach_r - 0.02);
        if blocked && d < reach_r {
            out.unreachable += 1;
            out.max_unreachable = out.max_unreachable.max(d);
            continue;
        }
        // (a face a 4-axis machine's tool cannot come at: its axis is square to X, and along
        // every such axis near the face's normal the shank above the ball meets the part:
        // under a blade leaning over)
        let (py, pz) = (n[1], n[2]);
        let pl = py.hypot(pz);
        if pl > 0.2 {
            let base = pz.atan2(py);
            let clear = |dir: [f64; 3]| {
                (1..=30).all(|k| {
                    let s = k as f64 * 0.5;
                    let at = [c[0], c[1] + dir[1] * s, c[2] + dir[2] * s];
                    near.nearest(at)
                        .is_none_or(|(dc, _, _)| dc >= reach_r - 0.02)
                })
            };
            let open = [-40.0f64, -20.0, 0.0, 20.0, 40.0].iter().any(|dg| {
                let t = base + dg.to_radians();
                clear([0.0, t.cos(), t.sin()])
            });
            // (over the axis its shank runs along the radius through the ball's centre:
            // blocked there but open off it, only a tool offset in Y reaches)
            let cr = c[1].hypot(c[2]).max(1e-9);
            if open && !clear([0.0, c[1] / cr, c[2] / cr]) {
                out.needs_offset += 1;
                out.max_needs_offset = out.max_needs_offset.max(d);
            }
            if !open {
                out.undercut += 1;
                out.max_undercut = out.max_undercut.max(d);
                if d > out.max_undercut_seen {
                    out.max_undercut_seen = d;
                    out.undercut_at = Some([p[0], p[1].hypot(p[2]), p[2].atan2(p[1]).to_degrees()]);
                }
                continue;
            }
        }
        for (j, t) in [0.05, 0.1, 0.2, 0.5].iter().enumerate() {
            if d > *t {
                out.over[j] += 1;
            }
        }
        let at = [p[0], p[1].hypot(p[2]), p[2].atan2(p[1]).to_degrees()];
        if d > out.max_left {
            out.max_left = d;
            out.max_at = Some(at);
            out.max_xyz = Some(p);
        }
        worst.push([d, at[0], at[1], at[2]]);
    }
    worst.sort_by(|a, b| b[0].total_cmp(&a[0]));
    worst.truncate(20);
    out.worst = worst;
    out
}

/// What is left, face by face (survey item 11): the point-vector check (Jerard and Drysdale)
/// on each face of the part, and how far a 4-axis tool can lean there.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FaceCover {
    /// The face: a face region's id ([`crate::geometry::face_regions`] at 30°) or a pick as
    /// given.
    pub id: String,
    /// Points checked (about `spacing` mm apart over its triangles).
    pub points: usize,
    /// The most stock left along a point's normal (mm, at most 1), and the share of its points
    /// with more than 0.05 mm.
    pub worst: f64,
    pub over: f64,
    /// The deepest a ball went into the part at a point (mm; its centre nearer than its
    /// radius, along the feed moves).
    pub gouge: f64,
    /// How many degrees round the axis a tool square to X may lean at its points and touch
    /// them with its ball, its shank clear of the part: the median over the face (0: no
    /// 4-axis pass reaches it), and the share of its points with none.
    pub lean_deg: f64,
    pub unreachable: f64,
}

/// The whole report: each face (worst first), and the faces left for a rest finish.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Coverage {
    pub faces: Vec<FaceCover>,
    /// The triangles with a point left over 0.05 mm that a tool reaches, as one painted face id
    /// (`tri:...`, [`crate::surface::painted_id`]): picks for a rest finishing ("auto rest").
    pub rest: Option<String>,
    /// The simulation's grain (mm).
    pub h: f64,
}

/// [`Coverage`] of `mesh` after `tps` (a rotary job on its bar, replayed through a tri-dexel of
/// `h` mm): `faces` the picks to report on (face ids or painted ids; empty: every face region),
/// `reach_r` the finishing ball's radius (its centre a radius off each point), `spacing` the
/// points' spacing.
pub fn coverage(
    job: &Job,
    tps: &[Toolpath],
    mesh: &Mesh,
    faces: &[String],
    h: f64,
    reach_r: f64,
    spacing: f64,
) -> Result<Coverage, String> {
    let mut dx = Dexel::bar(job.stock.radius, job.stock.length, h);
    // (the balls' centres along the feed moves, for the gouges: a point a ball's centre came
    // nearer than its radius; exact where the tri-dexel's rays, a grain apart, read a face's
    // edge as cut)
    let cell = 0.5;
    let key = |p: [f64; 3]| [0, 1, 2].map(|k| (p[k] / cell).floor() as i64);
    let mut balls: std::collections::HashMap<[i64; 3], Vec<([f64; 3], f64)>> = Default::default();
    for tp in tps {
        let segs = crate::sim::segments(std::slice::from_ref(tp));
        replay(&mut dx, &segs, &|t| solid(job, t), h, 0.15);
        for sg in &segs {
            let (Some(from), Some(t)) = (sg.from, sg.tool.and_then(|t| solid(job, t))) else {
                continue;
            };
            if sg.rapid || !t.ball {
                continue;
            }
            let n = (crate::dexel::seg_len(sg, from) / 0.05)
                .ceil()
                .clamp(1.0, 4000.0) as usize;
            for k in 0..=n {
                let (tip, dir) = crate::dexel::seg_at(sg, from, k as f64 / n as f64);
                let c = [0, 1, 2].map(|i| tip[i] + t.radius * dir[i]);
                balls.entry(key(c)).or_default().push((c, t.radius));
            }
        }
    }
    let gouge_at = |p: [f64; 3]| {
        let g = key(p);
        let mut most = 0.0f64;
        for dx in -3..=3 {
            for dy in -3..=3 {
                for dz in -3..=3 {
                    if let Some(v) = balls.get(&[g[0] + dx, g[1] + dy, g[2] + dz]) {
                        for &(c, r) in v {
                            let d = dot(sub(c, p), sub(c, p)).sqrt();
                            most = most.max(r - d);
                        }
                    }
                }
            }
        }
        most
    };
    let near = Near::new(mesh, 1.0, reach_r + 2.0);
    let out_sign = out_sign_for(job, mesh);
    let n = mesh.triangles.len();
    // the faces: (id, its triangles)
    let groups: Vec<(String, Vec<usize>)> = if faces.is_empty() {
        let (regions, label) = crate::geometry::face_regions(mesh, 30.0);
        regions
            .iter()
            .enumerate()
            .map(|(k, r)| (r.id.clone(), (0..n).filter(|&i| label[i] == k).collect()))
            .collect()
    } else {
        let (regions, label) = crate::geometry::face_regions(mesh, 30.0);
        faces
            .iter()
            .map(|id| match crate::surface::painted(id, n) {
                Some(t) => t.map(|t| (id.clone(), t)),
                None => regions
                    .iter()
                    .position(|r| &r.id == id)
                    .map(|k| (id.clone(), (0..n).filter(|&i| label[i] == k).collect()))
                    .ok_or(format!("the part has no face {id:?}")),
            })
            .collect::<Result<_, _>>()?
    };
    let (lo, hi) = mesh.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
    let step = (0.5 * h).max(0.01);
    let mut rest = vec![false; n];
    let mut out = Vec::new();
    for (id, tris) in groups {
        let (mut pts, mut worst, mut over, mut gouge, mut none) =
            (0usize, 0.0f64, 0usize, 0.0f64, 0usize);
        let mut leans: Vec<f64> = Vec::new();
        for &ti in &tris {
            let t = &mesh.triangles[ti];
            let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let c = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let l = dot(c, c).sqrt();
            if l < 1e-12 {
                continue;
            }
            let nrm = c.map(|x| x / l * out_sign);
            // (about `spacing` apart by area, over the triangle evenly: the R2 sequence, folded
            // back into the triangle; a long thin one no denser than a round one)
            let count = ((0.5 * l) / (spacing * spacing)).ceil().max(1.0) as usize;
            let (g1, g2) = (0.754_877_666_246_692_8, 0.569_840_290_998_053_3);
            for q in 0..count {
                {
                    let (mut a, mut b) =
                        ((0.5 + g1 * q as f64).fract(), (0.5 + g2 * q as f64).fract());
                    if a + b > 1.0 {
                        (a, b) = (1.0 - a, 1.0 - b);
                    }
                    let p = [0, 1, 2].map(|k| t[0][k] + a * u[k] + b * v[k]);
                    // (the part's own length: not the bar behind it, nor its parted face)
                    if p[0] < lo[0] + 0.05 || p[0] > hi[0] - 0.05 {
                        continue;
                    }
                    pts += 1;
                    let at = |s: f64| [0, 1, 2].map(|k| p[k] + s * nrm[k]);
                    // stock along the normal, out from the face, and into the part
                    let mut left = 0.0;
                    let mut s = step;
                    while s <= 1.0 && dx.solid_at(at(s)) {
                        left = s;
                        s += step;
                    }
                    let cut = gouge_at(p);
                    // (the leans a tool square to X may take: its ball's centre a radius off the
                    // face, the shank from it clear of the part, the axis no more than square
                    // to the face)
                    let cb = at(reach_r);
                    let ball_clear = near
                        .nearest_within(cb, reach_r)
                        .is_none_or(|(d, _, _)| d >= reach_r - 0.02);
                    let mut lean = 0.0;
                    if ball_clear {
                        for k in 0..36 {
                            let th = (k as f64 * 10.0).to_radians();
                            let dir = [0.0, th.cos(), th.sin()];
                            // (the ball touches the point: the axis no further than square to
                            // its normal)
                            if dot(dir, nrm) < -0.05 {
                                continue;
                            }
                            let clear = (1..=30).all(|q| {
                                let s = q as f64 * 0.5;
                                let r = [cb[0], cb[1] + dir[1] * s, cb[2] + dir[2] * s];
                                near.nearest_within(r, reach_r)
                                    .is_none_or(|(d, _, _)| d >= reach_r - 0.02)
                            });
                            if clear {
                                lean += 10.0;
                            }
                        }
                    }
                    leans.push(lean);
                    if lean == 0.0 {
                        none += 1;
                    }
                    // (a gouge past a hair, where the part was in the stock)
                    if cut > 0.01 && p[1].hypot(p[2]) < job.stock.radius {
                        gouge = gouge.max(cut);
                    }
                    worst = worst.max(left);
                    if left > 0.05 {
                        over += 1;
                        if lean > 0.0 {
                            rest[ti] = true;
                        }
                    }
                }
            }
        }
        if pts == 0 {
            continue;
        }
        leans.sort_by(f64::total_cmp);
        out.push(FaceCover {
            id,
            points: pts,
            worst,
            over: over as f64 / pts as f64,
            gouge,
            lean_deg: leans[leans.len() / 2],
            unreachable: none as f64 / pts as f64,
        });
    }
    out.sort_by(|a, b| b.over.total_cmp(&a.over).then(b.worst.total_cmp(&a.worst)));
    Ok(Coverage {
        faces: out,
        rest: rest
            .iter()
            .any(|&r| r)
            .then(|| crate::surface::painted_id(&rest)),
        h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prism of a convex outline (counter-clockwise in X, Y) from Z 0 to `h`, turned about X and
    /// Z by `tilt`.
    fn prism(outline: &[[f64; 2]], h: f64, tilt: f64) -> Mesh {
        let (s, c) = tilt.dsin_cos();
        let at = |p: [f64; 2], z: f64| {
            let (y, z) = (p[1] * c - z * s, p[1] * s + z * c);
            [p[0] * c - y * s, p[0] * s + y * c, z]
        };
        let n = outline.len();
        let mut t = Vec::new();
        for k in 0..n {
            let (a, b) = (outline[k], outline[(k + 1) % n]);
            t.push([at(a, 0.0), at(b, 0.0), at(b, h)]);
            t.push([at(a, 0.0), at(b, h), at(a, h)]);
            if k >= 2 {
                t.push([at(outline[0], h), at(outline[k - 1], h), at(outline[k], h)]);
                t.push([
                    at(outline[0], 0.0),
                    at(outline[k], 0.0),
                    at(outline[k - 1], 0.0),
                ]);
            }
        }
        Mesh {
            triangles: t,
            faces: Vec::new(),
        }
    }

    /// In a vise's block an open relief facing up reads outward wherever it is placed (below Z0
    /// its volume about the origin is negative: it read inside out), one facing down inward. Round
    /// the rotary axis an open patch facing away from it reads outward on any side of the axis,
    /// below it too (where the volume under it would read it inside out). A closed mesh reads as
    /// its volume says by either rule, turned or not, anywhere.
    #[test]
    fn an_open_relief_faces_out_by_its_setup() {
        let relief = |z0: f64, up: bool| {
            let h = |x: f64, y: f64| z0 + 0.5 * (x * 0.7).sin() * (y * 0.4).cos();
            let mut t = Vec::new();
            for i in 0..20 {
                for j in 0..20 {
                    let p = |i: i32, j: i32| {
                        let (x, y) = (f64::from(i), f64::from(j));
                        [x, y, h(x, y)]
                    };
                    let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
                    if up {
                        t.extend([[a, b, c], [a, c, d]]);
                    } else {
                        t.extend([[a, c, b], [a, d, c]]);
                    }
                }
            }
            Mesh {
                triangles: t,
                faces: Vec::new(),
            }
        };
        for z0 in [-4.0, 0.0, 6.0] {
            assert_eq!(out_sign(&relief(z0, true), true), 1.0, "up at {z0}");
            assert_eq!(out_sign(&relief(z0, false), true), -1.0, "down at {z0}");
        }
        // (the old rule, by the volume about the origin: the relief below Z0 read inside out)
        assert_eq!(out_sign(&relief(-4.0, true), false), -1.0);
        // (a patch of a bar's surface, radius 8, X 0 to 20, facing away from the axis, from
        // `from` to `to` degrees off the top (+Z) round X)
        let patch = |from: f64, to: f64, out: bool| {
            let at = |x: f64, deg: f64| {
                let (s, c) = deg.to_radians().dsin_cos();
                [x, 8.0 * s, 8.0 * c]
            };
            let mut t = Vec::new();
            let n = 24;
            for k in 0..n {
                let (a0, a1) = (
                    from + (to - from) * k as f64 / n as f64,
                    from + (to - from) * (k + 1) as f64 / n as f64,
                );
                for x in 0..10 {
                    let (x0, x1) = (2.0 * x as f64, 2.0 * (x + 1) as f64);
                    let (a, b, c, d) = (at(x0, a0), at(x1, a0), at(x1, a1), at(x0, a1));
                    if out {
                        t.extend([[a, b, c], [a, c, d]]);
                    } else {
                        t.extend([[a, c, b], [a, d, c]]);
                    }
                }
            }
            Mesh {
                triangles: t,
                faces: Vec::new(),
            }
        };
        let top = patch(-45.0, 45.0, true);
        // (the patch on top faces up: (x, 8 sin, 8 cos) with the angle growing towards +Y)
        let [a, b, c] = top.triangles[0];
        let (u, v) = (sub(b, a), sub(c, a));
        assert!(u[0] * v[1] - u[1] * v[0] > 0.0, "{:?}", top.triangles[0]);
        for (from, to) in [(-45.0, 45.0), (45.0, 135.0), (135.0, 225.0), (200.0, 300.0)] {
            assert_eq!(
                out_sign(&patch(from, to, true), false),
                1.0,
                "{from} to {to}"
            );
            assert_eq!(
                out_sign(&patch(from, to, false), false),
                -1.0,
                "{from} to {to}, turned"
            );
        }
        // (under the axis the volume under it reads the patch inside out: not the rotary's rule)
        assert_eq!(out_sign(&patch(135.0, 225.0, true), true), -1.0);
        let square = [[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [0.0, 2.0]];
        for tilt in [0.0, 30.0, 170.0] {
            let mut m = prism(&square, 4.0, tilt);
            for t in m.triangles.iter_mut().flatten() {
                t[2] -= 9.0;
            }
            for block in [true, false] {
                assert_eq!(
                    out_sign(&m, block),
                    check_mesh(&m).out_sign(),
                    "tilt {tilt}"
                );
                assert_eq!(out_sign(&m, block), 1.0, "tilt {tilt}");
                assert!(
                    (outward_volume(&m, block) - 24.0).abs() < 1e-9,
                    "tilt {tilt}"
                );
            }
            m.triangles.iter_mut().for_each(|t| t.swap(1, 2));
            for block in [true, false] {
                assert_eq!(out_sign(&m, block), -1.0, "tilt {tilt}, turned");
            }
        }
    }

    /// How many times the mesh goes round `p` (1 inside, 0 outside): its triangles' solid angles.
    fn winding(mesh: &Mesh, p: [f64; 3]) -> f64 {
        let len = |v: [f64; 3]| dot(v, v).sqrt();
        let mut w = 0.0;
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|q| sub(q, p));
            let cr = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            let (la, lb, lc) = (len(a), len(b), len(c));
            let den = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
            w += 2.0 * dot(a, cr).datan2(den);
        }
        w / (4.0 * std::f64::consts::PI)
    }

    /// (Mar: no material left shown at a blade's sharp edges, where there was some) round a sharp
    /// edge or corner, every point is on the side of the part it is on: its nearest triangles'
    /// normals together say so, one of them alone does not.
    #[test]
    fn which_side_of_the_part_a_point_is_on_is_right_at_sharp_edges() {
        let outlines: [Vec<[f64; 2]>; 4] = [
            // a blade's edge of 12 degrees, a cube, a slab with a 30 degree end, a sliver
            vec![[0.0, 0.0], [3.0, -0.3], [3.0, 0.3]],
            vec![[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]],
            vec![[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.7, 1.0]],
            vec![[0.0, 0.0], [3.0, 0.0], [3.0, 0.1], [0.0, 0.1]],
        ];
        let (mut points, mut one_wrong) = (0, 0);
        for (k, o) in outlines.iter().enumerate() {
            for tilt in [0.0, 0.4, 1.1] {
                let mesh = prism(o, 2.0, tilt);
                let near = Near::new(&mesh, 1.0, 2.0);
                let (lo, hi) = mesh.bounds().unwrap();
                let mut seed = 77 + k as u64;
                let mut rnd = || {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    (seed >> 33) as f64 / (1u64 << 31) as f64
                };
                for _ in 0..4000 {
                    let p = [0, 1, 2].map(|c| lo[c] - 1.0 + (hi[c] - lo[c] + 2.0) * rnd());
                    let Some((d, q, n)) = near.nearest(p) else {
                        continue;
                    };
                    if d < 1e-4 {
                        continue;
                    }
                    let inside = winding(&mesh, p) > 0.5;
                    points += 1;
                    assert_eq!(
                        dot(sub(p, q), n) <= 0.0,
                        inside,
                        "{k} {tilt}: {p:?} nearest {q:?} at {d}, normal {n:?}"
                    );
                    // (one triangle's normal, the first as near)
                    let first = mesh
                        .triangles
                        .iter()
                        .find(|t| {
                            let c = closest(p, t);
                            dot(sub(p, c), sub(p, c)).sqrt() <= d + 1e-9
                        })
                        .unwrap();
                    let (u, v) = (sub(first[1], first[0]), sub(first[2], first[0]));
                    let m = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    one_wrong += ((dot(sub(p, q), m) <= 0.0) != inside) as usize;
                }
            }
        }
        assert!(points > 20_000, "{points}");
        // (the points the old rule had on the wrong side)
        assert!(one_wrong > 300, "{one_wrong}");
        println!("{one_wrong} of {points} points on the wrong side by one triangle's normal");
    }
}
