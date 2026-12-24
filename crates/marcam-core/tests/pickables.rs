//! Picking: the features recognised on parts, and what each operation type makes of them.
//! The bracket (tests/fixtures/picking/bracket.stl, see marcam-fixtures `prism::bracket`):
//! 60 x 40 x 12, top at Z0; through holes 5 mm at (40, 8), (52, 8), (40, 32), (52, 32); a
//! blind hole 6 mm at (46, 20) to -6; a pocket X8..28 Y8..32 to -5 with a round island 6 mm
//! at (18, 20) up to -2; a step X56..60 down to -3.

use marcam::pickables::{accepts, apply, pickables, ApplyContext, Frame, Pickable};
use marcam::Mesh;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bracket() -> Mesh {
    Mesh::load(&root().join("tests/fixtures/picking/bracket.stl")).unwrap()
}

fn of<'a>(p: &'a [Pickable], kind: &str) -> Vec<&'a Pickable> {
    p.iter().filter(|x| x.kind == kind).collect()
}

fn f(p: &Pickable, k: &str) -> f64 {
    p.data[k].as_f64().unwrap()
}

fn cx(tool: f64) -> ApplyContext {
    ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(tool),
        model: "part".into(),
        op: None,
    }
}

#[test]
fn the_brackets_holes() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let holes = of(&p, "hole");
    assert_eq!(
        holes.len(),
        5,
        "{:#?}",
        holes.iter().map(|h| &h.label).collect::<Vec<_>>()
    );
    let through: Vec<_> = holes.iter().filter(|h| h.data["through"] == true).collect();
    assert_eq!(through.len(), 4);
    for h in &through {
        assert!((f(h, "diameter") - 5.0).abs() < 0.01, "{}", h.label);
        assert!((f(h, "top") - 0.0).abs() < 1e-6 && (f(h, "bottom") + 12.0).abs() < 1e-6);
    }
    // all four alike: one "similar" key
    assert!(through.iter().all(|h| h.similar == through[0].similar));
    let blind = holes.iter().find(|h| h.data["through"] == false).unwrap();
    assert!((f(blind, "diameter") - 6.0).abs() < 0.01 && (f(blind, "depth") - 6.0).abs() < 1e-6);
    let c = &blind.data["center"];
    assert!(
        (c[0].as_f64().unwrap() - 46.0).abs() < 1e-6
            && (c[1].as_f64().unwrap() - 20.0).abs() < 1e-6
    );
    assert_eq!(blind.faces.len(), 2, "the wall and its floor");
    assert_ne!(blind.similar, through[0].similar);
}

#[test]
fn the_brackets_pocket_faces_and_loops() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let pockets = of(&p, "pocket");
    assert_eq!(
        pockets.len(),
        1,
        "{:#?}",
        pockets.iter().map(|x| &x.label).collect::<Vec<_>>()
    );
    let pk = pockets[0];
    assert!(
        (f(pk, "floor") + 5.0).abs() < 1e-6
            && (f(pk, "top")).abs() < 1e-6
            && (f(pk, "depth") - 5.0).abs() < 1e-6
    );
    assert_eq!(pk.data["islands"].as_array().unwrap().len(), 1);
    assert!(pk.label.contains("20.00 x 24.00"), "{}", pk.label);
    // flat faces: the top, the step, the pocket floor, the island's top (not the blind hole's
    // floor: that belongs to the hole)
    let mut z: Vec<f64> = of(&p, "flat_face").iter().map(|x| f(x, "z")).collect();
    z.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(z, vec![-5.0, -3.0, -2.0, 0.0]);
    // edge loops: the top's outline and its 6 openings (4 holes, the blind hole, the pocket),
    // the step's, the pocket floor's outline and the island opening, the island top's, and
    // the bottom outline
    let loops = of(&p, "edge_loop");
    let outline = loops
        .iter()
        .find(|l| l.data["up"] == false)
        .expect("the bottom outline");
    assert_eq!(outline.data["side"], "outside");
    assert!(
        (f(outline, "length") - 200.0).abs() < 1e-6,
        "60 x 40 footprint: {}",
        outline.label
    );
    let top_openings = loops
        .iter()
        .filter(|l| f(l, "z") == 0.0 && l.data["side"] == "inside")
        .count();
    assert_eq!(top_openings, 6);
    // every region is covered by some pickable
    assert!(of(&p, "surface").iter().all(|s| s.faces.len() == 1));
}

