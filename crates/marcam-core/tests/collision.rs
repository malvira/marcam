//! Holder and shank collisions: the geometry of a contact, then whole jobs simulated with tools
//! too short to clear the stock (rotary, 3-axis and indexed), against the same jobs with the
//! default tool bodies, which clear.

use marcam::collision::{contact_block, contact_radial, Contact, ToolBody};
use marcam::job::{StockBox, Tool, ToolShape};
use marcam::sim::{Grid, RadialMap};
use marcam::sim3::Heightmap3;
use marcam::{collision_check, plan_with_mesh, post, profiles::builtin_machine, Job, Move};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(path: &str) -> Job {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    let dir = root().join(path).parent().unwrap().to_path_buf();
    let libs = marcam::profiles::builtin_libraries();
    let mut jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap();
    jobs.remove(0).1
}

fn body(flute: f64, shank_d: f64, stickout: f64) -> ToolBody {
    ToolBody::of(&Tool {
        flute_length: Some(flute),
        shank_diameter: Some(shank_d),
        stickout: Some(stickout),
        ..Tool::new(1, "t", ToolShape::Flat { diameter: 3.175 })
    })
}

#[test]
fn defaults_fill_every_field() {
    let b = ToolBody::of(&Tool::new(1, "t", ToolShape::Ball { diameter: 2.0 }));
    assert_eq!(b.flute_length, 6.0);
    // (a small cutter on a 1/8 in shank; a larger one as wide as it)
    assert_eq!(b.shank_radius, 3.175 / 2.0);
    let wide = ToolBody::of(&Tool::new(1, "t", ToolShape::Flat { diameter: 6.0 }));
    assert_eq!(wide.shank_radius, 3.0);
    assert_eq!(b.stickout, 11.0);
    assert_eq!(b.holder_radius, 10.0);
    assert_eq!(b.holder_length, 30.0);
    // a given stickout shorter than the flutes is taken as the flute length
    let short = ToolBody::of(&Tool {
        flute_length: Some(12.0),
        stickout: Some(5.0),
        ..Tool::new(1, "t", ToolShape::Flat { diameter: 3.0 })
    });
    assert_eq!(short.stickout, 12.0);
}

#[test]
fn radial_contact_geometry() {
    // a whole bar of radius 10 from X -20 to 0, mapped from X -20 to 0
    let grid = Grid::new(-20.0, 0.0, 0.05, 720);
    let bar = RadialMap::filled(grid, 10.0);
    let b = body(1.0, 3.175, 2.0);
    // tip 5 mm out over the bar: holder from Z 7, the bar reaches Z 10
    let (c, d) = contact_radial(&bar, (10.0, -20.0, 0.0), [-10.0, 0.0, 5.0], 37.0, &b).unwrap();
    assert_eq!(c, Contact::Holder);
    assert!((d - 3.0).abs() < 0.01, "{d}");
    // tip off to the side (Y 15): the holder (radius 10) reaches Y 5, where the bar is
    // sqrt(100 - 25) high
    let (_, d) = contact_radial(&bar, (10.0, -20.0, 0.0), [-10.0, 15.0, 5.0], 0.0, &b).unwrap();
    // (cells are 0.5° apart: about 0.05 mm at this radius)
    assert!((d - (75f64.sqrt() - 7.0)).abs() < 0.05, "{d}");
    // the same contact off the map's X range comes from the uncut bar
    let small = RadialMap::filled(Grid::new(-5.0, 0.0, 0.05, 720), 10.0);
    let (_, d) = contact_radial(&small, (10.0, -20.0, 0.0), [-12.0, 0.0, 5.0], 0.0, &b).unwrap();
    assert!((d - 3.0).abs() < 0.01, "{d}");
    // above the bar, or past its end: nothing. (Tip 8.5 out is clear too: the shank is no
    // wider than the cut, and inside the cutting radius the flutes went first.)
    assert!(contact_radial(&bar, (10.0, -20.0, 0.0), [-10.0, 0.0, 8.5], 0.0, &b).is_none());
    assert!(contact_radial(&bar, (10.0, -20.0, 0.0), [-10.0, 0.0, 9.5], 0.0, &b).is_none());
    assert!(contact_radial(&small, (10.0, -20.0, 0.0), [12.0, 0.0, 5.0], 0.0, &b).is_none());
    // a shank thicker than the cut, inside the bar (checked outside the cutting radius,
    // where the flutes went first; beside it the bar is full height)
    let (c, d) = contact_radial(
        &bar,
        (10.0, -20.0, 0.0),
        [-10.0, 0.0, 5.0],
        0.0,
        &body(1.0, 6.0, 30.0),
    )
    .unwrap();
    assert_eq!(c, Contact::Shank);
    assert!((d - 4.0).abs() < 0.01, "{d}");
    // a shank no thicker than the cut does not take its own hole for material
    assert!(contact_radial(
        &bar,
        (10.0, -20.0, 0.0),
        [-10.0, 0.0, 5.0],
        0.0,
        &body(1.0, 3.175, 30.0)
    )
    .is_none());
}

