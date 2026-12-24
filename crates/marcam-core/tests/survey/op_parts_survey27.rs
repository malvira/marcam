//! (survey item 27: links that stay down) on the op test part `op_block`: its facing, the
//! flat-floor pocket, the engraving, the V-carve and the cut-out with tabs, each planned alone
//! with `link = "stay_down"` and as before (`retract`). Each plans clean and is never slower;
//! together they spend less time in the air (Z travelled up in rapids), and the block comes out
//! the same (all five planned together and simulated). (The pocket is cleared adaptive, whose
//! links are its own: the same either way.)

use crate::op_parts;

use marcam::Move;
use serde_json::{json, Value};

const OPS: [&str; 5] = ["op1", "op3", "op15", "op16", "op17"];

/// Z travelled up in rapids (mm).
fn up(tps: &[marcam::Toolpath]) -> f64 {
    let (mut up, mut z) = (0.0, None::<f64>);
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        match *m {
            Move::Rapid3 { z: Some(q), .. } => {
                if let Some(p) = z {
                    up += (q - p).max(0.0);
                }
                z = Some(q);
            }
            Move::Line3 { z: q, .. } => z = Some(q),
            _ => {}
        }
    }
    up
}

/// The block the setup [`op_parts::only`] chose leaves (0.1 mm cells): its volume (mm3).
fn volume(p: &Value, tps: &[marcam::Toolpath]) -> f64 {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|s| meshes(s)).unwrap();
    let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap();
    let res = marcam::simulate_block_job(job, tps, mesh.as_ref(), 0.1, 0.02).unwrap();
    let hm = &res.stock;
    hm.z.iter()
        .map(|z| (z - hm.bottom) * hm.cell * hm.cell)
        .sum()
}

fn linked(p: &Value, id: &str, link: &str) -> Value {
    let mut o = op_parts::op(p, "setup1", id);
    o["id"] = json!(format!("{id}_{link}"));
    o["link"] = json!(link);
    o
}

#[test]
fn op_block_links_stay_down() {
    let p = op_parts::project("op_block");
    let (mut t, mut u) = ([0.0; 2], [0.0; 2]);
    for id in OPS {
        let mut row = Vec::new();
        for (k, link) in ["retract", "stay_down"].iter().enumerate() {
            let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[linked(&p, id, link)]));
            op_parts::assert_clean(&r, &format!("{id} {link}"), 0.01);
            t[k] += r.secs;
            u[k] += up(&r.tps);
            row.push((r.secs, up(&r.tps), r.lines));
        }
        eprintln!(
            "{id}: retract {:?}, stay_down {:?} (s, up mm, lines)",
            row[0], row[1]
        );
        assert!(row[1].0 <= row[0].0 + 0.5, "{id} slower: {row:?}");
    }
    eprintln!(
        "the five: {:.0} s -> {:.0} s, up {:.0} -> {:.0} mm",
        t[0], t[1], u[0], u[1]
    );
    assert!(t[1] < t[0] && u[1] < 0.7 * u[0], "{t:?} {u:?}");
    // (719 mm up on 12-12; 521 on 12-14, main's rest-aware facing and V-carve taking rapids
    // away with and without (1313 to 972 retracting): a change of more than a fifth is looked at)
    assert!((417.0..625.0).contains(&u[1]), "{u:?}");
    let mut v = Vec::new();
    for link in ["retract", "stay_down"] {
        let all: Vec<Value> = OPS.iter().map(|id| linked(&p, id, link)).collect();
        let q = op_parts::only(&p, "setup1", &[], &all);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, link, 0.01);
        v.push(volume(&q, &r.tps));
    }
    eprintln!("the block left: {:.0} mm3 -> {:.0} mm3", v[0], v[1]);
    assert!((v[1] - v[0]).abs() < 1e-3 * v[0], "{v:?}");
}
