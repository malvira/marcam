//! (Mar: "need a way to have stock be defined by a mesh or an openscad") a setup's stock from a
//! file: its box is the setup's block (in a vise) or bar (on the 4th axis), placed as in its file,
//! centred on the part or at its lowest corner, turned and moved; and the file itself is the
//! stock the setup starts from (sampled as a carried cut piece is).

use marcam::carry::Carried;
use marcam::job::{MeshSource, Profile, Turn};
use marcam::project::{jobs_from_any_with, Project, StockDef, StockPlace};
use marcam::Mesh;
use std::path::Path;

const PLATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/plate");
const KNOB: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/knob/knob_indexed.marcam.toml"
);

fn plate() -> Project {
    let text = std::fs::read_to_string(Path::new(PLATE).join("plate.marcam.toml")).unwrap();
    Project::from_json_any(&text).unwrap().0
}

/// A casting 60 x 40 x 10, its right half 3 lower (X 30 to 60), its corner at `at`.
fn casting(at: [f64; 3]) -> Vec<u8> {
    let (nx, ny) = (60, 40);
    let top: Vec<f64> = (0..nx * ny)
        .map(|k| if k % nx < 30 { at[2] } else { at[2] - 3.0 })
        .collect();
    let bot = vec![at[2] - 10.0; nx * ny];
    marcam::carry_mesh::to_stl(
        &marcam::carry_mesh::block_mesh(at[0], at[1], 1.0, nx, ny, &top, &bot),
        "casting",
    )
}

/// The jobs of `p`, its files: the example's own, and the stock's (`stock`, as `blank.stl`).
fn jobs(p: &Project, dir: &str, stock: &[u8]) -> Vec<(String, marcam::job::Job)> {
    let text = serde_json::to_string(p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let meshes = |src: &MeshSource| {
        if src.file == "blank.stl" {
            src.mesh(stock).ok()
        } else {
            src.load(Path::new(dir)).ok()
        }
    };
    jobs_from_any_with(&text, &libs, &meshes).unwrap()
}

fn file(place: StockPlace, turn: Turn, offset: [f64; 3]) -> StockDef {
    StockDef::File {
        file: "blank.stl".into(),
        name: String::new(),
        place,
        turn,
        offset,
        min: [0.0; 3],
        max: [0.0; 3],
    }
}

#[test]
fn a_casting_in_the_vise_is_the_block_the_setup_starts_from() {
    let mut p = plate();
    p.setups[0].stock = file(StockPlace::AsInFile, Turn::None, [0.0; 3]);
    let js = jobs(&p, PLATE, &casting([0.0, 0.0, 0.0]));
    let job = &js[0].1;
    let sb = job.stock_box.expect("a block");
    assert_eq!((sb.min, sb.max), ([0.0, 0.0, -10.0], [60.0, 40.0, 0.0]));
    // the jaws grip it as a block (3 mm of its 10)
    assert_eq!(job.jaws, Some(3.0));
    // its top as cast: 0 on the left half, 3 lower on the right
    let Some(Carried::Block {
        x0,
        y0,
        cell,
        nx,
        top,
        ..
    }) = job.carried.as_deref()
    else {
        panic!("the file as the stock: {:?}", job.carried.is_some());
    };
    let at = |x: f64, y: f64| {
        let (i, j) = (((x - x0) / cell) as usize, ((y - y0) / cell) as usize);
        top[j * nx + i]
    };
    assert!(at(15.0, 20.0).abs() < 0.05, "{}", at(15.0, 20.0));
    assert!((at(45.0, 20.0) + 3.0).abs() < 0.05, "{}", at(45.0, 20.0));
    // planned from it, every operation
    let mesh = marcam::load_mesh(job, Path::new(PLATE)).unwrap();
    let tps = marcam::plan_with_mesh(job, mesh.as_ref()).unwrap();
    assert!(!tps.is_empty());
}

#[test]
fn placed_by_the_part_turned_and_moved() {
    let mut p = plate();
    let libs = marcam::profiles::builtin_libraries();
    let part = p.setup_job(&p.setups[0], &libs).unwrap();
    let pm = marcam::load_mesh(&part, Path::new(PLATE)).unwrap().unwrap();
    let (pl, ph) = pm.bounds().unwrap();
    // a casting drawn far away (its corner at X 200)
    let far = casting([200.0, 50.0, 5.0]);
    let mut boxed = |stock: StockDef| {
        p.setups[0].stock = stock;
        let sb = jobs(&p, PLATE, &far)[0].1.stock_box.unwrap();
        (sb.min, sb.max)
    };
    let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
    // as in its file: where it was drawn
    let (lo, hi) = boxed(file(StockPlace::AsInFile, Turn::None, [0.0; 3]));
    assert!(
        close(lo, [200.0, 50.0, -5.0]) && close(hi, [260.0, 90.0, 5.0]),
        "{lo:?} {hi:?}"
    );
    // centred on the part
    let (lo, hi) = boxed(file(StockPlace::Centred, Turn::None, [0.0; 3]));
    let mid = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]));
    assert!(
        close(mid(lo, hi), mid(pl, ph)),
        "{lo:?} {hi:?} round {pl:?} {ph:?}"
    );
    // at the part's lowest corner, then moved 1 mm down
    let (lo, _) = boxed(file(StockPlace::LowestCorner, Turn::None, [0.0, 0.0, -1.0]));
    assert!(close(lo, [pl[0], pl[1], pl[2] - 1.0]), "{lo:?} {pl:?}");
    // turned over (about X): the same box, its low half now on the right's other side
    p.setups[0].stock = file(StockPlace::LowestCorner, Turn::X180, [0.0; 3]);
    let js = jobs(&p, PLATE, &far);
    let sb = js[0].1.stock_box.unwrap();
    assert!(close(sb.min, pl), "{:?}", sb.min);
    // (turned over about X: its bottom up, the step now on its underside)
    let Some(Carried::Block {
        x0,
        y0,
        cell,
        nx,
        top,
        bot,
        ..
    }) = js[0].1.carried.as_deref()
    else {
        panic!("sampled");
    };
    let k = |x: f64, y: f64| (((y - y0) / cell) as usize) * nx + ((x - x0) / cell) as usize;
    let (left, right) = (k(pl[0] + 15.0, pl[1] + 20.0), k(pl[0] + 45.0, pl[1] + 20.0));
    assert!(
        (top[left] - top[right]).abs() < 0.05,
        "a flat top: {} {}",
        top[left],
        top[right]
    );
    assert!(
        (bot[right] - bot[left] - 3.0).abs() < 0.05,
        "the step below: {} {}",
        bot[left],
        bot[right]
    );
}