#[test]
fn block_contact_geometry() {
    let sb = StockBox {
        min: [0.0, 0.0, -10.0],
        max: [40.0, 40.0, 0.0],
    };
    let hm = Heightmap3::new(&sb, 0.25);
    let b = body(1.0, 3.175, 2.0);
    let (c, d) = contact_block(&hm, 0.0, [20.0, 20.0, -5.0], &b).unwrap();
    assert_eq!(c, Contact::Holder);
    assert!((d - 3.0).abs() < 1e-9, "{d}");
    // just past the block's edge the holder still overhangs it
    assert!(contact_block(&hm, 0.0, [48.0, 20.0, -5.0], &b).is_some());
    assert!(contact_block(&hm, 0.0, [51.0, 20.0, -5.0], &b).is_none());
    // tip 1.5 mm into uncut block, 1 mm of flute: the shank is in the material
    assert_eq!(
        contact_block(&hm, 0.0, [20.0, 20.0, -1.5], &b).unwrap().0,
        Contact::Shank
    );
    assert!(contact_block(&hm, 0.0, [20.0, 20.0, -0.5], &b).is_none());
}

/// Every reported line is a motion line of the posted program.
fn lines_are_moves(
    job: &Job,
    tps: &[marcam::Toolpath],
    reps: &[marcam::collision::CollisionReport],
) {
    let m = builtin_machine(job.machine.as_deref().unwrap_or("makera-z1-4axis")).unwrap();
    for (tp, rep) in tps.iter().zip(reps) {
        let text = post(tp, &m.post);
        let lines: Vec<&str> = text.lines().collect();
        for c in &rep.collisions {
            let l = lines[c.line.unwrap() - 1];
            assert!(
                ["G0", "G1", "G2", "G3"].iter().any(|g| l.starts_with(g)),
                "line {:?}: {l}",
                c.line
            );
        }
    }
}

