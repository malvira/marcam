//! left3d starts from the project's stock (2026-12-12): a stock from a file was ignored and the
//! measure began from a round bar, so between the blades of 26f's ruled-blades part (its stock
//! the part 0.3 mm over each face) it read about 5 mm left: the bar's gaps.

use marcam::job::Profile;
use marcam::Mesh;

/// A box `y` either side of the X axis, from `z0` to `z1` up, over X -20..0, faces out.
fn fin(y: f64, z0: f64, z1: f64) -> Mesh {
    let c = |i: usize| -> [f64; 3] {
        [
            if i & 1 == 0 { -20.0 } else { 0.0 },
            if i & 2 == 0 { -y } else { y },
            if i & 4 == 0 { z0 } else { z1 },
        ]
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut m = Mesh::default();
    for q in quads {
        m.triangles.push([c(q[0]), c(q[1]), c(q[2])]);
        m.triangles.push([c(q[0]), c(q[2]), c(q[3])]);
    }
    m
}

/// A hub of radius `r` over X -20..0 with a fin `half` thick either side out to radius `tip`.
fn finned(r: f64, half: f64, tip: f64) -> Mesh {
    let hub = Mesh::revolve(
        &Profile {
            points: vec![[0.0, 0.0], [0.0, r], [-20.0, r], [-20.0, 0.0]],
            beyond_front: None,
        },
        360,
    );
    let volume: f64 = hub
        .triangles
        .iter()
        .map(|[a, b, c]| {
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    let mut m = fin(half, r - 1.0, tip);
    m.triangles
        .extend(
            hub.triangles
                .into_iter()
                .map(|[a, b, c]| if volume < 0.0 { [a, c, b] } else { [a, b, c] }),
        );
    m
}

#[test]
fn left3d_starts_from_a_stock_from_a_file() {
    let text = r#"
schema_version = "0.2"
name = "fin"
models = []
outputs = []

[[tools]]
number = 1
library = "makera-starter"
tool = "ball-metal-2x6"

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = []
operations = []
outputs = []
spindle_rpm = 12000
tools = [1]

[setups.stock]
shape = "cylinder"
radius = 15.5
length = 20.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false
"#;
    let libs = marcam::profiles::builtin_libraries();
    let mut job = marcam::project::jobs_from_any_with(text, &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    // the part: a hub of 5 with a fin 3 thick out to 15; the stock: the same 0.3 mm over
    let part = finned(5.0, 1.5, 15.0);
    marcam::carry::file_stock(&mut job, finned(5.3, 1.8, 15.3)).unwrap();
    // (nothing cut: what is left is the stock's 0.3 over the part; from the round bar, round
    // the hub the bar's 10 mm)
    let l = marcam::left3d::left_in_3d(&job, &[], &part, 0.2, 1.0);
    assert!(l.points > 1000, "{l:?}");
    let most = l.max_left.max(l.max_unreachable);
    assert!(
        most > 0.25 && most < 0.4,
        "most left {most} ({} points)",
        l.points
    );
}