#[test]
fn a_stepped_blank_on_the_4th_axis_is_the_bar_it_starts_from() {
    let (mut p, _) = Project::from_json_any(&std::fs::read_to_string(KNOB).unwrap()).unwrap();
    // Ø24 at the back (X -40 to -20), Ø16 at the front (to X0)
    let blank = Mesh::revolve(
        &Profile {
            points: vec![[-40.0, 12.0], [-20.0, 12.0], [-20.0, 8.0], [0.0, 8.0]],
            beyond_front: None,
        }
        .normalized()
        .unwrap(),
        360,
    )
    .to_stl();
    p.setups[0].stock = file(StockPlace::AsInFile, Turn::None, [0.0; 3]);
    let js = jobs(&p, "", &blank);
    let job = &js[0].1;
    assert!(job.stock_box.is_none());
    assert!(
        (job.stock.radius - 12.0).abs() < 0.05,
        "{}",
        job.stock.radius
    );
    assert_eq!(job.stock_x, Some([-40.0, 0.0]));
    let Some(Carried::Bar(m)) = job.carried.as_deref() else {
        panic!("a bar");
    };
    let r = |x: f64| {
        let i = ((x - m.grid.x0) / m.grid.dx) as usize;
        m.r[i * m.grid.na..(i + 1) * m.grid.na]
            .iter()
            .fold(0.0f32, |a, &b| a.max(b)) as f64
    };
    assert!(
        (r(-10.0) - 8.0).abs() < 0.1 && (r(-30.0) - 12.0).abs() < 0.1,
        "{} {}",
        r(-10.0),
        r(-30.0)
    );
}

#[test]
fn a_stock_from_a_file_is_saved_and_read_back() {
    let mut p = plate();
    p.setups[0].stock = StockDef::File {
        file: "blank.stl".into(),
        name: String::new(),
        place: StockPlace::Centred,
        turn: Turn::Y180,
        offset: [1.0, 2.0, 3.0],
        min: [0.0, 0.0, -10.0],
        max: [60.0, 40.0, 0.0],
    };
    let toml = marcam::project_file::project_to_toml(&p).unwrap();
    let (back, _) =
        Project::from_json_any(&marcam::project_file::to_json_text(&toml).unwrap()).unwrap();
    assert_eq!(back.setups[0].stock, p.setups[0].stock);
    // and the box kept for when the file is not at hand: the frame the page draws
    let libs = marcam::profiles::builtin_libraries();
    let job = back.setup_job(&back.setups[0], &libs).unwrap();
    let sb = job.stock_box.unwrap();
    assert_eq!((sb.min, sb.max), ([0.0, 0.0, -10.0], [60.0, 40.0, 0.0]));
    // a file not given: said so
    let text = serde_json::to_string(&p).unwrap();
    let e = jobs_from_any_with(&text, &libs, &|src: &MeshSource| {
        (src.file != "blank.stl")
            .then(|| src.load(Path::new(PLATE)).ok())
            .flatten()
    })
    .unwrap_err();
    assert!(e.contains("blank.stl") && e.contains("not given"), "{e}");
}