#[test]
fn rotary_holder_hits_the_knob_body() {
    let job = load("examples/knob/knob.marcam.toml");
    let m = builtin_machine("makera-z1-4axis").unwrap();
    let tps = plan_with_mesh(&job, None).unwrap();
    // as given (12 mm flutes, default stickout 17 mm): clear
    for rep in collision_check(&job, &tps, &m.post).unwrap() {
        assert_eq!(
            rep.count,
            0,
            "{}: {:?}",
            rep.program,
            rep.collisions.first()
        );
    }
    // T1 held 3.5 mm out: its 20 mm holder reaches the 10 mm body while turning the 3 mm neck
    let mut short = job.clone();
    let t1 = short.tools.iter_mut().find(|t| t.number == 1).unwrap();
    t1.flute_length = Some(2.0);
    t1.stickout = Some(3.5);
    let reps = collision_check(&short, &tps, &m.post).unwrap();
    let turning = &reps[0];
    assert!(turning.count > 0, "{turning:?}");
    assert!(turning.collisions.iter().all(|c| c.tool == 1));
    assert!(turning
        .collisions
        .iter()
        .any(|c| c.contact == Contact::Holder));
    // deepest: tip at the 3 mm neck, holder from 6.5 mm, the uncut 12.5 mm bar behind the part
    assert!(
        (turning.max_depth - 6.0).abs() < 0.1,
        "{}",
        turning.max_depth
    );
    lines_are_moves(&short, &tps, &reps);
    // the simulation reports the same moves
    let sim = marcam::simulate_job(&short, &tps, None, 0.2, 360, 0.05).unwrap();
    assert!(sim.collisions[0].count > 0);
    let a: Vec<usize> = sim.collisions[0]
        .collisions
        .iter()
        .map(|c| c.move_index)
        .collect();
    let b: Vec<usize> = turning.collisions.iter().map(|c| c.move_index).collect();
    // (the two grids differ, so the first contact may be a move apart)
    assert!(a[0].abs_diff(b[0]) <= 3, "{a:?} {b:?}");
}

#[test]
fn three_axis_shank_and_holder_in_the_plate_pocket() {
    let job = load("examples/plate/plate.marcam.toml");
    let dir = root().join("examples/plate");
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = builtin_machine(job.machine.as_deref().unwrap()).unwrap();
    for rep in collision_check(&job, &tps, &m.post).unwrap() {
        assert_eq!(
            rep.count,
            0,
            "{}: {:?}",
            rep.program,
            rep.collisions.first()
        );
    }
    // a 6 mm shank over 1 mm of flute: it rubs the pocket walls once the pocket is deeper
    let mut thick = job.clone();
    let t1 = thick.tools.iter_mut().find(|t| t.number == 1).unwrap();
    t1.flute_length = Some(1.0);
    t1.shank_diameter = Some(6.0);
    t1.stickout = Some(30.0);
    let reps = collision_check(&thick, &tps, &m.post).unwrap();
    let shank: Vec<_> = reps
        .iter()
        .flat_map(|r| &r.collisions)
        .filter(|c| c.contact == Contact::Shank)
        .collect();
    assert!(!shank.is_empty(), "{reps:?}");
    lines_are_moves(&thick, &tps, &reps);
    // held 2 mm out: the holder meets the block top beside the 3.5 mm deep pocket
    let mut stubby = job.clone();
    let t1 = stubby.tools.iter_mut().find(|t| t.number == 1).unwrap();
    t1.flute_length = Some(1.0);
    t1.stickout = Some(2.0);
    let reps = collision_check(&stubby, &tps, &m.post).unwrap();
    assert!(reps
        .iter()
        .flat_map(|r| &r.collisions)
        .any(|c| c.contact == Contact::Holder));
    assert!(reps.iter().map(|r| r.max_depth).fold(0.0, f64::max) > 1.0);
}

#[test]
fn indexed_holder_on_the_knob() {
    let job = load("examples/knob/knob_indexed.marcam.toml");
    let m = builtin_machine("makera-z1-4axis").unwrap();
    let tps = plan_with_mesh(&job, None).unwrap();
    for rep in collision_check(&job, &tps, &m.post).unwrap() {
        assert_eq!(
            rep.count,
            0,
            "{}: {:?}",
            rep.program,
            rep.collisions.first()
        );
    }
    // the indexed program's tool held very short
    let mut short = job.clone();
    let indexed_tool = match &tps[2]
        .moves
        .iter()
        .find(|m| matches!(m, marcam::Move::ToolChange { .. }))
    {
        Some(marcam::Move::ToolChange { tool, .. }) => *tool,
        _ => panic!("no tool change"),
    };
    let t = short
        .tools
        .iter_mut()
        .find(|t| t.number == indexed_tool)
        .unwrap();
    t.flute_length = Some(0.5);
    t.stickout = Some(0.6);
    let reps = collision_check(&short, &tps, &m.post).unwrap();
    assert!(reps[2].count > 0, "{:?}", reps[2]);
    assert!(reps[2].collisions.iter().all(|c| c.tool == indexed_tool));
    lines_are_moves(&short, &tps, &reps);
}

