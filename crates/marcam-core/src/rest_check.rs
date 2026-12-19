//! (Mar's impeller finish comparison, refinement 6) A warning for rest material: a rotary
//! finishing operation with picked faces that leaves more than [`SHARE`] of their area uncut
//! once the whole setup is cut (the ball too big for a groove's root, a range that stops short,
//! a roughing that did not reach). A warning only: no toolpath is ever changed.
//!
//! It is a check of its own, not part of planning: nothing here slows a plan, the pool's helpers
//! and a carried setup's plan do not run it. The browser's `plan_and_post` only reads its kept
//! answer ([`cached`]) and says `rest_pending` on a miss; a worker of the page's own (`rest`,
//! never the simulating one) runs `restCheck` ([`check_cached`]) off the plan's critical path.
//! The answer is kept per setup ([`CheckCache::rest`]) under a key of the geometry only
//! ([`key`]): a feed or a name edit hits. The CLI and MCP run it at once ([`check`]). Its
//! warnings are not notes of the toolpaths, so they are not in the NC header
//! (the exact stock's turned poses use the host's `sin_cos`: a note decided at a threshold must
//! not make G-code differ between hosts). They reach the page's issues list, `marcam run` and the
//! MCP `plan` like the jaw check's.
//!
//! "Uncut" is the Surface finish measure's ([`crate::surface_finish::UNCUT`]: more than 0.1 mm
//! left round a site). It is measured on the exact stock ([`crate::exact::Scene`]) after every
//! operation of the job (one setup: its programs are outputs, so a later finish in another
//! output that reaches the rest clears the warning; a later setup does not), at a sparse sample
//! of the picked faces ([`Cfg`]).
//!
//! Which operations: the rotary finishing operations (finish, parallel, flowline, adaptive
//! finish) with picked faces that leave no stock on purpose (`leave_axial` and `leave_radial`
//! each under [`UNCUT`] less 0.05 mm). An operation with no picks is not checked (its whole-part
//! area would count what another setup finishes), nor a roughing or a wall or deburr operation.

use crate::check_cache::{job_base, CheckCache};
use crate::exact::Scene;
use crate::job::{Job, Operation};
use crate::surface_finish::{self, Opts, UNCUT};
use crate::toolpath::Toolpath;
use crate::Mesh;
use std::hash::{Hash, Hasher};

/// Sites measured at a time: a batch after which the verdict may be settled ([`verdict`]).
const BATCH: usize = 40;

/// Warn when more than this share of the picked faces' sites is uncut.
pub const SHARE: f64 = 0.10;
/// Fewest sites seen before a share is told.
pub const MIN_SEEN: usize = 30;

/// How it is sampled: 200 sites on every core natively; 80 where the host has one thread (the
/// browser's worker), two lines through each (along X and across it). On the impeller that is
/// within a few points of 500 sites and four lines at about a tenth of the cost.
#[derive(Debug, Clone, Copy)]
pub struct Cfg {
    /// Most sites over an operation's picked faces.
    pub sites: usize,
    pub opts: Opts,
    /// Lines cast through each site (1 to 4).
    pub lines: usize,
}

impl Default for Cfg {
    /// Fewer sites where the host has one thread (the browser's worker).
    fn default() -> Cfg {
        Cfg {
            sites: if cfg!(target_arch = "wasm32") {
                80
            } else {
                200
            },
            opts: Opts {
                spacing: 1.0,
                window: 0.6,
                step: 0.1,
            },
            lines: 2,
        }
    }
}

/// One operation found to leave rest material.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The program's name and place in the job, and the operation's number in the plan (0 for
    /// the first).
    pub program: String,
    pub index: usize,
    pub op: u32,
    pub kind: &'static str,
    pub seen: usize,
    /// The share of the sites seen that are uncut (0..1) and the most left round them (mm).
    pub share: f64,
    pub up_to: f64,
    /// More than half of the uncut sites have only deep stock (0.5 mm or more) round them:
    /// nothing cuts there (the operation's range or reach, or nothing roughed it).
    pub deep: bool,
}

impl Found {
    /// What is said, naming the operation as `[op#k]` (the page puts its project id there;
    /// [`plain`] its number).
    pub fn said(&self) -> String {
        let how = if self.deep {
            "nothing cuts here: widen the range, or rough it first"
        } else {
            "a smaller ball or a wider range reaches the rest"
        };
        format!(
            "REST: {} [op#{}] leaves {:.0}% of its picked faces uncut (up to {}): {how}",
            self.kind,
            self.op,
            100.0 * self.share,
            if self.up_to >= 0.5 {
                "0.5 mm or more".to_string()
            } else {
                format!("{:.1} mm", self.up_to)
            }
        )
    }
}