#[test]
fn drilling_takes_holes_and_fills_points_depth_and_peck() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let holes = of(&p, "hole");
    let through: Vec<&Pickable> = holes
        .iter()
        .copied()
        .filter(|h| h.data["through"] == true)
        .collect();
    let (v, notes) = apply("drill", &through, &cx(5.0)).unwrap();
    assert_eq!(v["points"].as_array().unwrap().len(), 4);
    assert_eq!(v["top"], 0.0);
    assert_eq!(v["depth"], 12.5, "through: 0.5 past the bottom");
    assert_eq!(v["peck"], 5.0);
    assert!(notes.is_empty(), "{notes:?}");
    // a 6 mm hole with a 5 mm tool: use Bore instead
    let blind: Vec<&Pickable> = holes
        .iter()
        .copied()
        .filter(|h| h.data["through"] == false)
        .collect();
    let (v, notes) = apply("drill", &blind, &cx(5.0)).unwrap();
    assert_eq!(v["depth"], 6.0);
    assert!(notes.iter().any(|n| n.contains("Bore")), "{notes:?}");
    // a pocket is not a drilling target
    let err = apply("drill", &of(&p, "pocket"), &cx(5.0)).unwrap_err();
    assert!(err.contains("does not take a pocket"), "{err}");
}

#[test]
fn pocketing_contouring_and_facing() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let (v, _) = apply("pocket", &of(&p, "pocket"), &cx(3.175)).unwrap();
    assert_eq!(
        v["paths"].as_array().unwrap().len(),
        2,
        "outline and island"
    );
    assert_eq!(v["depth"], 5.0);
    assert_eq!(v["top"], 0.0);
    let outline = of(&p, "edge_loop")
        .into_iter()
        .filter(|l| l.data["up"] == false)
        .collect::<Vec<_>>();
    let (v, _) = apply("contour", &outline, &cx(3.175)).unwrap();
    assert_eq!(v["side"], "outside");
    assert_eq!(v["depth"], 12.0);
    let step = of(&p, "flat_face")
        .into_iter()
        .filter(|x| f(x, "z") == -3.0)
        .collect::<Vec<_>>();
    let (v, _) = apply("face", &step, &cx(6.0)).unwrap();
    assert_eq!(v["depth"], 3.0);
    // finishing takes surfaces and faces as face ids
    let (v, _) = apply("raster3d", &of(&p, "pocket"), &cx(3.0)).unwrap();
    assert!(
        v["faces"].as_array().unwrap().len() >= 5,
        "floor and walls: {v:?}"
    );
    // every operation type takes picks (Mar: picking on all operations), but a custom
    // toolpath and Import NC (their geometry is their program: docs/custom-toolpaths.md),
    // Outline (Kiri:Moto's: the whole part's walls, nothing to pick) and a probe feature
    // (placed by hand with handles, no picks: docs/probe-features.md)
    let without: Vec<&str> = marcam::ops::registry()
        .iter()
        .map(|t| t.kind)
        .filter(|k| {
            accepts(k).is_empty()
                && !["custom", "import_nc", "outline", "probe_feature"].contains(k)
        })
        .collect();
    assert!(without.is_empty(), "types without picking: {without:?}");
    assert!(accepts("no_such_type").is_empty());
}

#[test]
fn indexed_the_part_turned_half_round_shows_its_underside() {
    // turned 180 degrees about X: the bottom is now on top, the holes still go through
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 180.0,
            sides: false,
            more: false,
        },
    );
    assert_eq!(
        of(&p, "hole")
            .iter()
            .filter(|h| h.data["through"] == true)
            .count(),
        4
    );
    let top = of(&p, "flat_face")
        .iter()
        .map(|x| f(x, "z"))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (top - 12.0).abs() < 1e-6,
        "the old bottom (Z-12) is now the top at +12: {top}"
    );
    // the same face ids whatever the index
    let p0 = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let ids = |p: &[Pickable]| {
        let mut v: Vec<String> = p.iter().flat_map(|x| x.faces.clone()).collect();
        v.sort();
        v.dedup();
        v
    };
    assert_eq!(ids(&p), ids(&p0));
}

