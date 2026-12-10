// How long the GPU's driver takes over the exact stock's programs, with parts of the cast shader
// stubbed out (exact_compile.mjs): each variant's programs built and drawn once, as the stand-in
// stock is at load, timed (the build, then each program's first draw: cast, moved samples, holes).
import { ExactStock, CAST } from "../gpu/exact.js";

/** CAST with the body of the function named `name` replaced by `body`. */
function stub(src, name, body) {
  const re = new RegExp("^[a-zA-Z0-9_ ]* " + name + "[(]", "m");
  const m = re.exec(src);
  if (!m) throw new Error(`no ${name}`);
  let i = src.indexOf("{", src.indexOf(")", m.index)), depth = 0, j = i;
  for (; j < src.length; j++) {
    if (src[j] === "{") depth++;
    else if (src[j] === "}" && --depth === 0) break;
  }
  return src.slice(0, i) + "{ " + body + " }" + src.slice(j + 1);
}

export const VARIANTS = {
  full: (s) => s,
  holes: (s) => stub(s, "exHolds", "return 1.0;"),
  stretch: (s) => stub(s, "exStretch", "t1 = 0.0; n1 = vec3(0.0); return false;"),
  holdsStraight: (s) => stub(s, "exHoldsStraight", "return false;"),
  sdTool: (s) => stub(s, "exSdTool", "return 1.0;"),
  leftAt: (s) => stub(s, "exLeftAt", "return 1.0;"),
  overPart: (s) => stub(s, "exOverPart", "return false;"),
  take: (s) => stub(s, "exTake", ""),
  ok: (s) => stub(s, "exOk", "return true;"),
  through: (s) => stub(s, "exThrough", "return t;"),
  all: (s) => ["exHolds:return 1.0;", "exStretch:t1 = 0.0; n1 = vec3(0.0); return false;", "exLeftAt:return 1.0;", "exOverPart:return false;", "exTake:", "exOk:return true;", "exThrough:return t;"].reduce((a, x) => stub(a, x.split(":")[0], x.slice(x.indexOf(":") + 1)), s),
};

export async function run(names) {
  const v = window.__marcam.state.three;
  await ExactStock.warm;
  const out = {};
  for (const name of names) {
    const src = VARIANTS[name](CAST);
    const one = new Float32Array(16);
    const st = new ExactStock(v.THREE, { count: 0, pieces: one, nodes: new Float32Array(12), prims: new Float32Array(4), tools: [[1, 0, 0, 0]], stock: { lo: [-1, -1, -1], hi: [0, 1, 1], planes: [[-1, 0, 0, 1], [1, 0, 0, 0]], round: [[0, 0, 0], [1, 0, 0], 1], frames: [], base: 0 } }, () => [0, 0, 0]);
    for (const m of [st.mesh.material, st.matReuse, st.matHoles]) {
      const orig = m.onBeforeCompile, key = m.customProgramCacheKey();
      m.onBeforeCompile = (sh) => {
        orig(sh);
        sh.fragmentShader = sh.fragmentShader.replace(CAST, src);
      };
      m.customProgramCacheKey = () => `${key}-probe-${name}`;
    }
    const b0 = (window.__marcam.exactBuildLog || []).length, w0 = (window.__marcam.exactWarmLog || []).length;
    const t = performance.now();
    await st.compile(v.renderer, v.camera, v.scene);
    out[name] = { ms: Math.round(performance.now() - t), lines: src.split("\n").length, build: window.__marcam.exactBuildLog[b0]?.ms, draws: window.__marcam.exactWarmLog[w0]?.times };
    console.log("exact_compile", name, JSON.stringify(out[name]));
  }
  return out;
}
