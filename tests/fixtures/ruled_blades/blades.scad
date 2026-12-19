// Ruled blades (survey item 26, flank cutting): a hub of radius 10 along X, 40 long, with four
// blades 3 mm thick out to radius 20, twisted `twist` degrees (10) along their length (a twisted
// extrusion: at every X each blade face is a straight line from the hub to the tip, so the
// side of a flat end mill lies along it). `thick` 3.6 is the stock (0.3 over each face).
thick = 3;
twist = 10;
$fn = 90;
// (on the bar's frame: X0 the front face, the part toward -X)
translate([-40, 0, 0]) rotate([0, 90, 0]) rotate([0, 0, 0])
linear_extrude(height = 40, twist = twist, slices = 160)
union() {
    circle(r = 10);
    for (k = [0 : 3]) rotate(k * 90) translate([0, -thick / 2]) square([20, thick]);
}
