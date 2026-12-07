// Handle for marcam. Units mm. 4th axis: X is the rotary axis, front face at X0,
// the part extends to -X. Render: openscad -o handle.stl --export-format=binstl handle.scad

/* [Body] */
length = 40;          // [10:1:120]
diameter = 20;        // [4:0.5:60]
front_r = 3;          // [0.5:0.5:8] round-over of the front edge
/* [Groove] */
groove_x = 20;        // [5:0.5:60] from the front face
groove_r = 2;         // [0.5:0.25:5] radius of the round groove
groove_depth = 1.5;   // [0.2:0.1:4]

/* [Hidden] */
$fn = 128;
r = diameter / 2;

// Built from solids that do not touch the axis with an edge: rotate_extrude of a profile lying on
// the axis leaves zero-area triangles there (marcam reads them as open edges).
module body() {
  difference() {
    union() {
      translate([0, 0, -length]) cylinder(r = r, h = length - front_r);
      translate([0, 0, -front_r - 0.01]) cylinder(r = r - front_r, h = front_r + 0.01);
      translate([0, 0, -front_r]) rotate_extrude() translate([r - front_r, 0]) circle(front_r);
    }
    translate([0, 0, -groove_x]) rotate_extrude() translate([r + groove_r - groove_depth, 0]) circle(groove_r);
  }
}

rotate([0, 90, 0]) body();   // +Z goes to +X: front at X0, back at X -length
