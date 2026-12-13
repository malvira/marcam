// (probe, not committed) where the cast's compile lands: in the link (compileAsync) or at its first draw
export async function run() {
  const { ExactStock, castTarget } = await import("../gpu/exact.js");
  const v = window.__marcam.state.three, THREE = v.THREE, r = v.renderer, gl = r.getContext(), cam = v.camera;
  const data = () => ({ count: 0, pieces: new Float32Array(16), nodes: new Float32Array(12), prims: new Float32Array(4), tools: [[1, 0, 0, 0]], stock: { lo: [-1, -1, -1], hi: [0, 1, 1], planes: [[-1, 0, 0, 1], [1, 0, 0, 0]], round: [[0, 0, 0], [1, 0, 0], 1], frames: [], base: 0 } });
  const mk = (n, single = false) => {
    const s = new ExactStock(THREE, data(), () => [0, 0, 0]);
    s.lights(v.scene);
    s.mesh.visible = true;
    s.mesh.frustumCulled = false;
    const m = s.mesh.material, key = m.customProgramCacheKey;
    m.defines = { ...(m.defines || {}), P3X: n };
    m.customProgramCacheKey = () => key() + "-p3x" + n;
    if (single) {
      // (its point and normal not outputs: one target, as ANGLE's link builds for)
      const before = m.onBeforeCompile;
      m.onBeforeCompile = (sh, r2) => { before.call(m, sh, r2); sh.fragmentShader = sh.fragmentShader.replace(/layout\(location = [12]\) out highp vec4 (\w+);/g, "highp vec4 $1;"); };
    }
    m.needsUpdate = true;
    return s;
  };
  const fence = () => new Promise((done) => { const f = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0); gl.flush(); const t = performance.now(); const p = () => (gl.getSyncParameter(f, gl.SYNC_STATUS) === gl.SIGNALED || performance.now() - t > 60000 ? (gl.deleteSync(f), done()) : setTimeout(p, 20)); p(); });
  const draw = async (s, rt) => { const t = performance.now(); const prev = r.getRenderTarget(), auto = r.autoClear; r.autoClear = false; r.setRenderTarget(rt); r.render(s.scene, cam); r.setRenderTarget(prev); r.autoClear = auto; const js = performance.now() - t; await fence(); return [Math.round(js), Math.round(performance.now() - t)]; };
  const rt = castTarget(THREE, 1, 1);
  const out = {};
  // E1: linked first, for its own target, then drawn
  let s = mk(1), t = performance.now();
  r.setRenderTarget(rt); let p = r.compileAsync(s.scene, cam); r.setRenderTarget(null); await p;
  out.e1 = { link: Math.round(performance.now() - t), draw: await draw(s, rt), again: await draw(s, rt) };
  // E2: drawn with no link before
  s = mk(2);
  out.e2 = { draw: await draw(s, rt), again: await draw(s, rt) };
  if (0) {
  // E3: linked for the screen (no target), drawn into its target
  s = mk(3); t = performance.now();
  p = r.compileAsync(s.scene, cam); await p;
  out.e3 = { link: Math.round(performance.now() - t), draw: await draw(s, rt) };
  // E4: linked, then waited 6 s more, then drawn
  s = mk(4); t = performance.now();
  r.setRenderTarget(rt); p = r.compileAsync(s.scene, cam); r.setRenderTarget(null); await p;
  const l4 = Math.round(performance.now() - t);
  await new Promise((d) => setTimeout(d, 6000));
  out.e4 = { link: l4, draw: await draw(s, rt) };
  }
  // E5: one output only, linked for a one-colour target, then drawn into it
  {
    const one = new THREE.WebGLRenderTarget(1, 1, { type: THREE.FloatType, depthBuffer: true });
    s = mk(5, true); t = performance.now();
    r.setRenderTarget(one); p = r.compileAsync(s.scene, cam); r.setRenderTarget(null); await p;
    out.e5 = { link: Math.round(performance.now() - t), draw: await draw(s, one), again: await draw(s, one) };
  }
  out.gl = gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info").UNMASKED_RENDERER_WEBGL);
  out.parallel = !!gl.getExtension("KHR_parallel_shader_compile");
  return JSON.stringify(out);
}
