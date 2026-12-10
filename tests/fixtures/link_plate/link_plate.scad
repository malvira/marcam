// Survey item 27 test part (links that stay down): a plate cut out of a 60 x 40 x 10 block
// (Z 0 at the block's top), faced 1.5 mm round a boss standing to the top, a pocket 3 mm deep
// round two islands (the boss on the square one), the outline cut round outside.
// Text engraved and V-carved on the pocket floor is the operations' own, not modelled.
module pocket() {
    difference() {
        translate([5, 5]) square([50, 30]);
        translate([15, 15]) square([7, 10]);
        polygon([[38, 12], [46, 20], [38, 28], [30, 20]]);
    }
}
union() {
    difference() {
        translate([3, 3, -6.5]) cube([54, 34, 5]);
        translate([0, 0, -4.5]) linear_extrude(4) pocket();
    }
    translate([16, 17, -1.6]) cube([5, 6, 1.6]);
}
