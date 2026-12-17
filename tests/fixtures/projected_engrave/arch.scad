// Survey item 44 test part (engraving projected onto a curved face): a 60 x 30 block (X 0 Y 0
// at its corner) whose top is a cylinder of radius 60 along Y: Z 0 at X 30, falling to about
// Z -8.04 at its ends; its bottom at Z -20.
$fn = 360;
intersection() {
    translate([0, 0, -20]) cube([60, 30, 20]);
    translate([30, 0, -60]) rotate([-90, 0, 0]) cylinder(r = 60, h = 30);
}
