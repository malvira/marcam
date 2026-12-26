// A part for Two-sided tolerance (review item C5), as a binary STL: a square bar 10 mm across along
// the X axis from X -20 to 0. Round a flat the ball's tip goes out to (5 + r) / cos(φ) - r, convex in
// A, so a move along a ring between two points 10 degrees apart stands off the flat in its middle
// (0.023 mm from the flat's middle to 10 degrees off it, with a 2 mm ball): unset, the moves are
// left so; with the option they are split until they are within the tolerance. The same part as the
// engine's test (`tests/rotary/two_sided_tolerance.rs`).

/** The part's triangles: a box from X -20 to 0, Y and Z -5 to 5, wound outward. */
export function squareBarTriangles() {
  const [x0, x1, h] = [-20, 0, 5];
  const c = (i) => [i & 1 ? x1 : x0, i & 2 ? h : -h, i & 4 ? h : -h];
  const faces = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
  const tris = [];
  for (const f of faces) tris.push([c(f[0]), c(f[1]), c(f[2])], [c(f[0]), c(f[2]), c(f[3])]);
  return tris;
}

/** The part as a binary STL (normals worked out on reading). */
export function squareBarStl() {
  const T = squareBarTriangles();
  const buf = Buffer.alloc(84 + 50 * T.length);
  buf.write("marcam test: square bar", 0, "ascii");
  buf.writeUInt32LE(T.length, 80);
  let o = 84;
  for (const t of T) {
    o += 12;
    for (const q of t) for (const v of q) (buf.writeFloatLE(v, o), (o += 4));
    o += 2;
  }
  return buf;
}

/** A project of it (the bundle a person opens: `format: "marcam-project"`, the STL inside): a
 *  rotary setup, the 2 mm ball's rotary parallel in rings 2 mm apart over X -15 to -5, its points
 *  10 degrees apart round the axis, no smoothing, `extra` on the operation. */
export function squareBarProject(extra = {}) {
  const project = {
    schema_version: "0.2", name: "square bar",
    models: [{ id: "part", name: "square_bar.stl", kind: "mesh", file: "square_bar.stl", axis: "x" }],
    tools: [{ number: 1, description: "2 mm ball end mill, 12 mm flute", kind: "ball", diameter: 2, flute_length: 12 }],
    setups: [{ id: "setup1", name: "Rotary setup", machine: "makera-z1-4axis", clearance: 3, part: ["part"], spindle_rpm: 12000,
      stock: { shape: "cylinder", radius: 8, length: 24 }, holding: { kind: "rotary_chuck", tailstock: false },
      operations: [{ id: "op1", name: "Rings round the flats", type: "rotary_parallel", tool: 1, pattern: "circular", x_range: [-15, -5], stepover_mm: 2,
        sample_deg: 10, tolerance: 0.005, smoothing: 0, feed: 600, plunge_feed: 100, ...extra }],
      outputs: [{ name: "rings", title: "Rings round the flats", reset_a: false, operations: ["op1"] }] }],
  };
  return { format: "marcam-project", version: 1, project, meshes: { "square_bar.stl": squareBarStl().toString("base64") } };
}