#[test]
fn the_chuck_and_the_tailstock_are_checked_when_the_setup_has_them() {
    // (Mar's Fixture) the knob: without a chuck or a tailstock, as before; a chuck gripping
    // the bar up to near the part's back: the tool reaches it
    let mut job = load("examples/knob/knob.job.json");
    let m = builtin_machine("makera-z1-4axis").unwrap();
    let tps = plan_with_mesh(&job, None).unwrap();
    let plain = collision_check(&job, &tps, &m.post).unwrap();
    let any = |reps: &[marcam::collision::CollisionReport], c: Contact| {
        reps.iter()
            .any(|r| r.collisions.iter().any(|k| k.contact == c))
    };
    assert!(!any(&plain, Contact::OnTailstock) && !any(&plain, Contact::OnChuck));
    // the tailstock: its centre's cone (60° across) from its point 3 mm into the front
    // face, then the quill (Ø24): a tool low over the front face meets it, one high does not
    let fx = marcam::job::Fixture {
        tailstock: true,
        centre_depth: Some(3.0),
        ..Default::default()
    };
    let b = ToolBody::of(&Tool::new(1, "t", ToolShape::Flat { diameter: 3.175 }));
    let at = |x: f64, r: f64| marcam::collision::contact_holders(&fx, 100.0, [x, 0.0, r], &b);
    assert!(
        matches!(at(0.5, 1.0), Some((Contact::OnTailstock, _))),
        "{:?}",
        at(0.5, 1.0)
    );
    assert!(at(-10.0, 1.0).is_none() && at(0.5, 13.0).is_none());
    assert!(matches!(at(25.0, 8.0), Some((Contact::OnTailstock, _))));
    job.fixture = Some(marcam::job::Fixture {
        chuck_diameter: Some(65.0),
        grip: Some(job.stock.length - 15.0),
        ..Default::default()
    });
    let chuck = collision_check(&job, &tps, &m.post).unwrap();
    assert!(
        any(&chuck, Contact::OnChuck),
        "{:?}",
        chuck.iter().map(|r| r.count).collect::<Vec<_>>()
    );
}

/// A near miss: no contact, but the holder or shank within [`marcam::collision::NEAR_MISS`] of
/// the stock, said (Mar's impeller turned end for end: its roughing shank 0.02 mm from the
/// stock, the check "clear"). The knob's T1 held so its holder passes 0.3 mm over the bar
/// behind the part: a near miss, no collision; 1 mm over it: clear.
#[test]
fn a_holder_just_clear_of_the_stock_is_a_near_miss() {
    let job = load("examples/knob/knob.marcam.toml");
    let m = builtin_machine("makera-z1-4axis").unwrap();
    let tps = plan_with_mesh(&job, None).unwrap();
    // (as given: clear, no near miss either)
    for rep in collision_check(&job, &tps, &m.post).unwrap() {
        assert_eq!((rep.count, rep.near), (0, 0), "{}", rep.program);
    }
    // the turning's deepest: tip at the 3 mm neck, the uncut 12.5 mm bar behind it: the holder
    // touches with less than 9.5 mm out
    let held = |out: f64| {
        let mut j = job.clone();
        let t1 = j.tools.iter_mut().find(|t| t.number == 1).unwrap();
        t1.flute_length = Some(2.0);
        t1.stickout = Some(out);
        // (a thin shank, well inside the cut: only the holder can come near)
        t1.shank_diameter = Some(1.0);
        collision_check(&j, &tps, &m.post).unwrap().remove(0)
    };
    let near = held(9.8);
    assert_eq!(near.count, 0, "{:?}", near.collisions.first());
    assert!(near.near > 0 && near.near_line.is_some(), "{near:?}");
    let clear = held(10.5);
    assert_eq!((clear.count, clear.near), (0, 0), "{clear:?}");
    let touching = held(9.0);
    assert!(touching.count > 0 && touching.near == 0, "{touching:?}");
    // (the radial check's contacts are confirmed in 3D and let go only when clear with room to
    // spare: the near misses' with the bodies 0.5 mm fatter and 0.25 more) the holder 0.35 mm
    // clear of the bar: still a near miss; 0.1 mm into it: still a collision
    let close = held(9.85);
    assert_eq!(close.count, 0, "{:?}", close.collisions.first());
    assert!(close.near > 0, "0.35 mm clear: a near miss {close:?}");
    let grazing = held(9.4);
    assert!(grazing.count > 0, "0.1 mm in: a collision {grazing:?}");
}