/// A said warning with `[op#k]` as "op k+1" (where the project's ids are not known).
pub fn plain(said: &str) -> String {
    match (said.find("[op#"), said.find(']')) {
        (Some(i), Some(j)) if j > i => match said[i + 4..j].parse::<u32>() {
            Ok(k) => format!("{}op {}{}", &said[..i], k + 1, &said[j + 1..]),
            Err(_) => said.to_string(),
        },
        _ => said.to_string(),
    }
}

/// The operation's picks, if it is checked.
fn checked(op: &Operation) -> Option<&[String]> {
    let (faces, axial, radial) = match op {
        Operation::RotaryFinish(o) | Operation::RotaryParallel(o) => {
            (&o.faces, o.leave_axial, o.leave_radial)
        }
        Operation::RotaryFlowline(o) => (&o.faces, o.leave_axial, o.leave_radial),
        Operation::RotaryAdaptiveFinish(o) => (&o.faces, o.leave_axial, o.leave_radial),
        _ => return None,
    };
    // (stock left on purpose: a finish after it takes it off)
    (!faces.is_empty() && axial.max(radial) + 0.05 < UNCUT).then_some(faces.as_slice())
}

/// The program's name and the number in the plan of each operation checked.
fn todo(job: &Job) -> Vec<(usize, u32, &Operation)> {
    let mut out = Vec::new();
    let mut id = 0u32;
    for (p, prog) in job.programs.iter().enumerate() {
        for op in &prog.operations {
            if checked(op).is_some() {
                out.push((p, id, op));
            }
            id += 1;
        }
    }
    out
}

/// The operations of `job` that leave rest material on their picks, as planned in `tps`
/// (`mesh`: the part, else its revolved profile).
pub fn check(job: &Job, tps: &[Toolpath], mesh: Option<&Mesh>) -> Vec<Found> {
    found(job, tps, mesh, &Cfg::default())
}

/// What the sites measured so far settle: Some(true) warn, Some(false) none, None: more sites
/// could change it. `left`: sites not yet measured (each may be seen and uncut, or not).
fn verdict(r: &surface_finish::Rest, left: usize) -> Option<bool> {
    // (the most and least share the rest of the sites can bring it to)
    let (seen_hi, uncut_hi) = (r.seen + left, r.uncut + left);
    if r.seen >= MIN_SEEN && r.uncut as f64 / seen_hi as f64 > SHARE {
        return Some(true);
    }
    // (never enough seen, or never over the share)
    if seen_hi < MIN_SEEN || uncut_hi as f64 / seen_hi as f64 <= SHARE {
        return Some(false);
    }
    None
}

/// [`check`] with its sampling given.
pub fn found(job: &Job, tps: &[Toolpath], mesh: Option<&Mesh>, cfg: &Cfg) -> Vec<Found> {
    found_in(job, tps, mesh, cfg, &mut None)
}

/// The part's face regions at 30 degrees, which the picks name (see [`crate::face_mask`]).
pub(crate) type Regions = (Vec<crate::geometry::FaceRegion>, Vec<usize>);

