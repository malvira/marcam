// A part for rotary flowline's Blade tip lands and Wrap the blades' end faces (review item C4), as
// a binary STL: a hub of radius 4 round the X axis from X -26 to 0, with four upright blades 1.2 mm
// thick out to 10 mm off the axis, from X -18 to -1.5: flat on top (the lands), their front ends
// square across the axis 1.5 mm behind the hub's front. The same part as the engine's tests
// (`tests/rotary/flowline_tip_lands.rs` upright, `flowline_wrap_end_faces.rs`).

const N = 120;

/** The part's triangles: the hub (a closed prism of N sides), then each blade's box. */
export function bladeEndsTriangles() {
  const tris = [];
  const quad = (a, b, c, d) => tris.push([a, b, c], [a, c, d]);
  const r = 4;
  for (let k = 0; k < N; k++) {
    const [a0, a1] = [(2 * Math.PI * k) / N, (2 * Math.PI * (k + 1)) / N];
    const p = (x, a) => [x, r * Math.cos(a), r * Math.sin(a)];
    quad(p(-26, a0), p(-26, a1), p(0, a1), p(0, a0));
    tris.push([[-26, 0, 0], p(-26, a1), p(-26, a0)]);
    tris.push([[0, 0, 0], p(0, a0), p(0, a1)]);
  }
  for (let k = 0; k < 4; k++) {
    const [s, c] = [Math.sin((k * Math.PI) / 2), Math.cos((k * Math.PI) / 2)];
    const p = (x, y, z) => [x, y * c - z * s, y * s + z * c];
    const ring = (x) => [p(x, -0.6, 0), p(x, 0.6, 0), p(x, 0.6, 10), p(x, -0.6, 10)];
    const [a, b] = [ring(-18), ring(-1.5)];
    for (let i = 0; i < 4; i++) {
      const j = (i + 1) % 4;
      tris.push([a[i], a[j], b[j]], [a[i], b[j], b[i]]);
    }
    tris.push([a[0], a[2], a[1]], [a[0], a[3], a[2]], [b[0], b[1], b[2]], [b[0], b[2], b[3]]);
  }
  return tris;
}

/** The part as a binary STL (normals worked out on reading). */
export function bladeEndsStl() {
  const T = bladeEndsTriangles();
  const buf = Buffer.alloc(84 + 50 * T.length);
  buf.write("marcam test: blade ends", 0, "ascii");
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
 *  rotary setup, the 2 mm ball's rotary flowline on both blade sides, a Y offset of 2 mm typed (as
 *  Mar's impeller has), over the blades' front ends, `extra` on the operation. */
export function bladeEndsProject(extra = {}) {
  const project = {
    schema_version: "0.2", name: "blade ends",
    models: [{ id: "part", name: "blade_ends.stl", kind: "mesh", file: "blade_ends.stl", axis: "x" }],
    tools: [{ number: 1, description: "2 mm ball end mill, 12 mm flute", kind: "ball", diameter: 2, flute_length: 12 }],
    setups: [{ id: "setup1", name: "Rotary setup", machine: "makera-z1-4axis", clearance: 3, part: ["part"], spindle_rpm: 12000,
      stock: { shape: "cylinder", radius: 11, length: 40 }, holding: { kind: "rotary_chuck", tailstock: false },
      operations: [{ id: "op1", name: "Flowline blade sides", type: "rotary_flowline", tool: 1, x_range: [-8, 0], stepover_mm: 0.4, sample_mm: 0.4,
        wall_height: 1, span: "sector", sides: "both", y_offset: 2, feed: 600, plunge_feed: 60, ...extra }],
      outputs: [{ name: "flowline", title: "Flowline blade sides", reset_a: false, operations: ["op1"] }] }],
  };
  return { format: "marcam-project", version: 1, project, meshes: { "blade_ends.stl": bladeEndsStl().toString("base64") } };
}
