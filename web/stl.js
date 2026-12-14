// STL files: binary ones written, ASCII ones read. An ASCII STL's triangles, read a piece at a time: the text of a whole file is never made at
// once (a 140 MB file is 140 million characters), and how far it has got is said as it goes.
// Used by the page's STL worker (stl-worker.js), off the main thread, and by parseStl for a
// small file. No DOM: node's tests import it as it is.

const PIECE = 8 << 20; // bytes read at a time (cut at the end of a line)
const NL = 10;

/**
 * The vertices of ASCII STL `bytes` (a Uint8Array), as 9 floats a triangle. `progress(f)`, if
 * given, is called with the share read (0..1) after each piece. Throws, saying which line,
 * where a vertex's coordinates are not numbers; and when there are no complete triangles.
 */
export function parseAsciiStl(bytes, progress) {
  const dec = new TextDecoder();
  // (about 45 bytes a vertex line in the smallest files: grown when that is not enough)
  let out = new Float32Array(Math.max(9, Math.ceil(bytes.length / 45 / 9) * 9));
  let n = 0, line = 1;
  const re = /vertex[ \t]+(\S+)[ \t]+(\S+)[ \t]+(\S+)/g;
  for (let at = 0; at < bytes.length; ) {
    let end = Math.min(bytes.length, at + PIECE);
    if (end < bytes.length) {
      // (to the end of a line: a vertex is never split between pieces)
      const nl = bytes.lastIndexOf(NL, end - 1);
      if (nl >= at) end = nl + 1;
      else end = bytes.indexOf(NL, end) + 1 || bytes.length;
    }
    const text = dec.decode(bytes.subarray(at, end));
    re.lastIndex = 0;
    for (let m; (m = re.exec(text)); ) {
      const x = +m[1], y = +m[2], z = +m[3];
      if (!(Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z))) {
        line += count(text, 0, m.index);
        throw new Error(`line ${line}: a vertex that is not three numbers ("${m[0].slice(0, 60)}")`);
      }
      if (n + 3 > out.length) {
        const more = new Float32Array(Math.ceil((out.length * 1.5) / 9) * 9 + 9);
        more.set(out);
        out = more;
      }
      out[n++] = x;
      out[n++] = y;
      out[n++] = z;
    }
    line += count(text, 0, text.length);
    at = end;
    progress?.(at / bytes.length);
  }
  if (!n || n % 9) throw new Error("this ASCII STL has no complete triangles (facets of three vertices)");
  return n === out.length ? out : out.slice(0, n);
}

/** Newlines in `s` from `a` to `b`. */
function count(s, a, b) {
  let k = 0;
  for (let i = s.indexOf("\n", a); i >= 0 && i < b; i = s.indexOf("\n", i + 1)) k++;
  return k;
}

/** Whether `bytes` is an ASCII STL rather than a binary one (whose size matches its count). */
export function isAsciiStl(bytes) {
  if (bytes.length >= 84) {
    const n = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(80, true);
    if (n > 0 && 84 + 50 * n === bytes.length) return false;
  }
  return new TextDecoder().decode(bytes.subarray(0, Math.min(bytes.length, 512))).trimStart().startsWith("solid");
}

/** Binary STL bytes of triangles (9 floats each), with normals. */
export function encodeStl(tris, header = "marcam") {
  const n = tris.length / 9;
  const out = new Uint8Array(84 + 50 * n);
  out.set(new TextEncoder().encode(header).subarray(0, 80));
  const dv = new DataView(out.buffer);
  dv.setUint32(80, n, true);
  for (let t = 0; t < n; t++) {
    const p = tris.subarray(9 * t, 9 * t + 9);
    const u = [p[3] - p[0], p[4] - p[1], p[5] - p[2]], v = [p[6] - p[0], p[7] - p[1], p[8] - p[2]];
    const nn = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const len = Math.hypot(...nn) || 1;
    const o = 84 + 50 * t;
    for (let k = 0; k < 3; k++) dv.setFloat32(o + 4 * k, nn[k] / len, true);
    for (let k = 0; k < 9; k++) dv.setFloat32(o + 12 + 4 * k, p[k], true);
  }
  return out;
}