/// [`found`], the part's face regions kept in `regions` (the first op needing them makes them).
fn found_in(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    cfg: &Cfg,
    regions: &mut Option<std::sync::Arc<Regions>>,
) -> Vec<Found> {
    let todo = todo(job);
    if todo.is_empty() {
        return Vec::new();
    }
    crate::phase("rest material check");
    let revolved;
    let part = match (mesh, &job.part.profile) {
        (Some(m), _) => m,
        (None, Some(p)) => {
            revolved = Mesh::revolve(p, crate::PROFILE_SEGMENTS);
            &revolved
        }
        (None, None) => return Vec::new(),
    };
    let Ok(scene) = Scene::of_job(job, tps) else {
        return Vec::new();
    };
    let sign = surface_finish::winding(part);
    let near = surface_finish::near_of(part);
    let mut out = Vec::new();
    for (p, id, op) in todo {
        let Some(faces) = checked(op) else {
            continue;
        };
        // (an operation that cut nothing has its own warning)
        if !scene.pieces.iter().any(|pc| pc.op as u32 == id + 1) {
            continue;
        }
        if regions.is_none()
            && faces
                .iter()
                .any(|f| crate::surface::painted(f, 0).is_none())
        {
            *regions = Some(std::sync::Arc::new(crate::geometry::face_regions(
                part, 30.0,
            )));
        }
        let Ok(on) = crate::face_mask_with(part, faces, regions.as_deref()) else {
            continue;
        };
        let area = surface_finish::area_of(part, Some(&on));
        if area <= 0.0 {
            continue;
        }
        let spacing = (area / cfg.sites as f64).sqrt().max(0.5);
        let sites = surface_finish::sites(part, Some(&on), spacing, sign);
        // (the sites in a fixed scattered order, measured in batches until the verdict is settled)
        let n = sites.len();
        let step = [7919usize, 7907, 7901, 7883]
            .into_iter()
            .find(|q| !n.is_multiple_of(*q))
            .unwrap_or(1);
        let order: Vec<([f64; 3], [f64; 3])> = (0..n).map(|k| sites[(k * step) % n]).collect();
        let mut r = surface_finish::Rest::default();
        let mut done = 0;
        let mut said = None;
        while done < n {
            let to = (done + BATCH).min(n);
            let b = surface_finish::measure_rest(
                &scene,
                &near,
                u32::MAX,
                sign,
                &order[done..to],
                &cfg.opts,
                cfg.lines,
            );
            r = r.plus(&b);
            done = to;
            said = verdict(&r, n - done);
            if said.is_some() {
                break;
            }
        }
        if said == Some(true) {
            out.push(Found {
                index: p,
                program: job
                    .programs
                    .get(p)
                    .map(|t| t.name.clone())
                    .unwrap_or_default(),
                op: id,
                kind: crate::op_name(op),
                seen: r.seen,
                share: r.share(),
                up_to: r.up_to,
                deep: r.deep * 2 > r.uncut,
            });
        }
    }
    out
}

/// A move's geometry (no feed, no text): what the stock it cuts depends on.
fn hash_geometry(h: &mut impl Hasher, m: &crate::Move) {
    use crate::Move::*;
    let o = |x: &Option<f64>| x.map_or(u64::MAX, f64::to_bits);
    let mut w = [0u64; 8];
    let n = match m {
        Comment { .. } | Stop { .. } | Dwell { .. } => return,
        Rapid3 { x, y, z } => {
            w[..4].copy_from_slice(&[1, o(x), o(y), o(z)]);
            4
        }
        Line3 { x, y, z, axis, .. } => {
            for (k, v) in [*x, *y, *z, axis[0], axis[1], axis[2]].iter().enumerate() {
                w[k] = v.to_bits();
            }
            w[6] = 2;
            7
        }
        Pose { tip, axis, .. } => {
            for (k, v) in tip.iter().chain(axis).enumerate() {
                w[k] = v.to_bits();
            }
            w[6] = 3;
            7
        }
        YOffset { y, ball_r } => {
            w[..3].copy_from_slice(&[4, y.to_bits(), ball_r.to_bits()]);
            3
        }
        Operation {
            id, on_stock_from, ..
        } => {
            w[..3].copy_from_slice(&[5, *id as u64, on_stock_from.map_or(u64::MAX, |v| v as u64)]);
            3
        }
        ToolChange { tool, .. } => {
            w[..2].copy_from_slice(&[6, *tool as u64]);
            2
        }
        Rapid { x, r, a } => {
            w[..4].copy_from_slice(&[7, o(x), o(r), o(a)]);
            4
        }
        Plunge { r, .. } => {
            w[..2].copy_from_slice(&[8, r.to_bits()]);
            2
        }
        Cut { x, r, a, .. } => {
            w[..4].copy_from_slice(&[9, x.to_bits(), r.to_bits(), a.to_bits()]);
            4
        }
    };
    for v in &w[..n] {
        h.write_u64(*v);
    }
}

/// What the answer depends on: the job but its programs (stock, tools, part, ...), the part's
/// triangles, the checked operations' picks and leaves, and the geometry of the toolpaths (no
/// feeds, names or titles: an edit of those hits). A move's cycle, arcs and verbatim lines are
/// not in it: the exact stock cuts only the feed moves' positions, which are.
pub fn key(job: &Job, tps: &[Toolpath], mesh: Option<&Mesh>) -> u64 {
    key_with(job, tps, part_key(job, mesh))
}

/// [`key`] with the part's hash ([`part_key`]) given: the mesh is hashed once for both. (The
/// job's stock, profile, tabs and carried stock are in `job_base`.)
fn key_with(job: &Job, tps: &[Toolpath], part: u64) -> u64 {
    let mut h = job_base(job);
    part.hash(&mut h);
    for (p, id, op) in todo(job) {
        (p, id, crate::op_name(op), checked(op)).hash(&mut h);
        if let Operation::RotaryFinish(o) | Operation::RotaryParallel(o) = op {
            (o.leave_axial.to_bits(), o.leave_radial.to_bits()).hash(&mut h);
        }
    }
    for tp in tps {
        tp.moves.len().hash(&mut h);
        for m in &tp.moves {
            hash_geometry(&mut h, m);
        }
    }
    h.finish()
}

