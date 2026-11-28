import { gpuResets, startApp, waitFor } from "./harness.mjs";
const T0 = new Date();
const app = await startApp();
const { js, S } = app;
await S("Log.enable");
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await js("document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); true");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  console.log(await js(`await (async () => {
    const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, R = v.renderer, gl = R.getContext();
    const T = v.controls.target.clone();
    v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.015).add(T); v.controls.update(); window.__marcam.kickView?.();
    await new Promise((r) => requestAnimationFrame(r));
    const out = {};
    const rt = ex.splatRt;
    out.splatRt = rt ? { w: rt.width, h: rt.height, n: Array.isArray(rt.texture) ? rt.texture.length : 1, types: (Array.isArray(rt.texture) ? rt.texture : [rt.texture]).map((t) => t.type) } : null;
    const fb = rt && R.properties.get(rt).__webglFramebuffer;
    out.fb = !!fb;
    if (fb) { gl.bindFramebuffer(gl.FRAMEBUFFER, fb); out.status = gl.checkFramebufferStatus(gl.FRAMEBUFFER); out.err0 = gl.getError();
      const cnt = (att) => { gl.readBuffer(gl.COLOR_ATTACHMENT0 + att); const b = new Float32Array(4 * rt.width * rt.height); gl.readPixels(0, 0, rt.width, rt.height, gl.RGBA, gl.FLOAT, b); const e = gl.getError(); let n = 0; for (let k = 3; k < b.length; k += 4) if (b[k] !== 0) n++; return { e, n }; };
      out.att = [cnt(0), cnt(1)]; gl.bindFramebuffer(gl.FRAMEBUFFER, null); R.setRenderTarget(null); }
    const sm = ex.splat?.material;
    out.splatProg = sm ? { version: sm.version, progs: R.info.programs.length, hasProg: R.info.programs.some((p) => p.name === sm.type || p.cacheKey?.includes?.("splat")) } : null;
    out.splatN = ex.splatN; out.prevW = ex.prev.rt.width;
    out.drawCalls = R.info.render.calls;
    const count = () => { gl.bindFramebuffer(gl.FRAMEBUFFER, R.properties.get(rt).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT1); const b = new Float32Array(4 * rt.width * rt.height); gl.readPixels(0, 0, rt.width, rt.height, gl.RGBA, gl.FLOAT, b); let n = 0; for (let k = 3; k < b.length; k += 4) if (b[k] !== 0) n++; gl.bindFramebuffer(gl.FRAMEBUFFER, null); R.setRenderTarget(null); return n; };
    const draw = () => { R.setRenderTarget(rt); R.setClearColor(0, 0); R.clear(true, true, false); const a = R.autoClear; R.autoClear = false; R.render(ex.splatScene, v.camera); R.autoClear = a; R.setRenderTarget(null); return count(); };
    const da = gl.drawArrays.bind(gl); const dinfo = [];
    gl.drawArrays = (mode, first, count) => { gl.getError(); const prog = gl.getParameter(gl.CURRENT_PROGRAM); gl.validateProgram(prog); const att = [0, 1, 2].map((i) => gl.getFramebufferAttachmentParameter(gl.DRAW_FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.FRAMEBUFFER_ATTACHMENT_OBJECT_NAME)); att.push(gl.getFramebufferAttachmentParameter(gl.DRAW_FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.FRAMEBUFFER_ATTACHMENT_OBJECT_NAME));
      const n = gl.getProgramParameter(prog, gl.ACTIVE_UNIFORMS); const samp = []; for (let i = 0; i < n; i++) { const u = gl.getActiveUniform(prog, i); if (u.type === gl.SAMPLER_2D) { const unit = gl.getUniform(prog, gl.getUniformLocation(prog, u.name)); gl.activeTexture(gl.TEXTURE0 + unit); const t = gl.getParameter(gl.TEXTURE_BINDING_2D); samp.push([u.name, unit, att.indexOf(t)]); } }
      const st = { samp, mode, count, blend: gl.isEnabled(gl.BLEND), valid: gl.getProgramParameter(prog, gl.VALIDATE_STATUS), log: gl.getProgramInfoLog(prog).slice(0, 300), fbo: !!gl.getParameter(gl.DRAW_FRAMEBUFFER_BINDING), db: [0, 1, 2].map((i) => gl.getParameter(gl.DRAW_BUFFER0 + i)) }; da(mode, first, count); st.err = gl.getError(); dinfo.push(st); };
    out.again = draw();
    gl.drawArrays = da; out.dinfo = dinfo;
    sm.depthTest = false; sm.needsUpdate = true; out.noDepth = draw(); sm.depthTest = true;
    const vs = sm.vertexShader; sm.vertexShader = vs.replace("gl_Position = uMVP * vec4(p.xyz, 1.0);", "gl_Position = vec4(0.0, 0.0, 0.0, 1.0);").replace("if (p.w < 0.5 || p.w > 1.5)", "if (false)"); sm.needsUpdate = true; out.forced = draw(); sm.vertexShader = vs; sm.needsUpdate = true;
    out.err = gl.getError();
    out.uniforms = { uW: sm.uniforms.uW.value, uPt: sm.uniforms.uPt.value, mvp: sm.uniforms.uMVP.value.elements.slice(0, 4).map((x) => +x.toFixed(3)) };
    out.posTex = !!ex.splat?.material.uniforms.tP.value, out.tCTex = !!ex.splat?.material.uniforms.tC.value;
    return JSON.stringify(out);
  })()`));
  console.log("gpu resets:", gpuResets(T0));
  for (const e of app.events.filter((e) => e.method === "Log.entryAdded")) console.log("LOG", e.params.entry.level, e.params.entry.text.slice(0, 400));
  for (const e of app.events.filter((e) => e.method === "Runtime.consoleAPICalled" && /error|warn/.test(e.params.type))) console.log("CONSOLE", e.params.type, (e.params.args || []).map((a) => String(a.value ?? a.description)).join(" ").slice(0, 1500));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
