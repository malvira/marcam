// An ASCII STL read off the main thread (see stl.js): the page sends its bytes, and is told
// how far it has got, then given the part as a binary STL (its bytes moved, not copied) and its
// triangle count, or the reason it could not be read.
import { encodeStl, parseAsciiStl } from "./stl.js";

self.onmessage = ({ data: { bytes, name } }) => {
  try {
    let said = 0;
    const tris = parseAsciiStl(bytes, (f) => {
      if (f - said >= 0.02 || f === 1) {
        said = f;
        self.postMessage({ progress: f });
      }
    });
    const stl = encodeStl(tris, `marcam: ${name || "part"}`);
    self.postMessage({ stl, triangles: tris.length / 9 }, [stl.buffer]);
  } catch (e) {
    self.postMessage({ error: e.message || String(e) });
  }
};