/// Indexed roughing deeper than the tool reaches: at each angle and level only where the shank
/// and the holder clear the stock round the cut by 1 mm, the rest left and said (Mar's impeller
/// on a 24 mm bar, roughed to Z 0 with a 3.175 x 12 tool: 6845 moves with the holder up to
/// 6.7 mm in the bar). The finned hub on a 14 mm bar, roughed at 4 angles to Z 2 with a
/// 2 x 8 mm tool: no collision and no near miss, deeper than Z 7 where it clears and pays.
#[test]
fn indexed_roughing_goes_no_deeper_than_the_tool_reaches() {
    let text = r#"
schema_version = "0.2"
name = "deep indexed roughing"

[[models]]
id = "part"
name = "finned_hub.stl"
kind = "mesh"
file = "finned_hub.stl"
axis = "x"
translate = [-30.0, 0.0, 0.0]

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-metal-2x8"

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
tools = [1]

[setups.stock]
shape = "cylinder"
radius = 14.0
length = 40.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false
chuck = 8.0

[[setups.operations]]
id = "op1"
name = "Indexed roughing"
type = "rough3d"
tool = 1
index_a = 0.0
x_range = [-30.0, 0.0]
y_range = [-14.0, 14.0]
stepover = 0.8
sample = 0.5
step_down = 1.5
floor = 2.0
leave_z = 0.2
leave_xy = 0.2
tolerance = 0.05
pattern = "offset"
index_count = 4
feed = 500.0
plunge_feed = 150.0

[[setups.outputs]]
name = "deep"
title = "deep"
reset_a = false
operations = ["op1"]
"#;
    let dir = root().join("tests/fixtures");
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    let m = builtin_machine("makera-z1-4axis").unwrap();
    let low = |tps: &[marcam::Toolpath]| {
        marcam::sim::segments(tps)
            .iter()
            .filter(|g| !g.rapid && g.index_a.is_some())
            .map(|g| g.to[2])
            .fold(f64::INFINITY, f64::min)
    };
    let said = |tps: &[marcam::Toolpath]| {
        tps[0]
            .notes
            .iter()
            .filter(|w| w.contains("below Z 7.00 only where the shank"))
            .count()
    };
    // (and the verifier's: the deep pass's links, lifted for the holder, came down into the cut
    // after them at the feed, "Z descends at 298 mm/min" nine times)
    let verified = |tps: &[marcam::Toolpath]| {
        tps.iter()
            .flat_map(|tp| {
                marcam::verify_gcode(&marcam::post(tp, &m.post), &marcam::limits_for(tp, &m.post))
            })
            .map(|i| format!("{i:?}"))
            .collect::<Vec<_>>()
    };
    // (each angle first as deep as the shank clears the highest stock anywhere, Z 7.00, as
    // before; then deeper, region by region, where it clears the stock round it, and, with a
    // roughing after it, takes the stock quicker than that would; the rest left and said) as it
    // is: no region here quicker, the deep pass nothing (no turn of A for it, nothing said of
    // its moves)
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let rep = &collision_check(&job, &tps, &m.post).unwrap()[0];
    assert_eq!((rep.count, rep.near), (0, 0), "{rep:?}");
    assert_eq!(verified(&tps), Vec::<String>::new());
    assert_eq!(said(&tps), 4, "{:?}", tps[0].notes);
    assert!((low(&tps) - 7.2).abs() < 1e-6, "lowest cut Z {}", low(&tps));
    assert!(
        !tps[0].notes.iter().any(|w| w.contains("plunge")),
        "{:?}",
        tps[0].notes
    );
    // every region the holder allows kept (no threshold): deeper than Z 7, clear
    let tps = marcam::with_deep_min_rate(0.0, || plan_with_mesh(&job, mesh.as_ref()).unwrap());
    let rep = &collision_check(&job, &tps, &m.post).unwrap()[0];
    assert_eq!((rep.count, rep.near), (0, 0), "{rep:?}");
    assert_eq!(verified(&tps), Vec::<String>::new());
    assert_eq!(said(&tps), 4, "{:?}", tps[0].notes);
    let lowest = low(&tps);
    assert!(
        lowest < 7.0 - 1e-6,
        "lowest cut Z {lowest}: the deep pass cut"
    );
    let segs = marcam::sim::segments(&tps);
    // and the 1 mm kept, seen in 3D (no radial map): every pose of every move, the shank and
    // the holder 0.9 mm wider and lower, none of the stock in them as the moves before left it
    let body = marcam::collision::ToolBody::of(job.tool(1).unwrap());
    let m = 0.9;
    let holder = marcam::dexel::ToolSolid {
        radius: body.holder_radius + m,
        ball: false,
        height: body.holder_length,
        cone: 0.0,
        tip: 0.0,
    };
    let shank = marcam::dexel::ToolSolid {
        radius: body.shank_radius + m,
        ball: false,
        height: body.stickout - body.flute_length + m,
        cone: 0.0,
        tip: 0.0,
    };
    let mut dx = marcam::dexel::Dexel::bar(job.stock.radius, job.stock.length, 0.2);
    let mut touching = 0;
    for (k, s) in segs.iter().enumerate() {
        for (tip, d) in marcam::dexel::seg_poses(s, 0.25) {
            let at = |l: f64| [0, 1, 2].map(|i| tip[i] + d[i] * l);
            // (both wholly outside the bar: nothing to touch)
            let r = |p: [f64; 3]| p[1].hypot(p[2]);
            if r(at(body.flute_length - m)) > job.stock.radius + body.shank_radius + m {
                continue;
            }
            if dx.inside(&holder, at(body.stickout - m), d) > 0.0
                || dx.inside(&shank, at(body.flute_length - m), d) > 0.0
            {
                touching += 1;
                break;
            }
        }
        marcam::dexel::replay(
            &mut dx,
            &segs[k..k + 1],
            &|t| marcam::left3d::solid(&job, t),
            0.25,
            0.0,
        );
    }
    assert_eq!(
        touching, 0,
        "moves with the shank or the holder within {m} mm of the stock"
    );
}

