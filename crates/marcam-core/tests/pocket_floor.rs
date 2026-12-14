//! Pockets whose floor is not flat, picked by their rim: recognised (the outline is the walls',
//! not a flat patch's), and cleared level by level down to the part's floor without cutting
//! it. The parts are made here: a 60 mm block, 12 thick, its top at Z0, with one pocket in the
//! middle.

use marcam::dropcutter::Cutter;
use marcam::pickables::{apply, pickables, ApplyContext, Frame, Pickable};
use marcam::sim3::Heightmap3;
use marcam::strategy::three_axis::DropCutter3;
use marcam::{cutter_for, limits_for, plan_with_mesh, post, verify_gcode, Job, Mesh};
use serde_json::{json, Value};

const N: usize = 96;
const D: f64 = 3.175;
const R: f64 = D / 2.0;

type Ring = Vec<[f64; 3]>;

/// A rounded square: how far inside it a point is (negative: outside).
fn in_square(p: [f64; 2], half: f64, corner: f64) -> f64 {
    let q = [p[0].abs() - (half - corner), p[1].abs() - (half - corner)];
    let out = q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0);
    corner - out
}

/// The points `inset` mm inside the rounded square, at N equal angles.
fn square(half: f64, corner: f64, inset: f64) -> Vec<[f64; 2]> {
    (0..N)
        .map(|k| {
            let t = k as f64 * std::f64::consts::TAU / N as f64;
            let (mut lo, mut hi) = (0.0, 2.0 * half);
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                if in_square([m * t.cos(), m * t.sin()], half, corner) > inset {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            [lo * t.cos(), lo * t.sin()]
        })
        .collect()
}

fn circle(r: f64) -> Vec<[f64; 2]> {
    (0..N)
        .map(|k| {
            let t = k as f64 * std::f64::consts::TAU / N as f64;
            [r * t.cos(), r * t.sin()]
        })
        .collect()
}

fn at(p: &[[f64; 2]], z: impl Fn([f64; 2]) -> f64) -> Ring {
    p.iter().map(|&q| [q[0], q[1], z(q)]).collect()
}

/// The block with the pocket its rings go down: the first at the rim, each joined to the next
/// as the face `faces` numbers, the last closed by a fan (its face the last number).
fn part(rings: &[Ring], faces: &[u32]) -> Mesh {
    assert_eq!(faces.len(), rings.len());
    let mut m = Mesh {
        triangles: vec![],
        faces: vec![],
    };
    let mut tri = |t: [[f64; 3]; 3], f: u32| {
        m.triangles.push(t);
        m.faces.push(f);
    };
    // the block's outline at the same angles (its corners among them)
    let edge = |z: f64| -> Ring {
        (0..N)
            .map(|k| {
                let t = k as f64 * std::f64::consts::TAU / N as f64;
                let s = 30.0 / t.cos().abs().max(t.sin().abs());
                [s * t.cos(), s * t.sin(), z]
            })
            .collect()
    };
    let mut band = |a: &Ring, b: &Ring, f: &dyn Fn(usize) -> u32| {
        for k in 0..N {
            let l = (k + 1) % N;
            tri([a[k], a[l], b[l]], f(k));
            tri([a[k], b[l], b[k]], f(k));
        }
    };
    let (top, foot) = (edge(0.0), edge(-12.0));
    // (the four sides are faces of their own)
    let side = |k: usize| 2 + (((k + N / 8) / (N / 4)) % 4) as u32;
    band(&foot, &top, &side);
    band(&top, &rings[0], &|_| 1);
    for (k, w) in rings.windows(2).enumerate() {
        band(&w[0], &w[1], &|_| faces[k]);
    }
    let last = rings.last().unwrap();
    let mid = |r: &Ring, z: f64| [0.0, 0.0, z / r.len() as f64];
    let c = mid(last, last.iter().map(|p| p[2]).sum());
    for k in 0..N {
        let l = (k + 1) % N;
        tri([last[k], last[l], c], *faces.last().unwrap());
        tri([foot[l], foot[k], [0.0, 0.0, -12.0]], 0);
    }
    m.triangles.retain(|t| t[0] != t[1]);
    m
}

/// The same as an STL has it: no faces, one region where it is smooth.
fn stl(m: &Mesh) -> Mesh {
    Mesh {
        triangles: m.triangles.clone(),
        faces: vec![],
    }
}

/// A 24 mm square pocket 6 deep, corners of 5, its floor filleted 3 all round.
fn filleted() -> Mesh {
    let mut rings = vec![at(&square(12.0, 5.0, 0.0), |_| 0.0)];
    let mut faces = vec![10];
    for k in 0..=24 {
        let a = (k as f64 * 3.75).to_radians();
        let (s, z) = (3.0 * (1.0 - a.cos()), -6.0 + 3.0 * (1.0 - a.sin()));
        rings.push(at(&square(12.0, 5.0, s), |_| z));
        faces.push(11);
    }
    faces.pop();
    faces.push(12);
    part(&rings, &faces)
}

/// A round pocket 30 mm across, 6 deep at its wall, its floor a dome 3 mm high.
fn domed() -> Mesh {
    let z = |r: f64| -6.0 + 3.0 * (1.0 - (r / 15.0).powi(2));
    let mut rings = vec![at(&circle(15.0), |_| 0.0)];
    let mut faces = vec![10];
    for k in 0..=40 {
        let r = 15.0 - 0.37 * k as f64;
        rings.push(at(&circle(r), |_| z(r)));
        faces.push(11);
    }
    faces.pop();
    faces.push(11);
    part(&rings, &faces)
}

/// A bowl: 30 mm across, 5 deep, no wall, no flat.
fn bowl() -> Mesh {
    let z = |r: f64| -5.0 * (1.0 - (r / 15.0).powi(2));
    let rings: Vec<Ring> = (0..=40)
        .map(|k| {
            let r = 15.0 - 0.37 * k as f64;
            at(&circle(r), |_| z(r))
        })
        .collect();
    part(&rings, &vec![11; rings.len()])
}

/// A 24 mm square pocket whose floor falls from -2 to -6 along X.
fn sloped() -> Mesh {
    let o = square(12.0, 5.0, 0.0);
    let rings = vec![at(&o, |_| 0.0), at(&o, |p| -4.0 - p[0] / 6.0)];
    part(&rings, &[10, 11])
}

/// The filleted pocket with a boss 6 mm across in the middle, up to `top`.
fn with_island(top: f64) -> Mesh {
    let mut rings = vec![at(&square(12.0, 5.0, 0.0), |_| 0.0)];
    let mut faces = vec![10];
    for k in 0..=24 {
        let a = (k as f64 * 3.75).to_radians();
        let (s, z) = (3.0 * (1.0 - a.cos()), -6.0 + 3.0 * (1.0 - a.sin()));
        rings.push(at(&square(12.0, 5.0, s), |_| z));
        faces.push(11);
    }
    faces.pop();
    faces.push(12);
    rings.push(at(&circle(3.0), |_| -6.0));
    faces.push(13);
    rings.push(at(&circle(3.0), |_| top));
    faces.push(14);
    part(&rings, &faces)
}

/// A flat pocket, the same size as the filleted one.
fn flat() -> Mesh {
    let o = square(12.0, 5.0, 0.0);
    part(&[at(&o, |_| 0.0), at(&o, |_| -6.0)], &[10, 11])
}

fn list(m: &Mesh) -> Vec<Pickable> {
    pickables(
        m,
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    )
}

fn pockets(m: &Mesh) -> Vec<Pickable> {
    list(m).into_iter().filter(|p| p.kind == "pocket").collect()
}

/// The one pocket found by its rim.
fn by_rim(m: &Mesh) -> Pickable {
    let mut v: Vec<Pickable> = pockets(m)
        .into_iter()
        .filter(|p| !p.data["floor_kind"].is_null())
        .collect();
    assert_eq!(
        v.len(),
        1,
        "{:?}",
        v.iter().map(|p| &p.label).collect::<Vec<_>>()
    );
    v.remove(0)
}

fn cx(op: Option<Value>) -> ApplyContext {
    ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(D),
        model: "part".into(),
        op,
    }
}

