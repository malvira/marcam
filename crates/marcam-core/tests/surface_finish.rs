//! The surface finish measured on the exact stock against the analytic scallop of a ball-nose
//! raster: over a flat (3-axis, A held) and round a cylinder (the 4th axis turning between passes).

use marcam::dexel::ToolSolid;
use marcam::exact::Scene;
use marcam::surface_finish::{ball_scallop_cylinder, ball_scallop_flat, measure_scene, Opts};
use marcam::toolpath::{Move, Toolpath};
use marcam::Mesh;

const BALL_R: f64 = 1.5;

fn ball(_: u32) -> Option<ToolSolid> {
    Some(ToolSolid {
        radius: BALL_R,
        ball: true,
        height: 20.0,
        cone: 0.0,
        tip: 0.0,
    })
}

fn program(moves: Vec<Move>) -> Vec<Toolpath> {
    let mut all = vec![
        Move::ToolChange {
            tool: 1,
            rpm: 10000,
        },
        Move::Operation {
            id: 0,
            kind: "finish".into(),
            arcs: None,
            cycle: None,
            verbatim: None,
            verbatim_at: None,
            on_stock_from: None,
        },
    ];
    all.extend(moves);
    vec![Toolpath {
        name: "t".into(),
        title: "t".into(),
        tool: Some((1, "ball".into())),
        notes: vec![],
        note_ops: vec![],
        reset_a: false,
        safe_r: 12.0,
        moves: all,
        reliefs: vec![],
        origin_comment: None,
        plunge_limit: None,
        ramp_angle: None,
        post: None,
    }]
}

