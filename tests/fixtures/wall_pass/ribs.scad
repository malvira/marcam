// Survey item 51 test part (rotary pocket walls; the same bar as item 17's 5 mm ribs): a bar 20 across, 40 long, on the turning axis
// (X 0 to -40), with a groove all round 3 deep, 16 wide (X -12 to -28), and four straight ribs
// across it 5 wide at 45, 135, 225 and 315 degrees: four pockets round the bar. A rotary pocket
// over the whole turn joins its unrolled level at A 0, in the middle of a pocket.
$fn = 180;
rotate([0, -90, 0]) {
    difference() {
        cylinder(r = 10, h = 40);
        translate([0, 0, 12]) difference() {
            cylinder(r = 11, h = 16);
            cylinder(r = 7, h = 16);
        }
    }
    for (k = [0:3]) rotate(45 + 90 * k) translate([0, -2.5, 12]) cube([10, 5, 16]);
}