fn width(p: &Pickable) -> [f64; 2] {
    let o: Vec<[f64; 2]> = serde_json::from_value(p.data["outline"].clone()).unwrap();
    let span = |k: usize| {
        o.iter().map(|q| q[k]).fold(f64::MIN, f64::max)
            - o.iter().map(|q| q[k]).fold(f64::MAX, f64::min)
    };
    [span(0), span(1)]
}

fn job(picks: &[&Pickable], extra: Value) -> Job {
    let (params, _) = apply("pocket", picks, &cx(None)).unwrap();
    let mut op = json!({"id": "op1", "type": "pocket", "tool": 1, "step_down": 1.0, "stepover": 0.5,
                        "feed": 300.0, "plunge_feed": 60.0, "ramp": 3.0});
    for (k, v) in params.iter().chain(extra.as_object().unwrap()) {
        op[k] = v.clone();
    }
    assert!(
        marcam::ops::check(&op, None).is_empty(),
        "{:?}",
        marcam::ops::check(&op, None)
    );
    let project = json!({
        "schema_version": "0.2", "name": "floor", "models": [],
        "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": D, "flute_length": 12}],
        "setups": [{
            "id": "vise1", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-30.0, -30.0, -12.0], "max": [30.0, 30.0, 0.0]},
            "clearance": 3.0, "holding": {"kind": "vise", "tailstock": false},
            "part": [], "spindle_rpm": 12000,
            "operations": [op],
            "outputs": [{"name": "floor", "title": "floor", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// Planned, verified, simulated: nothing cut into the part, no rapid through the stock, no move
/// refused; and wherever the tool can stand in the outline, the floor reached to within the
/// step-down. Returns the block as it is left.
fn cleared(name: &str, mesh: &Mesh, pick: &Pickable, extra: Value) -> Heightmap3 {
    let leave = extra["leave_z"].as_f64().unwrap_or(0.0);
    let walls = extra["leave_xy"].as_f64().unwrap_or(0.0);
    let job = job(&[pick], extra);
    let tps = plan_with_mesh(&job, Some(mesh)).unwrap();
    let notes: Vec<&String> = tps[0]
        .notes
        .iter()
        .filter(|n| n.contains("GOUGE"))
        .collect();
    assert!(notes.is_empty(), "{name}: {notes:?}");
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(
        issues.is_empty(),
        "{name}: {:?}",
        &issues[..issues.len().min(3)]
    );
    let coll = marcam::collision_check(&job, &tps, &m.post).unwrap();
    assert_eq!(coll[0].count, 0, "{name}");

    let mut hm = Heightmap3::new(&job.stock_box.unwrap(), 0.1);
    let cutter = |n: u32| job.tool(n).and_then(|t| cutter_for(n, t.shape).ok());
    let st = marcam::sim3::simulate3(&mut hm, &tps[0], &cutter, 0.05);
    assert!(
        st.rapid_hits.is_empty(),
        "{name}: rapids through stock: {:?}",
        &st.rapid_hits[..3.min(st.rapid_hits.len())]
    );
    let dot = DropCutter3::new(mesh, Cutter::Flat { radius: 1e-4 });
    let wide = DropCutter3::new(
        mesh,
        Cutter::Flat {
            radius: R + walls + 0.1,
        },
    );
    let outline: Vec<[f64; 2]> = serde_json::from_value(pick.data["outline"].clone()).unwrap();
    let region = marcam::engrave::Region::new(&[outline], 50.0);
    let (mut worst, mut reached) = (0.0f64, 0);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let z = hm.z[j * hm.nx + i];
            let inside = region.spans(y).iter().any(|&(a, b)| x >= a && x < b);
            let s = if inside {
                region.distance([x, y], 50.0)
            } else {
                -1.0
            };
            // (not a cell a hair from a wall)
            let part = dot.z_at(x, y, -12.0);
            let flank = [[0.05, 0.0], [-0.05, 0.0], [0.0, 0.05], [0.0, -0.05]]
                .iter()
                .map(|o| (dot.z_at(x + o[0], y + o[1], -12.0) - part).abs())
                .fold(0.0, f64::max);
            if flank < 0.5 {
                worst = worst.max(part + if s > 0.0 { leave } else { 0.0 } - z);
            }
            if s > R + walls + 0.1 {
                let can = wide.z_at(x, y, -12.0) + leave;
                assert!(
                    z <= can + 1.02,
                    "{name}: left {:.2} above where the tool can stand at ({x:.2}, {y:.2}): Z{z:.2}",
                    z - can
                );
                reached += 1;
            } else if s < -0.1 || !inside {
                assert!(
                    z > -1e-9,
                    "{name}: cut outside the outline at ({x:.2}, {y:.2}): Z{z:.2}"
                );
            }
        }
    }
    assert!(reached > 5000, "{name}: {reached}");
    assert!(
        worst < 0.02,
        "{name}: cut {worst:.3} mm into the part (and its floor's leave)"
    );
    hm
}

fn z_at(hm: &Heightmap3, x: f64, y: f64) -> f64 {
    hm.at(x, y)
}

#[test]
fn a_filleted_floors_outline_is_the_walls() {
    for (name, m) in [("STEP", filleted()), ("STL", stl(&filleted()))] {
        let p = by_rim(&m);
        let w = width(&p);
        assert!(
            (w[0] - 24.0).abs() < 0.01 && (w[1] - 24.0).abs() < 0.01,
            "{name}: {w:?}"
        );
        assert_eq!(
            p.label, "Pocket 24.00 x 24.00, 6.00 deep, curved floor",
            "{name}"
        );
        assert_eq!(p.data["floor_kind"], "curved");
        assert!((p.data["top"].as_f64().unwrap()).abs() < 1e-9);
        assert!((p.data["depth"].as_f64().unwrap() - 6.0).abs() < 1e-6);
        assert_eq!(p.data["islands"].as_array().unwrap().len(), 0);
        // its faces light up: all that hangs from the rim, not the top
        if name == "STEP" {
            assert_eq!(p.faces, ["s10", "s11", "s12"]);
            assert_eq!(p.data["floor_faces"], json!(["s11", "s12"]));
        }
        // first of the pockets on its faces: what a click picks
        assert_eq!(pockets(&m)[0].id, p.id, "{name}");
        // finishing takes it too
        for ty in ["raster3d", "rough3d", "waterline", "adaptive_finish"] {
            let (v, _) = apply(ty, &[&p], &cx(None)).unwrap();
            assert_eq!(v["faces"], json!(p.faces), "{ty}");
        }
        // and the floor is still a surface to pick on its own
        assert!(list(&m).iter().any(
            |x| (x.kind == "surface" || x.kind == "flat_face") && p.faces.contains(&x.faces[0])
        ));
    }
}

#[test]
fn the_flat_patch_of_a_filleted_floor_is_still_the_pick_it_was() {
    // (a saved project has it: its id, its numbers, what it finds on a replaced model)
    let m = filleted();
    let all = pockets(&m);
    assert_eq!(all.len(), 2);
    let patch = all.iter().find(|p| p.id == "pocket:s12").unwrap();
    // (its top the fillet's, as it was)
    assert_eq!(patch.label, "Pocket 18.00 x 18.00, 3.00 deep");
    assert_eq!(
        patch.data.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["depth", "floor", "islands", "outline", "top"]
    );
    let l = list(&m);
    for p in &all {
        let hit = marcam::replace::find(&p.signature, &l).unwrap();
        assert_eq!(hit.id, p.id);
    }
    // the flat one has no floor kind, and is planned flat
    let (v, notes) = apply("pocket", &[patch], &cx(None)).unwrap();
    assert!(!v.contains_key("follow_floor"), "{v:?}");
    assert!(notes.is_empty(), "{notes:?}");
    // an operation that had followed a floor, picked again on it, does not any more
    let (v, _) = apply("pocket", &[patch], &cx(Some(json!({"follow_floor": true})))).unwrap();
    assert_eq!(v["follow_floor"], false);
}

#[test]
fn a_filleted_floor_is_cleared_out_to_its_fillet() {
    for (name, m) in [("STEP", filleted()), ("STL", stl(&filleted()))] {
        let p = by_rim(&m);
        for adaptive in [false, true] {
            let name = format!("{name}, adaptive {adaptive}");
            let stepover = if adaptive { 0.2 } else { 0.5 };
            let hm = cleared(
                &name,
                &m,
                &p,
                json!({"adaptive": adaptive, "stepover": stepover}),
            );
            // the flat of the floor to depth, up to the fillet
            assert!((z_at(&hm, 0.0, 0.0) + 6.0).abs() < 2e-3, "{name}");
            assert!((z_at(&hm, 8.5, 0.0) + 6.0).abs() < 2e-3, "{name}");
            // over the fillet: within a step-down of it, where a flat patch's pocket left it
            let z = z_at(&hm, 10.5, 0.0);
            assert!(z < -3.5, "{name}: Z{z:.2} over the fillet");
            // the wall, above the fillet
            assert!(
                z_at(&hm, 11.8, 0.0) < -2.9,
                "{name}: {}",
                z_at(&hm, 11.8, 0.0)
            );
            // and stock left on the floor is left
            let hm = cleared(
                &name,
                &m,
                &p,
                json!({"adaptive": adaptive, "stepover": stepover, "leave_z": 0.3}),
            );
            assert!((z_at(&hm, 0.0, 0.0) + 5.7).abs() < 2e-3, "{name}");
        }
        // stock left on the walls
        let hm = cleared(name, &m, &p, json!({"leave_xy": 0.25}));
        assert!(z_at(&hm, 11.85, 0.0) > -1e-9 && z_at(&hm, 11.65, 0.0) < -1.0);
    }
}

#[test]
fn a_dome_a_bowl_and_a_slope_are_pockets_with_no_flat_floor() {
    for (name, m, kind, size, depth) in [
        ("dome", domed(), "curved", 30.0, 6.0),
        ("bowl", bowl(), "curved", 30.0, 5.0),
        ("slope", sloped(), "sloped", 24.0, 6.0),
    ] {
        for (from, m) in [("STEP", m.clone()), ("STL", stl(&m))] {
            let name = format!("{name} ({from})");
            let p = by_rim(&m);
            assert_eq!(pockets(&m).len(), 1, "{name}");
            assert_eq!(p.data["floor_kind"], kind, "{name}");
            assert!(
                (width(&p)[0] - size).abs() < 0.01,
                "{name}: {:?}",
                width(&p)
            );
            assert!(
                (p.data["depth"].as_f64().unwrap() - depth).abs() < 0.01,
                "{name}: {}",
                p.label
            );
            let (v, notes) = apply("pocket", &[&p], &cx(None)).unwrap();
            assert_eq!(v["follow_floor"], true, "{name}");
            assert!(
                notes.iter().any(|n| n.contains("Adaptive finish")),
                "{name}: {notes:?}"
            );
            cleared(&name, &m, &p, json!({}));
            cleared(&name, &m, &p, json!({"adaptive": true, "stepover": 0.2}));
        }
    }
    // the dome: cut round its foot, nothing off its top
    let m = domed();
    let hm = cleared("dome", &m, &by_rim(&m), json!({"step_down": 0.5}));
    assert!(z_at(&hm, 0.0, 0.0) > -3.0 - 1e-3 && z_at(&hm, 0.0, 0.0) < -2.45);
    assert!(z_at(&hm, 14.5, 0.0) < -4.49, "{}", z_at(&hm, 14.5, 0.0));
}

#[test]
fn an_island_is_gone_round_and_a_low_one_over() {
    // up to the rim: an island at every level
    for (from, m) in [("STEP", with_island(0.0)), ("STL", stl(&with_island(0.0)))] {
        let p = by_rim(&m);
        assert_eq!(
            p.label, "Pocket 24.00 x 24.00, 6.00 deep, 1 island, curved floor",
            "{from}"
        );
        let (v, _) = apply("pocket", &[&p], &cx(None)).unwrap();
        assert_eq!(v["paths"].as_array().unwrap().len(), 2, "{from}");
        for adaptive in [false, true] {
            let hm = cleared(from, &m, &p, json!({"adaptive": adaptive, "stepover": 0.3}));
            assert_eq!(z_at(&hm, 0.0, 0.0), 0.0, "{from}");
            assert!((z_at(&hm, 4.0, 0.0) + 6.0).abs() < 2e-3, "{from}");
        }
    }
    // lower: cleared over too, to its top
    let m = with_island(-2.3);
    let p = by_rim(&m);
    assert_eq!(p.data["island_tops"], json!([-2.3]));
    let (v, _) = apply("pocket", &[&p], &cx(None)).unwrap();
    assert_eq!(v["paths"].as_array().unwrap().len(), 1);
    let hm = cleared("low island", &m, &p, json!({}));
    assert!(
        (z_at(&hm, 0.0, 0.0) + 2.3).abs() < 2e-3,
        "{}",
        z_at(&hm, 0.0, 0.0)
    );
}

#[test]
fn a_flat_pocket_is_what_it_was() {
    for (from, m) in [("STEP", flat()), ("STL", stl(&flat()))] {
        let all = pockets(&m);
        assert_eq!(
            all.len(),
            1,
            "{from}: {:?}",
            all.iter().map(|p| &p.label).collect::<Vec<_>>()
        );
        assert!(all[0].id.starts_with("pocket:"), "{from}");
        assert!(all[0].data["floor_kind"].is_null());
        let (v, notes) = apply("pocket", &[&all[0]], &cx(None)).unwrap();
        assert!(!v.contains_key("follow_floor") && notes.is_empty());
        // the same toolpath, the part known or not
        let job = job(&[&all[0]], json!({}));
        let a = plan_with_mesh(&job, Some(&m)).unwrap();
        let b = plan_with_mesh(&job, None).unwrap();
        assert_eq!(a[0].moves, b[0].moves);
    }
    // the bracket's holes, pocket and island: no new pick
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bracket = Mesh::load(&root.join("tests/fixtures/picking/bracket.stl")).unwrap();
    assert!(pockets(&bracket)
        .iter()
        .all(|p| p.data["floor_kind"].is_null()));
}

#[test]
fn several_picked_each_to_its_own_floor() {
    // (one operation, a flat pocket and one with a floor of its own: the regions)
    let m = filleted();
    let p = by_rim(&m);
    let all = pockets(&m);
    let patch = all.iter().find(|x| x.id != p.id).unwrap();
    let (v, notes) = apply("pocket", &[patch, &p], &cx(None)).unwrap();
    let r = v["regions"].as_array().unwrap();
    assert_eq!(r.len(), 2);
    assert!(r[0].get("follow_floor").is_none());
    assert_eq!(r[1]["follow_floor"], true);
    assert!(notes.iter().any(|n| n.contains("finish")), "{notes:?}");
    let job = job(&[patch, &p], json!({}));
    let tps = plan_with_mesh(&job, Some(&m)).unwrap();
    assert!(
        !tps[0].notes.iter().any(|n| n.contains("GOUGE")),
        "{:?}",
        tps[0].notes
    );
}

#[test]
fn what_the_tool_cannot_enter_and_a_part_not_known_are_said() {
    let m = filleted();
    let p = by_rim(&m);
    let (v, _) = apply("pocket", &[&p], &cx(None)).unwrap();
    let mut j = job(&[&p], json!({}));
    let e = plan_with_mesh(&j, None).unwrap_err().to_string();
    assert!(e.contains("mesh"), "{e}");
    let marcam::job::ToolShape::Flat { diameter } = &mut j.tools[0].shape else {
        panic!()
    };
    *diameter = 25.0;
    let e = plan_with_mesh(&j, Some(&m)).unwrap_err().to_string();
    assert!(e.contains("nowhere wide enough"), "{e}");
    // saved and read again as it was
    let r: marcam::job::Region =
        serde_json::from_value(json!({"paths": v["paths"], "depth": 6.0, "follow_floor": true}))
            .unwrap();
    assert!(r.follow_floor);
    assert!(serde_json::to_value(&r).unwrap()["follow_floor"] == true);
}

/// A 24 mm pocket 6 deep, filleted 3 below and its rim rounded 2 (an STL's one smooth face, the
/// top with it).
fn rounded_rim() -> Mesh {
    let mut rings = vec![at(&square(14.0, 7.0, 0.0), |_| 0.0)];
    for k in 1..=24 {
        let a = (k as f64 * 3.75).to_radians();
        rings.push(at(&square(14.0, 7.0, 2.0 * a.sin()), |_| {
            -2.0 + 2.0 * a.cos()
        }));
    }
    for k in 0..=24 {
        let a = (k as f64 * 3.75).to_radians();
        let (s, z) = (2.0 + 3.0 * (1.0 - a.cos()), -6.0 + 3.0 * (1.0 - a.sin()));
        rings.push(at(&square(14.0, 7.0, s), |_| z));
    }
    let n = rings.len() as u32;
    part(&rings, &(0..n).map(|k| 10 + k).collect::<Vec<_>>())
}

#[test]
fn a_rounded_rim_lights_the_pocket_not_the_top() {
    let m = stl(&rounded_rim());
    let p = by_rim(&m);
    assert!(
        p.label.starts_with("Pocket 28.00 x 28.00, 6.00 deep"),
        "{}",
        p.label
    );
    let lit = marcam::surface::painted(p.data["lit"].as_str().unwrap(), m.triangles.len())
        .unwrap()
        .unwrap();
    let on: std::collections::HashSet<usize> = lit.into_iter().collect();
    assert!(on.len() > 1000);
    for (i, t) in m.triangles.iter().enumerate() {
        let c = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        let inside = in_square([c[0], c[1]], 14.0, 7.0) > 1e-3 && c[2] > -6.5;
        assert_eq!(on.contains(&i), inside, "triangle {i} at {c:?}");
    }
    // not in what it is found again by; and a pocket whose faces are all its own has none
    assert!(p.signature["data"].get("lit").is_none());
    assert!(by_rim(&stl(&filleted())).data.get("lit").is_none());
    cleared("rounded rim", &m, &p, json!({}));
}

#[test]
fn a_finish_on_a_rounded_rims_pocket_stays_in_it() {
    let m = stl(&rounded_rim());
    let p = by_rim(&m);
    let plan = |ty: &str, kind: &str, faces: Value| -> Vec<[f64; 3]> {
        let mut op = json!({"id": "op1", "type": ty, "tool": 1, "x_range": [-34.0, 34.0], "y_range": [-34.0, 34.0],
            "floor": -6.0, "feed": 300.0, "plunge_feed": 60.0});
        let extra = match ty {
            "adaptive_finish" => json!({}),
            "waterline" => json!({"step_down": 0.5, "sample": 0.3}),
            _ => json!({"stepover": 0.8, "sample": 0.4, "step_down": 2.0}),
        };
        for (k, v) in extra.as_object().unwrap() {
            op[k] = v.clone();
        }
        if !faces.is_null() {
            op["faces"] = faces;
        }
        let project = json!({
            "schema_version": "0.2", "name": "finish", "models": [],
            "tools": [{"number": 1, "description": "3", "kind": kind, "diameter": 3.0, "flute_length": 12}],
            "setups": [{
                "id": "vise1", "machine": "makera-carvera-4axis",
                "stock": {"shape": "box", "min": [-30.0, -30.0, -12.0], "max": [30.0, 30.0, 0.0]},
                "clearance": 3.0, "holding": {"kind": "vise", "tailstock": false},
                "part": [], "spindle_rpm": 12000,
                "operations": [op],
                "outputs": [{"name": "f", "title": "f", "operations": ["op1"]}]
            }]
        });
        let libs = marcam::profiles::builtin_libraries();
        let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
            .unwrap()
            .remove(0)
            .1;
        plan_with_mesh(&job, Some(&m)).unwrap()[0]
            .moves
            .iter()
            .filter_map(|m| match m {
                marcam::Move::Line3 { x, y, z, .. } if *z < 0.002 => Some([*x, *y, *z]),
                _ => None,
            })
            .collect()
    };
    for (ty, tool) in [
        ("raster3d", "ball"),
        ("raster3d", "flat"),
        ("adaptive_finish", "ball"),
        ("rough3d", "flat"),
        ("waterline", "ball"),
        ("waterline", "flat"),
    ] {
        let name = format!("{ty}, a {tool} tool");
        let (v, _) = apply(ty, &[&p], &cx(None)).unwrap();
        let ids = v["faces"].clone();
        assert_eq!(ids.as_array().unwrap().len(), 1, "{name}");
        assert!(ids[0].as_str().unwrap().starts_with("pick:"), "{name}");
        let all = plan(ty, tool, Value::Null);
        let mine = plan(ty, tool, ids);
        assert!(mine.len() > 50, "{name}: {}", mine.len());
        // (the tool touches the rim's edge from a little outside it at most)
        let out = |q: &[f64; 3]| in_square([q[0], q[1]], 14.0, 7.0) < -0.1;
        let past: Vec<&[f64; 3]> = mine.iter().filter(|q| out(q)).collect();
        assert!(
            past.is_empty(),
            "{name}: {} of {} past the rim: {:?}",
            past.len(),
            mine.len(),
            past[0]
        );
        if matches!(ty, "raster3d" | "adaptive_finish" | "waterline") {
            assert!(
                all.iter().any(out),
                "{name}: the whole part goes on the top"
            );
        }
        // down to the floor
        let low = mine.iter().map(|q| q[2]).fold(f64::MAX, f64::min);
        assert!(low < -5.0, "{ty}: {low}");
    }
}