#[test]
fn a_knurl_on_a_bar_not_turned_down_comes_in_from_the_bar() {
    // (the knob's part replaced: its profile turning gone, the knurl on the Ø25 bar) its
    // grooves came in by rapids to the knurl's body (Ø20 + 0.5 mm), 6 mm into the bar, 13 of
    // them through it on the 3D stock. From the bar now, and said
    let mut job = load("examples/knob/knob.job.json");
    job.programs.retain(|p| p.name == "knob_2_knurl");
    let tps = plan_with_mesh(&job, None).unwrap();
    let sim = marcam::simulate_job(&job, &tps, None, 0.25, 180, 0.05).unwrap();
    let hits: usize = sim.programs.iter().map(|p| p.1.rapid_hits.len()).sum();
    assert_eq!(hits, 0, "rapids through the bar");
    assert!(
        tps[0]
            .notes
            .iter()
            .any(|w| w.contains("above the knurl's body")),
        "{:?}",
        tps[0].notes
    );
    // turned first (the whole knob): its knurl as it was, its rapids clear too
    let job = load("examples/knob/knob.job.json");
    let tps = plan_with_mesh(&job, None).unwrap();
    assert!(
        !tps[1]
            .notes
            .iter()
            .any(|w| w.contains("above the knurl's body")),
        "{:?}",
        tps[1].notes
    );
    let sim = marcam::simulate_job(&job, &tps, None, 0.25, 180, 0.05).unwrap();
    assert_eq!(
        sim.programs
            .iter()
            .map(|p| p.1.rapid_hits.len())
            .sum::<usize>(),
        0
    );
}