#[test]
fn rotary_bands_on_the_knob() {
    let knob = Mesh::load(&root().join("examples/knob/knob.stl")).unwrap();
    let p = pickables(&knob, Frame::Rotary);
    let cyl = of(&p, "cylindrical_band");
    assert!(!cyl.is_empty(), "the boss is a cylinder");
    assert!(
        cyl.iter()
            .any(|c| (c.data["r"][1].as_f64().unwrap() - 5.0).abs() < 0.01),
        "{:?}",
        cyl.iter().map(|c| &c.label).collect::<Vec<_>>()
    );
    assert!(
        !of(&p, "revolved_band").is_empty(),
        "the taper, chamfer and shoulders"
    );
    let (v, _) = apply("rotary_parallel", &cyl, &cx(3.175)).unwrap();
    assert_eq!(v["faces"].as_array().unwrap().len(), cyl.len());
    let (v, _) = apply("rotary_rough", &cyl[..1], &cx(3.175)).unwrap();
    assert!(v["x_range"].is_array());
    assert!(apply("drill", &cyl, &cx(3.175)).is_err());
}

#[test]
fn every_rotary_operation_takes_a_pick() {
    let knob = Mesh::load(&root().join("examples/knob/knob.stl")).unwrap();
    let p = pickables(&knob, Frame::Rotary);
    let c = cx(3.175);
    // the taper (a cone, R10 at the back to R8 at the front): the knurl's body
    let taper = of(&p, "revolved_band")
        .into_iter()
        .find(|b| b.data["shape"] == "cone" && b.data["r"][1].as_f64().unwrap() > 9.9)
        .expect("the taper");
    let (v, _) = apply("helical_knurl", &[taper], &c).unwrap();
    let (back, front) = (&v["body_back"], &v["body_front"]);
    assert!(
        back[0].as_f64().unwrap() < front[0].as_f64().unwrap(),
        "{v:?}"
    );
    assert!(
        (back[1].as_f64().unwrap() - 10.0).abs() < 0.05
            // the taper ends where the front chamfer begins (X-0.8): R 8 + 2 x 0.8 / 15
            && (front[1].as_f64().unwrap() - (8.0 + 1.6 / 15.0)).abs() < 0.01,
        "{v:?}"
    );
    // rotary turning: the span of the bands picked
    let (v, _) = apply("rotary_turning", &[taper], &c).unwrap();
    assert_eq!(v["x_range"], taper.data["x"]);
    // the chamfer: a round edge (the front face meets the chamfer at X0)
    let edges = of(&p, "circular_edge");
    assert!(!edges.is_empty());
    let front = edges
        .iter()
        .find(|e| f(e, "x").abs() < 1e-6)
        .expect("an edge at the front face");
    let (v, _) = apply("flank_chamfer", &[front], &c).unwrap();
    assert_eq!(v["edge"][0], 0.0);
    // wrapped engraving on a cylinder: the bar's radius is the surface, the text centred
    let boss = of(&p, "cylindrical_band")[0];
    let mut c2 = cx(1.0);
    c2.op = Some(serde_json::json!({"text": "AB", "text_height": 2.0}));
    let (v, _) = apply("engrave", &[boss], &c2).unwrap();
    assert!((v["top"].as_f64().unwrap() - boss.data["r"][1].as_f64().unwrap()).abs() < 1e-6);
    let xm = (boss.data["x"][0].as_f64().unwrap() + boss.data["x"][1].as_f64().unwrap()) / 2.0;
    assert!(
        v["text_at"][0].as_f64().unwrap() < xm && v["text_at"][1] == -1.0,
        "{v:?}"
    );
}

#[test]
fn engraving_on_a_flat_face_is_centred_on_it() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let step = of(&p, "flat_face")
        .into_iter()
        .filter(|x| f(x, "z") == -3.0)
        .collect::<Vec<_>>();
    let mut c = cx(1.0);
    c.op = Some(serde_json::json!({"text": "I", "text_height": 2.0}));
    let (v, _) = apply("vcarve", &step, &c).unwrap();
    assert_eq!(v["top"], -3.0);
    // the step is X56..60 Y0..40: centred at (58, 20)
    let at = &v["text_at"];
    assert!(
        (at[0].as_f64().unwrap() - 58.0).abs() < 1.0
            && (at[1].as_f64().unwrap() - 19.0).abs() < 1e-6,
        "{v:?}"
    );
}

