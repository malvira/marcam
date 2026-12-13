// One SolidCraft design (see solidcraft.js), off the main thread, kept open: the STEP module
// (pkg/marcam_sc.wasm, compiled by the page) holds the design between builds, so a value
// changed again recomputes only the features it reaches. Messages: { id, kind: "open", module,
// bytes, seed (crypto.getRandomValues) } / { id, kind: "params" } / { id, kind: "build", request }; each answered
// { id, info, stl? } or { id, error }.

const enc = new TextEncoder(), dec = new TextDecoder();
let x = null;

function put(bytes) {
  const p = x.ms_alloc(bytes.length);
  new Uint8Array(x.memory.buffer, p, bytes.length).set(bytes);
  return p;
}
const result = () => JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.ms_result_ptr(), x.ms_result_len())));
// (the module's error: its typed detail, { kind, message, parameter?, failures? })
const failed = (info) => info.detail || { kind: "other", message: info.error };

self.onmessage = async ({ data }) => {
  const { id, kind } = data;
  try {
    if (kind === "open") {
      if (!x) x = (await WebAssembly.instantiate(data.module, {})).exports;
      // (new object ids: the module asks for random bytes only from this seed)
      const s = put(data.seed);
      x.ms_seed(s, data.seed.length, Date.now());
      x.ms_free(s, data.seed.length);
      const p = put(data.bytes);
      let ok;
      try {
        ok = x.ms_sc_open(p, data.bytes.length);
      } finally {
        x.ms_free(p, data.bytes.length);
      }
      const info = result();
      if (!ok) return self.postMessage({ id, error: failed(info) });
      return self.postMessage({ id, info });
    }
    if (!x) return self.postMessage({ id, error: { kind: "other", message: "the design is not open" } });
    if (kind === "params") {
      const ok = x.ms_sc_params();
      const info = result();
      return self.postMessage(ok ? { id, info } : { id, error: failed(info) });
    }
    if (kind === "build") {
      const req = enc.encode(JSON.stringify(data.request));
      const p = put(req);
      let ok;
      try {
        ok = x.ms_sc_build(p, req.length);
      } finally {
        x.ms_free(p, req.length);
      }
      const info = result();
      if (!ok) return self.postMessage({ id, error: failed(info) });
      const stl = new Uint8Array(x.memory.buffer, x.ms_stl_ptr(), x.ms_stl_len()).slice();
      return self.postMessage({ id, info, stl }, [stl.buffer]);
    }
    self.postMessage({ id, error: { kind: "other", message: `unknown request ${kind}` } });
  } catch (e) {
    // (a trap: the module's state is lost, the next open starts again)
    x = null;
    self.postMessage({ id, error: { kind: "other", message: `SolidCraft stopped: ${e?.message || e}` } });
  }
};
