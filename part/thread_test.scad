// Thread milling test part for marcam: a round part with a tapped hole to thread inside, or a
// round boss to thread outside standing in a recess the thread mill goes round in.
//
// All units mm. Origin (the work zero): X0 Y0 on the hole's or boss's axis, Z0 at the part's
// top; the part is below it (Z = -height .. 0).
//
// internal: a cylinder (major + 2 x margin across) with a hole at the tap drill's size
//   (major - pitch, so marcam's pick finds the size) from the top down by `depth`, blind, with
//   `floor` of material under it.
// external: a boss of the thread's major diameter, `depth` high, standing on the floor of a round
//   recess wide enough for the thread mill to go round it and come in from the side; the
//   recess in a cylinder `margin` wider all round, `floor` under the recess.
//
// Export: openscad -o thread_test_M6_internal.stl -D 'thread_size="M6"' -D 'type="internal"' thread_test.scad

/* [Thread] */
// ISO metric size
thread_size = "M6"; // [M1, M1.2, M1.4, M1.6, M2, M2.5, M3, M4, M5, M6, M8, M10, M12]
// ISO metric fine pitch instead of coarse
fine_pitch = false;
// a hole threaded inside, or a boss threaded outside
type = "internal"; // [internal, external]
// thread length: the hole's depth, or the boss's height
depth = 8; // [0.5:0.5:40]

/* [Part] */
// how much bigger the part is round the hole (or round the recess), radially
margin = 5; // [1:0.5:30]
// material under the hole (or under the recess)
floor = 2; // [0.5:0.5:10]
// external: room round the boss for the thread mill, radially (0: about 1.6 x the size + 1 mm)
recess_room = 0; // [0:0.5:40]

/* [Hidden] */
$fn = 128;
// size, coarse pitch, fine pitch (the first ISO fine)
SIZES = [
    ["M1", 1, 0.25, 0.2], ["M1.2", 1.2, 0.25, 0.2], ["M1.4", 1.4, 0.3, 0.2],
    ["M1.6", 1.6, 0.35, 0.2], ["M2", 2, 0.4, 0.25], ["M2.5", 2.5, 0.45, 0.35],
    ["M3", 3, 0.5, 0.35], ["M4", 4, 0.7, 0.5], ["M5", 5, 0.8, 0.5], ["M6", 6, 1.0, 0.75],
    ["M8", 8, 1.25, 1.0], ["M10", 10, 1.5, 1.25], ["M12", 12, 1.75, 1.25]
];
row = SIZES[search([thread_size], SIZES)[0]];
major = row[1];
pitch = fine_pitch ? row[3] : row[2];
tap_drill = major - pitch;
room = recess_room > 0 ? recess_room : 1.6 * major + 1;
height = depth + floor;

echo(str("thread_test: ", thread_size, " x ", pitch, " ", type, ", tap drill ", tap_drill,
         ", part ", type == "internal" ? major + 2 * margin : major + 2 * (room + margin),
         " across, ", height, " high"));

if (type == "internal") {
    difference() {
        translate([0, 0, -height]) cylinder(d = major + 2 * margin, h = height);
        translate([0, 0, -depth]) cylinder(d = tap_drill, h = depth + 1);
    }
} else {
    difference() {
        translate([0, 0, -height]) cylinder(d = major + 2 * (room + margin), h = height);
        // the recess round the boss
        translate([0, 0, -depth]) cylinder(d = major + 2 * room, h = depth + 1);
    }
    translate([0, 0, -depth - 0.001]) cylinder(d = major, h = depth + 0.001);
}