/// A slot along a bar 10 mm round, the tool (3.175 flat, its shank as wide, 5 mm of flutes) at
/// each of `depths` (radii) in turn.
fn slot(depths: &[f64], plunge: bool) -> marcam::collision::CollisionReport {
    let job = Job::from_json(
        r#"{"schema_version": "0.1", "name": "slot", "stock": {"radius": 10, "length": 30},
            "clearance": 3, "spindle_rpm": 12000, "part": {},
            "tools": [{"number": 1, "description": "f", "kind": "flat", "diameter": 3.175,
                "flute_length": 5, "stickout": 20}],
            "programs": []}"#,
    )
    .unwrap();
    let mut moves = vec![
        Move::Operation {
            id: 0,
            kind: "slot".into(),
            arcs: None,
            cycle: None,
            verbatim: None,
            verbatim_at: None,
            on_stock_from: None,
        },
        Move::ToolChange {
            tool: 1,
            rpm: 12000,
        },
        Move::Rapid {
            x: None,
            r: Some(13.0),
            a: None,
        },
        Move::Rapid {
            x: Some(5.0),
            r: None,
            a: Some(0.0),
        },
    ];
    for &r in depths {
        let x = if plunge { -15.0 } else { 5.0 };
        moves.push(Move::Rapid {
            x: Some(x),
            r: None,
            a: None,
        });
        moves.push(Move::Plunge { r, feed: 60.0 });
        // (in small moves: a tenth of a mm each)
        for k in 0..if plunge { 0 } else { 200 } {
            moves.push(Move::Cut {
                x: 5.0 - 0.1 * k as f64,
                r,
                a: 0.0,
                feed: 300.0,
                plunge_cap: 60.0,
            });
        }
        moves.push(Move::Rapid {
            x: None,
            r: Some(13.0),
            a: None,
        });
    }
    let tp = marcam::Toolpath {
        name: "p".into(),
        title: "p".into(),
        tool: None,
        notes: vec![],
        note_ops: Vec::new(),
        reset_a: false,
        safe_r: 13.0,
        reliefs: Vec::new(),
        passes: Vec::new(),
        moves,
        origin_comment: None,
        plunge_limit: None,
        ramp_angle: None,
        post: None,
    };
    let m = builtin_machine("makera-z1-4axis").unwrap();
    collision_check(&job, &[tp], &m.post).unwrap().remove(0)
}

#[test]
fn a_cut_above_the_flutes_is_a_collision_and_a_deep_slot_in_steps_is_not() {
    // 8 mm at once with 5 mm of flutes: the shank, as wide as the cut, in the cut
    let deep = slot(&[2.0], false);
    assert!(deep.count > 0);
    assert!(
        deep.collisions
            .iter()
            .all(|c| c.contact == Contact::AboveFlutes),
        "{deep:?}"
    );
    let n = deep.needs[0].flute_length.unwrap();
    assert!((7.7..8.2).contains(&n), "{n}");
    // the same slot 2 mm a pass: every pass is the flutes'; its walls, the shank beside them
    // with no room, a near miss
    let steps = slot(&[8.0, 6.0, 4.0, 2.0], false);
    assert_eq!(steps.count, 0, "{:?}", steps.collisions.first());
    assert!(steps.near > 0, "{steps:?}");
    // 4 mm: the flutes' all the way, with room
    let shallow = slot(&[6.0], false);
    assert_eq!((shallow.count, shallow.near), (0, 0), "{shallow:?}");
    // a plunge 8 mm down: the flutes went through all of it before the shank came
    let plunge = slot(&[2.0], true);
    assert_eq!(plunge.count, 0, "{:?}", plunge.collisions.first());
}

