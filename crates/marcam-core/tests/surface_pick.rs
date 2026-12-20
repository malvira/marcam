//! A finishing limited to painted triangles (Mar: the faces merge on smooth blades): kept in the
//! project as one face id, read back, only they are finished, and said when the part is another.

use marcam::project::Project;
use marcam::surface::{painted_id, Surface};
use marcam::{Mesh, Move};
use serde_json::json;

fn hub() -> Mesh {
    Mesh::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/finned_hub.stl"
    )))
    .unwrap()
}

/// A project with the hub and one rotary finishing limited to `ids`.
fn project(ids: &[String]) -> String {
    let mut op = json!({"id": "op1", "type": "rotary_parallel", "tool": 1, "pattern": "line",
        "x_range": [-30.0, 0.0], "a_range": [0.0, 360.0], "stepover_mm": 0.8, "sample_mm": 0.25,
        "sample_deg": 2.0, "feed": 375.0, "plunge_feed": 60.0});
    if !ids.is_empty() {
        op["geometry"] = json!([{"kind": "faces", "model": "part", "ids": ids}]);
    }
    let hi = hub().bounds().unwrap().1;
    json!({"schema_version": "0.2", "name": "t",
        "models": [{"id": "part", "name": "hub", "kind": "mesh", "file": "finned_hub.stl", "axis": "x", "translate": [-hi[0], 0.0, 0.0]}],
        "tools": [{"number": 1, "description": "2 ball", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
        "setups": [{"id": "setup1", "name": "s", "machine": "makera-z1-4axis", "kind": "rotary", "clearance": 3.0,
            "part": ["part"], "spindle_rpm": 12000, "stock": {"shape": "cylinder", "radius": 13.0, "length": 60.0},
            "operations": [op], "outputs": [{"name": "o", "title": "o", "operations": ["op1"]}]}]})
    .to_string()
}

/// The finishing's cuts: where the tip is (x, r, a).
fn cuts(ids: &[String]) -> Result<Vec<[f64; 3]>, String> {
    let (p, _) = Project::from_json_any(&project(ids)).map_err(|e| e.to_string())?;
    // (as the project writes it: the same)
    let text = serde_json::to_string(&p).unwrap();
    let (p, _) = Project::from_json_any(&text).map_err(|e| e.to_string())?;
    let placed = {
        let hi = hub().bounds().unwrap().1;
        Mesh {
            triangles: hub()
                .triangles
                .iter()
                .map(|t| t.map(|q| [q[0] - hi[0], q[1], q[2]]))
                .collect(),
            faces: Vec::new(),
        }
    };
    let job = p.setup_job_with(&p.setups[0], &[], &|_| Some(placed.clone()))?;
    let tps = marcam::plan_with_mesh(&job, Some(&placed)).map_err(|e| e.to_string())?;
    Ok(tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Cut { x, r, a, .. } => Some([*x, *r, *a]),
            _ => None,
        })
        .collect())
}

#[test]
fn only_what_is_painted_is_finished() {
    let m = hub();
    let s = Surface::of(&m);
    let whole = cuts(&[]).unwrap();
    // one patch, the largest
    let (of, n) = s.patches(&m, 15.0, 45.0);
    assert!(n > 8, "{n} patches");
    let mut size = vec![0usize; n];
    for &k in &of {
        size[k as usize] += 1;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(size[k]));
    let of_patch = |k: usize| -> Vec<bool> { of.iter().map(|&q| q as usize == k).collect() };
    // (a face square to the bar's end, or under another, no tool over the axis reaches: none)
    let each: Vec<(usize, usize)> = order
        .iter()
        .take(12)
        .map(|&k| (k, cuts(&[painted_id(&of_patch(k))]).unwrap().len()))
        .filter(|q| q.1 > 0)
        .collect();
    eprintln!("{n} patches, whole {}, {each:?}", whole.len());
    assert!(each.len() >= 4, "{each:?}");
    assert!(each.iter().all(|q| q.1 < whole.len()));
    let (big, some) = each[0];
    // all of it painted: as the whole part is
    let all = cuts(&[painted_id(&vec![true; m.triangles.len()])]).unwrap();
    assert!(
        all.len() as f64 > 0.9 * whole.len() as f64,
        "{} {}",
        all.len(),
        whole.len()
    );
    // two patches: both
    let second = each[1].0;
    let two: Vec<bool> = of
        .iter()
        .map(|&q| q as usize == big || q as usize == second)
        .collect();
    let both = cuts(&[painted_id(&two)]).unwrap();
    assert!(both.len() > some, "{} {some}", both.len());
}

#[test]
fn another_part_and_nonsense_are_said() {
    let e = cuts(&[painted_id(&[true, false, true])]).unwrap_err();
    assert!(e.contains("paint it again"), "{e}");
    let n = hub().triangles.len();
    let e = cuts(&[format!("tri:{n}:%%")]).unwrap_err();
    assert!(e.contains("painted surface"), "{e}");
}
