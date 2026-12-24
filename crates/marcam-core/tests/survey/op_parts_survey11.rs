//! (survey item 11: material left, face by face, `left3d::coverage`) on the op test part
//! `op_turned`: the report after its roughing (op1) alone and after the roughing and its rotary
//! finish (op2). A check only: it names each face's stock left, gouge and reach; the G-code is
//! the setup's as planned. After the roughing every face it reaches has its 0.15 mm left; the
//! finish leaves less on them; no face gouged; the faces left over 0.05 mm come back as one
//! rest pick.

use crate::op_parts;

/// The setup's job, as [`op_parts::run`] makes it.
fn job(p: &serde_json::Value) -> marcam::Job {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    jobs.into_iter().find(|(n, _)| n == "setup1").unwrap().1
}

fn share(c: &marcam::left3d::Coverage) -> f64 {
    let total: usize = c.faces.iter().map(|f| f.points).sum();
    let left: f64 = c.faces.iter().map(|f| f.over * f.points as f64).sum();
    left / total.max(1) as f64
}

#[test]
fn op_turned_coverage_face_by_face() {
    let p = op_parts::project("op_turned");
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_turned.stl")).unwrap();
    let mut out = Vec::new();
    for ids in [&["op1"][..], &["op1", "op2"][..]] {
        let q = op_parts::only(&p, "setup1", ids, &[]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, &format!("{ids:?}"), 0.01);
        let j = job(&q);
        let t = std::time::Instant::now();
        let c = marcam::left3d::coverage(&j, &r.tps, &mesh, &[], 0.1, 1.0, 0.3).unwrap();
        for f in &c.faces {
            eprintln!(
                "  {} {} worst {:.3} over {:.1}% gouge {:.3} lean {:.0} none {:.1}%",
                &f.id[..f.id.len().min(12)],
                f.points,
                f.worst,
                100.0 * f.over,
                f.gouge,
                f.lean_deg,
                100.0 * f.unreachable
            );
        }
        eprintln!(
            "{ids:?}: {} faces, {:.1}% of the points over 0.05 mm, rest pick {}, {} lines; {:.1} s",
            c.faces.len(),
            100.0 * share(&c),
            c.rest.is_some(),
            r.lines,
            t.elapsed().as_secs_f64()
        );
        out.push(c);
    }
    let (rough, fin) = (&out[0], &out[1]);
    // (12-12: 7 faces either way; 90.0% of the points over 0.05 mm after the roughing, 12.4%
    // after the finish, the two long diameters 98% to 0%; the faces left over: the shoulders and
    // ends square to X, which a ball over the axis does not reach)
    assert_eq!(rough.faces.len(), fin.faces.len());
    assert!(rough.faces.len() >= 5, "{} faces", rough.faces.len());
    assert!(
        rough.faces.iter().chain(&fin.faces).all(|f| f.gouge == 0.0),
        "a gouge"
    );
    for f in &fin.faces {
        let r = rough
            .faces
            .iter()
            .find(|g| g.id == f.id)
            .expect("the same faces");
        assert!(
            f.over <= r.over + 0.01,
            "{}: {} after {}",
            f.id,
            f.over,
            r.over
        );
    }
    assert!(
        fin.faces
            .iter()
            .filter(|f| f.over == 0.0 && f.points > 1000)
            .count()
            >= 2,
        "the diameters finished"
    );
    assert!(rough.rest.is_some() && fin.rest.is_some());
    let (a, b) = (share(rough), share(fin));
    assert!(b < 0.3 * a, "{b} after {a}");
    assert!((0.80..0.99).contains(&a), "{a}");
    assert!((0.099..0.149).contains(&b), "{b}");
}