#[test]
fn indexed_a_side_face_sets_the_index_that_turns_it_up() {
    // the bracket on a 4th axis (indexed): its underside, long sides and step are side faces
    let m = bracket();
    let p = pickables(
        &m,
        Frame::Xyz {
            index_a: 0.0,
            sides: true,
            more: false,
        },
    );
    let sides = of(&p, "side_face");
    let under = sides
        .iter()
        .find(|s| (f(s, "index_a").abs() - 180.0).abs() < 1e-6)
        .expect("the underside, at A180");
    assert!(
        (f(under, "distance") - 12.0).abs() < 1e-6,
        "{}",
        under.label
    );
    assert!(
        sides.iter().any(|s| (f(s, "index_a") - 90.0).abs() < 1e-6)
            && sides.iter().any(|s| (f(s, "index_a") + 90.0).abs() < 1e-6)
    );
    // at that index the face is up: a flat face, with the same id
    let turned = pickables(
        &m,
        Frame::Xyz {
            index_a: f(under, "index_a"),
            sides: false,
            more: false,
        },
    );
    assert!(turned.iter().any(|x| x.kind == "flat_face"
        && x.faces == under.faces
        && (f(x, "z") - 12.0).abs() < 1e-6));
    // and a quarter turn (where a wrong sign would show): every side face turned up by its
    // index is a flat face there
    for side in &sides {
        let up = pickables(
            &m,
            Frame::Xyz {
                index_a: f(side, "index_a"),
                sides: false,
                more: false,
            },
        );
        assert!(
            up.iter()
                .any(|x| x.kind == "flat_face" && x.faces == side.faces),
            "{} is not up at its index",
            side.label
        );
    }
    // facing it: the index, and the depth from the bar's radius down to it
    let c = ApplyContext {
        stock_top: Some(15.0),
        tool_diameter: Some(6.0),
        model: "part".into(),
        op: None,
    };
    let (v, _) = apply("face", &[under], &c).unwrap();
    assert_eq!(v["index_a"], f(under, "index_a"));
    assert_eq!(v["depth"], 3.0);
}

#[test]
fn threads_and_chamfers_take_the_brackets_holes() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let through: Vec<&Pickable> = of(&p, "hole")
        .into_iter()
        .filter(|h| h.data["through"] == true)
        .collect();
    // its 5 mm through holes: M6 x 1's tap drill, the whole hole
    let (v, notes) = apply("thread_mill", &through, &cx(4.0)).unwrap();
    assert_eq!(v["points"].as_array().unwrap().len(), 4);
    assert_eq!(
        (v["diameter"].as_f64(), v["pitch"].as_f64()),
        (Some(6.0), Some(1.0))
    );
    assert_eq!(v["depth"], 12.0);
    assert!(notes.iter().any(|n| n.contains("M6")), "{notes:?}");
    // a chamfer round the holes and a pocket's edge
    let mut picks = through.clone();
    let pocket = of(&p, "pocket");
    picks.push(pocket[0]);
    let (c, _) = apply("chamfer", &picks, &cx(6.0)).unwrap();
    assert_eq!(c["holes"].as_array().unwrap().len(), 4);
    assert_eq!(c["holes"][0][2], 5.0);
    assert_eq!(c["side"], "inside");
    assert_eq!(c["paths"].as_array().unwrap().len(), 1);
    assert_eq!(
        accepts("chamfer"),
        &["hole", "pocket", "outline", "edge_loop"]
    );
}