#[test]
fn a_tapered_shank_is_a_cone_above_the_flutes() {
    // (Mar's 2 x 6 ball: 3.5 mm of taper to its 3.175 shank) 6 mm up: 1 mm round; 9.5: 1.5875
    let b = ToolBody::of(&Tool {
        flute_length: Some(6.0),
        shank_diameter: Some(3.175),
        shank_taper: Some(3.5),
        stickout: Some(20.0),
        ..Tool::new(1, "t", ToolShape::Ball { diameter: 2.0 })
    });
    let parts = b.shank_parts();
    assert!(parts[0].0 == 6.0 && parts[0].2 < 1.05, "{parts:?}");
    let last = parts[parts.len() - 1];
    assert!((last.0 - 9.5).abs() < 1e-9 && last.1 == 20.0 && last.2 == 3.175 / 2.0);
    assert!(parts
        .windows(2)
        .all(|w| (w[0].1 - w[1].0).abs() < 1e-9 && w[0].2 <= w[1].2));
    // beside a wall 1.3 mm off the axis: met where the cone is as wide, 1.8 mm up it
    let sb = StockBox {
        min: [1.3, -20.0, -10.0],
        max: [40.0, 20.0, 0.0],
    };
    let hm = Heightmap3::new(&sb, 0.02);
    assert!(contact_block(&hm, 0.0, [0.0, 0.0, -7.6], &b).is_none());
    let (c, d) = contact_block(&hm, 0.0, [0.0, 0.0, -8.0], &b).unwrap();
    assert!(c == Contact::Shank && (0.1..0.5).contains(&d), "{d}");
}

/// (the marcam skill's bushing, 12-07: `marcam run` said the holder and shank were clear and
/// `marcam simulate` said "HOLDER/SHANK COLLISION: 90 move(s), deepest 0.477 mm" at x 0.999,
/// r 6.03, a 0) A bar of radius 12.5 from X -60 to its front at X0, roughed to the part's
/// radius 12 near the front; a 2 mm ball finishing past the front, its tip at r 6.03: its 1/8 in
/// shank starts at r 12.03, above the part. The simulation's grid reaches past X0, and it read
/// the bar's radius there, beyond the bar's front.
#[test]
fn nothing_past_the_bar_s_front_reaches_the_shank() {
    let stock = marcam::job::Stock {
        radius: 12.5,
        length: 60.0,
        section: None,
    };
    let grid = Grid::new(-63.0, 3.0, 0.1, 360);
    let mut map = RadialMap::of_stock(grid, &stock);
    // nothing past either end of the bar
    for i in 0..grid.nx {
        let x = grid.x(i);
        let want = if (-60.0..=0.0).contains(&x) {
            12.5
        } else {
            0.0
        };
        assert_eq!(map.at(i, 0), want, "x {x}");
    }
    // the front 3 mm roughed down to the part
    for i in 0..grid.nx {
        if grid.x(i) > -3.0 {
            for j in 0..grid.na {
                let r = &mut map.r[i * grid.na + j];
                *r = r.min(12.0);
            }
        }
    }
    let ball = ToolBody::of(&Tool {
        flute_length: Some(6.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    });
    let bar = (12.5, -60.0, 0.0);
    assert_eq!(
        contact_radial(&map, bar, [0.999, 0.0, 6.03], 0.0, &ball),
        None
    );
    // (the tip 0.53 mm lower, its shank down to r 11.5 beside the part: a collision)
    let (c, d) = contact_radial(&map, bar, [0.999, 0.0, 5.5], 0.0, &ball).unwrap();
    assert_eq!(c, Contact::Shank);
    assert!((d - 0.5).abs() < 0.05, "{d}");
}