/// What the part is, for the face regions kept: its triangles (or its profile), nothing else.
fn part_key(job: &Job, mesh: Option<&Mesh>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match mesh {
        Some(m) => {
            for t in &m.triangles {
                for v in t.iter().flatten() {
                    h.write_u64(v.to_bits());
                }
            }
            m.faces.hash(&mut h);
        }
        None => serde_json::to_string(&job.part.profile)
            .unwrap_or_default()
            .hash(&mut h),
    }
    h.finish()
}

/// One warning, for the program at `index` in the job (named as the job names it now).
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub index: usize,
    pub program: String,
    pub text: String,
}

/// What a lookup knows: the key (None: no operation is checked), and the warnings kept for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Lookup {
    pub key: Option<u64>,
    pub said: Option<Vec<Said>>,
}

fn named(job: &Job, kept: &[(usize, String)]) -> Vec<Said> {
    kept.iter()
        .map(|(i, text)| Said {
            index: *i,
            program: job
                .programs
                .get(*i)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            text: text.clone(),
        })
        .collect()
}

/// The warnings `cache` keeps for this job and toolpaths in `slot` (a setup's id): `said` None on
/// a miss, Some(empty) where nothing is checked. The programs are named as the job names them
/// now (an output renamed keeps its warning).
pub fn cached(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    cache: &CheckCache,
    slot: &str,
) -> Lookup {
    lookup(job, tps, part_key(job, mesh), cache, slot)
}

fn lookup(job: &Job, tps: &[Toolpath], part: u64, cache: &CheckCache, slot: &str) -> Lookup {
    if todo(job).is_empty() {
        return Lookup {
            key: None,
            said: Some(Vec::new()),
        };
    }
    let k = key_with(job, tps, part);
    Lookup {
        key: Some(k),
        said: cache
            .rest
            .iter()
            .find(|(s, key, _)| s == slot && *key == k)
            .map(|(_, _, kept)| named(job, kept)),
    }
}

/// [`cached`], or the check run and kept in `cache` (the last few setups' answers).
pub fn check_cached(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    cache: &mut CheckCache,
    slot: &str,
) -> Lookup {
    check_cached_was(job, tps, mesh, cache, slot).0
}

/// [`check_cached`], and whether the answer was kept already.
pub fn check_cached_was(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    cache: &mut CheckCache,
    slot: &str,
) -> (Lookup, bool) {
    // (the part hashed once: for the key, and for the face regions kept for the next run)
    let pk = part_key(job, mesh);
    let l = lookup(job, tps, pk, cache, slot);
    let Some(k) = l.key else { return (l, true) };
    if l.said.is_some() {
        return (l, true);
    }
    let mut regions = cache
        .regions
        .as_ref()
        .filter(|(key, _)| *key == pk)
        .map(|(_, r)| r.clone());
    let kept: Vec<(usize, String)> = found_in(job, tps, mesh, &Cfg::default(), &mut regions)
        .iter()
        .map(|f| (f.index, f.said()))
        .collect();
    cache.regions = regions.map(|r| (pk, r));
    cache.rest.retain(|(s, _, _)| s != slot);
    let said = named(job, &kept);
    cache.rest.push((slot.to_string(), k, kept));
    // (the last few setups)
    if cache.rest.len() > 8 {
        cache.rest.remove(0);
    }
    (
        Lookup {
            key: Some(k),
            said: Some(said),
        },
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_finish::Rest;

    fn r(seen: usize, uncut: usize) -> Rest {
        Rest {
            seen,
            uncut,
            ..Rest::default()
        }
    }

    #[test]
    fn min_seen_and_early_stops() {
        // (too few seen, ever: none)
        assert_eq!(verdict(&r(29, 29), 0), Some(false));
        assert_eq!(verdict(&r(30, 30), 0), Some(true));
        // (settled early: over the share whatever is left, or never over it)
        assert_eq!(verdict(&r(40, 40), 160), Some(true));
        assert_eq!(verdict(&r(190, 0), 10), Some(false));
        // (could still go either way)
        assert_eq!(verdict(&r(40, 0), 160), None);
        assert_eq!(verdict(&r(40, 4), 160), None);
        // (exactly the share is not over it)
        assert_eq!(verdict(&r(100, 10), 0), Some(false));
        assert_eq!(verdict(&r(100, 11), 0), Some(true));
    }
}