/// (Mar's finish-test plate: a pick of one cell picked all alike) surfaces alike (the finish
/// test's dishes: the same height and area) have signatures of their own, by where they are, and
/// a signature finds its own surface only.
#[test]
fn surfaces_alike_are_told_apart_by_where_they_are() {
    let mesh = marcam::finish_test::Plate::default().mesh();
    let list = marcam::pickables::pickables(
        &mesh,
        marcam::pickables::Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let surfaces: Vec<_> = list.iter().filter(|p| p.kind == "surface").collect();
    let mut alike = 0;
    for a in &surfaces {
        let near = |x: &serde_json::Value, y: &serde_json::Value| {
            (x.as_f64().unwrap_or(0.0) - y.as_f64().unwrap_or(1e9)).abs() < 0.01
        };
        let twins = surfaces
            .iter()
            .filter(|b| {
                b.id != a.id
                    && near(&b.data["area"], &a.data["area"])
                    && near(&b.data["z"][0], &a.data["z"][0])
                    && near(&b.data["z"][1], &a.data["z"][1])
            })
            .count();
        alike += twins;
        let found = marcam::replace::find(&a.signature, &list).unwrap();
        assert_eq!(found.id, a.id, "{} found {}", a.label, found.id);
    }
    assert!(
        alike > 0,
        "the plate has surfaces alike: {}",
        surfaces.len()
    );
}

/// The thread plate (tests/fixtures/threads/boss_and_hole.scad): 50 x 30 x 8 on Z0, an 8 mm
/// boss 10 high at (10, 15), a 6 mm one 8 high at (36, 15), a 5 mm hole through at (24, 15).
fn thread_plate() -> Mesh {
    Mesh::load(&root().join("tests/fixtures/threads/boss_and_hole.stl")).unwrap()
}

#[test]
fn round_bosses_are_found_with_their_shoulders_and_room() {
    let p = pickables(
        &thread_plate(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let mut bosses = of(&p, "boss");
    bosses.sort_by(|a, b| f(a, "diameter").total_cmp(&f(b, "diameter")).reverse());
    assert_eq!(
        bosses.len(),
        2,
        "{:#?}",
        bosses.iter().map(|h| &h.label).collect::<Vec<_>>()
    );
    let (m8, m6) = (bosses[0], bosses[1]);
    assert!((f(m8, "diameter") - 8.0).abs() < 0.01, "{}", m8.label);
    assert_eq!(m8.data["center"], serde_json::json!([10.0, 15.0]));
    assert!((f(m8, "top") - 18.0).abs() < 1e-6 && (f(m8, "bottom") - 8.0).abs() < 1e-6);
    assert!((f(m8, "height") - 10.0).abs() < 1e-6);
    assert_eq!(m8.data["shoulder"], true);
    // the 6 mm boss beside it: its wall 26 - 4 - 3 = 19 mm from the 8 mm one's
    assert!((f(m8, "room") - 19.0).abs() < 0.05, "{}", f(m8, "room"));
    assert!((f(m6, "room") - 19.0).abs() < 0.05, "{}", f(m6, "room"));
    assert!((f(m6, "diameter") - 6.0).abs() < 0.01 && (f(m6, "height") - 8.0).abs() < 1e-6);
    // its wall and its top: either one picks it
    assert_eq!(m8.faces.len(), 2);
    // the hole is still a hole, not a boss
    assert_eq!(of(&p, "hole").len(), 1);
    assert_eq!(accepts("thread_mill"), &["hole", "boss"]);
}

#[test]
fn a_boss_picked_for_thread_milling_is_threaded_outside() {
    let p = pickables(
        &thread_plate(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let m8 = of(&p, "boss")
        .into_iter()
        .find(|b| (f(b, "diameter") - 8.0).abs() < 0.01)
        .unwrap();
    // Makera's M8 thread mill (6 mm): room enough beside it (19 mm, 13 wanted)
    let (v, notes) = apply("thread_mill", &[m8], &cx(6.0)).unwrap();
    assert_eq!(v["internal"], false);
    assert_eq!(v["points"], serde_json::json!([[10.0, 15.0]]));
    // its own size, M8's pitch; down to its foot less a pitch (it stands on a shoulder)
    assert_eq!(
        (v["diameter"].as_f64(), v["pitch"].as_f64()),
        (Some(8.0), Some(1.25))
    );
    assert_eq!(v["top"], 18.0);
    assert_eq!(v["depth"], 8.75);
    assert!(v["thread_depth"].is_null());
    assert!(notes.iter().any(|n| n.contains("M8")), "{notes:?}");
    assert!(!notes.iter().any(|n| n.contains("in the way")), "{notes:?}");
    // the 6 mm boss: M6 x 1
    let m6 = of(&p, "boss")
        .into_iter()
        .find(|b| (f(b, "diameter") - 6.0).abs() < 0.01)
        .unwrap();
    let (v, _) = apply("thread_mill", &[m6], &cx(3.0)).unwrap();
    assert_eq!(
        (v["diameter"].as_f64(), v["pitch"].as_f64()),
        (Some(6.0), Some(1.0))
    );
    assert_eq!(v["depth"], 7.0);
    // a boss and a hole together: the first one's kind only
    let hole = of(&p, "hole")[0];
    let (v, notes) = apply("thread_mill", &[m6, hole], &cx(3.0)).unwrap();
    assert_eq!(v["internal"], false);
    assert_eq!(v["points"].as_array().unwrap().len(), 1);
    assert!(
        notes.iter().any(|n| n.contains("an operation each")),
        "{notes:?}"
    );
    let (v, _) = apply("thread_mill", &[hole], &cx(3.0)).unwrap();
    assert_eq!(v["internal"], true);
    assert_eq!(
        (v["diameter"].as_f64(), v["pitch"].as_f64()),
        (Some(6.0), Some(1.0))
    );
}

#[test]
fn the_brackets_island_is_a_boss_in_a_pocket() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let b = of(&p, "boss");
    assert_eq!(
        b.len(),
        1,
        "{:#?}",
        b.iter().map(|h| &h.label).collect::<Vec<_>>()
    );
    assert!((f(b[0], "diameter") - 6.0).abs() < 0.01);
    assert_eq!(b[0].data["shoulder"], true);
    // the pocket's walls 10 mm from its axis
    assert!((f(b[0], "room") - 7.0).abs() < 0.05, "{}", f(b[0], "room"));
    // threaded outside (M6 x 1) with a 4 mm thread mill: 9 mm wanted beside it, 7 there
    let (v, notes) = apply("thread_mill", &[b[0]], &cx(4.0)).unwrap();
    assert_eq!(
        (
            v["internal"].as_bool(),
            v["diameter"].as_f64(),
            v["pitch"].as_f64()
        ),
        (Some(false), Some(6.0), Some(1.0))
    );
    assert!(notes.iter().any(|n| n.contains("in the way")), "{notes:?}");
    let (_, notes) = apply("thread_mill", &[b[0]], &cx(3.0)).unwrap();
    assert!(!notes.iter().any(|n| n.contains("in the way")), "{notes:?}");
}

/// A round wall of `d` across from Z `z0` to `z1` at the origin, facing in (a hole) or out (a boss),
/// with a flat face round its foot (a boss's shoulder) or a floor in it (a blind hole).
fn round(d: f64, z0: f64, z1: f64, hole: bool) -> Mesh {
    let n = 64;
    let r = d / 2.0;
    let mut t = Vec::new();
    let at = |k: usize, rr: f64, z: f64| {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        [rr * a.cos(), rr * a.sin(), z]
    };
    for k in 0..n {
        let (a0, a1, b0, b1) = (
            at(k, r, z0),
            at(k + 1, r, z0),
            at(k, r, z1),
            at(k + 1, r, z1),
        );
        if hole {
            t.push([a0, b1, a1]);
            t.push([a0, b0, b1]);
            // its floor, up
            t.push([[0.0, 0.0, z0], a0, a1]);
        } else {
            t.push([a0, a1, b1]);
            t.push([a0, b1, b0]);
            // its top, up, and a shoulder round its foot
            t.push([[0.0, 0.0, z1], b0, b1]);
            let (o0, o1) = (at(k, 3.0 * r, z0), at(k + 1, 3.0 * r, z0));
            t.push([a0, o0, o1]);
            t.push([a0, o1, a1]);
        }
    }
    Mesh {
        triangles: t,
        ..Default::default()
    }
}

#[test]
fn small_metric_threads_down_to_m1_are_told_from_their_size() {
    let xyz = Frame::Xyz {
        index_a: 0.0,
        sides: false,
        more: false,
    };
    // holes at their tap drill (major less the pitch), bosses at their major diameter
    for (m, pitch) in [
        (1.0, 0.25),
        (1.2, 0.25),
        (1.4, 0.3),
        (1.6, 0.35),
        (2.0, 0.4),
        (2.5, 0.45),
        (3.0, 0.5),
        (12.0, 1.75),
    ] {
        let holes = pickables(&round(m - pitch, -4.0, 0.0, true), xyz);
        let h = of(&holes, "hole");
        assert_eq!(
            h.len(),
            1,
            "M{m}: {:?}",
            holes.iter().map(|p| &p.label).collect::<Vec<_>>()
        );
        let (v, _) = apply("thread_mill", &h, &cx(0.5)).unwrap();
        assert_eq!(
            (v["diameter"].as_f64(), v["pitch"].as_f64()),
            (Some(m), Some(pitch)),
            "M{m} hole"
        );
        let bosses = pickables(&round(m, 0.0, 4.0, false), xyz);
        let b = of(&bosses, "boss");
        assert_eq!(
            b.len(),
            1,
            "M{m}: {:?}",
            bosses.iter().map(|p| &p.label).collect::<Vec<_>>()
        );
        let (v, _) = apply("thread_mill", &b, &cx(0.5)).unwrap();
        assert_eq!(
            (v["diameter"].as_f64(), v["pitch"].as_f64()),
            (Some(m), Some(pitch)),
            "M{m} boss"
        );
    }
    // M1.6's tap drill (1.25 mm) and Makera's M2 thread mill (1.54): said, not cut into the wall
    let holes = pickables(&round(1.25, -4.0, 0.0, true), xyz);
    let (_, notes) = apply("thread_mill", &of(&holes, "hole"), &cx(1.54)).unwrap();
    assert!(
        notes.iter().any(|n| n.contains("does not go into")),
        "{notes:?}"
    );
    let (_, notes) = apply("thread_mill", &of(&holes, "hole"), &cx(0.73)).unwrap();
    assert!(
        !notes.iter().any(|n| n.contains("does not go into")),
        "{notes:?}"
    );
}

#[test]
fn a_turned_diameter_picked_for_a_rotary_thread() {
    let bar = Mesh::load(&root().join("tests/fixtures/threads/thread_bar.stl")).unwrap();
    let p = pickables(&bar, Frame::Rotary);
    assert_eq!(accepts("rotary_thread"), &["cylindrical_band"]);
    let m10 = of(&p, "cylindrical_band")
        .into_iter()
        .find(|b| (b.data["r"][1].as_f64().unwrap() - 5.0).abs() < 0.01)
        .expect("the 10 mm stretch");
    let (v, notes) = apply("rotary_thread", &[m10], &cx(6.0)).unwrap();
    // its size, M10's pitch, from the front (X0) back to the shoulder (X-12)
    assert_eq!(
        (v["diameter"].as_f64(), v["pitch"].as_f64()),
        (Some(10.0), Some(1.5))
    );
    assert_eq!(
        (v["x_start"].as_f64(), v["x_end"].as_f64()),
        (Some(0.0), Some(-12.0))
    );
    assert!(notes.iter().any(|n| n.contains("M10")), "{notes:?}");
}

/// (op test parts, bug 6: op_sculpt's flat was faced round its cross hole, a pin of the bar left
/// standing over the hole, and the drill came down into it) a face is cut over its holes and the
/// pocket that opens in it, which are lower; what stands up in a face (the pocket floor's round
/// island) is still kept out
#[test]
fn facing_cuts_over_holes_and_keeps_off_what_stands_up() {
    let p = pickables(
        &bracket(),
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let top = of(&p, "flat_face")
        .into_iter()
        .filter(|x| f(x, "z") == 0.0)
        .collect::<Vec<_>>();
    assert_eq!(top.len(), 1);
    // its four through holes, the blind one and the pocket's mouth open in it
    assert!(f(top[0], "loops") >= 7.0, "{}", top[0].data);
    let (v, _) = apply("face", &top, &cx(3.175)).unwrap();
    assert_eq!(v["paths"].as_array().unwrap().len(), 1, "{v:?}");
    let floor = of(&p, "flat_face")
        .into_iter()
        .filter(|x| f(x, "z") == -5.0)
        .collect::<Vec<_>>();
    assert_eq!(floor.len(), 1);
    let (v, _) = apply("face", &floor, &cx(3.175)).unwrap();
    assert_eq!(
        v["paths"].as_array().unwrap().len(),
        2,
        "outline and island"
    );
    let (v, _) = apply("pocket", &floor, &cx(3.175)).unwrap();
    assert_eq!(
        v["paths"].as_array().unwrap().len(),
        2,
        "outline and island"
    );
}