fn sign(m: &Mesh) -> f64 {
    if marcam::left3d::check_mesh(m).volume < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// A box, wound outward.
fn boxed(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let p = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    // (each face's corners counter-clockwise seen from outside)
    let quads = [
        [0, 2, 3, 1], // z lo
        [4, 5, 7, 6], // z hi
        [0, 1, 5, 4], // y lo
        [2, 6, 7, 3], // y hi
        [0, 4, 6, 2], // x lo
        [1, 3, 7, 5], // x hi
    ];
    let mut triangles = Vec::new();
    for q in quads {
        triangles.push([p(q[0]), p(q[1]), p(q[2])]);
        triangles.push([p(q[0]), p(q[2]), p(q[3])]);
    }
    Mesh {
        triangles,
        faces: vec![],
    }
}

/// A cylinder of radius `r` round X from `x0` to `x1`, closed at its ends.
fn cylinder(r: f64, x0: f64, x1: f64, n: usize) -> Mesh {
    let at = |k: usize, x: f64| {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        [x, r * a.cos(), r * a.sin()]
    };
    let mut triangles = Vec::new();
    for k in 0..n {
        let (a0, a1, b0, b1) = (at(k, x0), at(k + 1, x0), at(k, x1), at(k + 1, x1));
        triangles.push([a0, a1, b1]);
        triangles.push([a0, b1, b0]);
        triangles.push([[x0, 0.0, 0.0], a1, a0]);
        triangles.push([[x1, 0.0, 0.0], b0, b1]);
    }
    Mesh {
        triangles,
        faces: vec![],
    }
}

#[test]
fn a_ball_raster_over_a_flat_leaves_its_analytic_scallop() {
    let (z, s) = (6.0, 0.5);
    let mut moves = Vec::new();
    for k in 0..=12 {
        let y = -3.0 + s * k as f64;
        moves.push(Move::Rapid3 {
            x: Some(-35.0),
            y: Some(y),
            z: Some(12.0),
        });
        for x in [-35.0, -5.0] {
            moves.push(Move::Line3 {
                x,
                y,
                z,
                axis: [0.0, 0.0, 1.0],
                feed: 500.0,
            });
        }
        moves.push(Move::Rapid3 {
            x: None,
            y: None,
            z: Some(12.0),
        });
    }
    let segs = marcam::sim::segments(&program(moves));
    let sc = Scene::of(10.0, 40.0, &segs, &ball);
    let part = boxed([-38.0, -8.0, -9.0], [-2.0, 8.0, z]);
    let mut sites = Vec::new();
    for x in [-25.0, -20.0, -15.0] {
        for y in [-1.2, -0.3, 0.4, 1.1] {
            sites.push(([x, y, z], [0.0, 0.0, 1.0]));
        }
    }
    let o = Opts {
        spacing: 1.0,
        window: 1.0,
        step: 0.01,
    };
    let f = measure_scene(&sc, u32::MAX, &part, sign(&part), &sites, &o);
    let want = ball_scallop_flat(BALL_R, s);
    assert_eq!(f.measured, sites.len(), "{f:?}");
    assert_eq!(f.uncut + f.overcut, 0, "{f:?}");
    for st in &f.per_site {
        let h = st.h.unwrap();
        assert!(
            (h - want).abs() < 0.05 * want,
            "h {h} want {want} at {:?}",
            st.at
        );
    }
}

#[test]
fn a_rotary_ball_raster_round_a_cylinder_leaves_its_analytic_scallop() {
    let rc = 8.0;
    let n = 84;
    let dtheta = std::f64::consts::TAU / n as f64;
    let mut moves = Vec::new();
    for k in 0..n {
        let a = 360.0 * k as f64 / n as f64;
        moves.push(Move::Rapid {
            x: Some(-35.0),
            r: Some(12.0),
            a: Some(a),
        });
        moves.push(Move::Plunge { r: rc, feed: 200.0 });
        moves.push(Move::Cut {
            x: -5.0,
            r: rc,
            a,
            feed: 500.0,
            plunge_cap: 200.0,
        });
        moves.push(Move::Rapid {
            x: None,
            r: Some(12.0),
            a: None,
        });
    }
    let segs = marcam::sim::segments(&program(moves));
    let sc = Scene::of(10.0, 40.0, &segs, &ball);
    let part = cylinder(rc, -38.0, -2.0, 2880);
    let mut sites = Vec::new();
    for x in [-25.0, -18.0, -12.0] {
        for deg in [10.0f64, 77.0, 151.0, 230.0, 333.0] {
            let a = deg.to_radians();
            let nrm = [0.0, a.cos(), a.sin()];
            sites.push(([x, rc * nrm[1], rc * nrm[2]], nrm));
        }
    }
    let o = Opts {
        spacing: 1.0,
        window: 1.0,
        step: 0.01,
    };
    let f = measure_scene(&sc, u32::MAX, &part, sign(&part), &sites, &o);
    let want = ball_scallop_cylinder(BALL_R, rc, dtheta);
    let flat = ball_scallop_flat(BALL_R, rc * dtheta);
    // (round the outside of a cylinder the balls' centres are further apart than the stepover on
    // the part: the cusp higher than a flat's at the same stepover)
    assert!(want > flat && want < 1.4 * flat, "{want} {flat}");
    assert_eq!(f.measured, sites.len(), "{f:?}");
    assert_eq!(f.uncut + f.overcut, 0, "{f:?}");
    for st in &f.per_site {
        let h = st.h.unwrap();
        assert!(
            (h - want).abs() < 0.05 * want,
            "h {h} want {want} (flat {flat}) at {:?}",
            st.at
        );
    }
}

#[test]
fn stock_never_cut_is_uncut_not_rough() {
    let segs = marcam::sim::segments(&program(vec![]));
    let sc = Scene::of(10.0, 40.0, &segs, &ball);
    let part = cylinder(8.0, -38.0, -2.0, 720);
    let sites = vec![([-20.0, 8.0, 0.0], [0.0, 1.0, 0.0])];
    let f = measure_scene(&sc, u32::MAX, &part, sign(&part), &sites, &Opts::default());
    assert_eq!((f.uncut, f.measured), (1, 0), "{f:?}");
}
