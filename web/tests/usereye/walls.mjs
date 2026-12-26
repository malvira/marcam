// usereye: facing the walls (fileLines): flowline, its Y offset, both blade sides, a fillet pencil
// pass, blade edges wrapped, wall and adaptive finishing facing the walls.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { RESULT_TEXT, S, SLACK, check, clean, click, key, read, root, shot, type, url, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled } = shared;
  // (Mar: "a huge improvement to flowline") the finned hub on the 4th axis, a rotary flowline on both
  // blade sides: "Face the walls" in its form, on; Y varies along the passes (X, Y, Z and A together in
  // the G-code); off, one Y a side; clean both ways
  // (every file's tab picked in turn: the verifier's and the gouge check's lines)
  const fileLines = async () => {
    const lines = [];
    for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
      await sleep(800);
      lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`)));
    }
    return lines;
  };
  if (want("flowline facing the walls")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary flowline added", 60000);
    const id = await read(`${jobOps}[0].id`);
    // (added, it is selected, its form open: a click on it would close it)
    if (!(await where("#opForm [data-seg-for=sides]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [data-seg-for=sides]"), "Blade sides in its form", 20000);
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].sides === 'both'`), "both sides", 20000).catch(() => {});
    await settled();
    const box = await read("(() => { const e = document.querySelector('#opForm [name=follow_walls]'); return e ? { label: e.closest('label')?.textContent.trim().slice(0, 40), on: e.checked } : null; })()");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    // the G-code's Y words on feed moves: how many different, and the verifier's line
    const ys = async () => {
      await planned();
      const r = await read(`JSON.stringify((() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); const y = new Set(); let feed = false; for (const l of g.split(String.fromCharCode(10))) { if (/^G0+(?![0-9])| G0 /.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; const m = l.match(/Y(-?[0-9.]+)/); if (m && feed) y.add(Math.abs(+m[1]).toFixed(2)); } return { n: y.size, verifier: ${RESULT_TEXT}.split(String.fromCharCode(10)).find((l) => /^Verifier/.test(l)) || '', gouge: /GOUGE/.test(${RESULT_TEXT}) }; })())`);
      const o = JSON.parse(r);
      o.lines = await fileLines();
      o.verifier = o.lines.filter((l) => /^Verifier/.test(l)).join(' | ');
      o.gouge = o.lines.some((l) => /GOUGE:/.test(l));
      return o;
    };
    const follow = await ys();
    await shot("flowline_facing_walls");
    if (box) {
      await click("#opForm [name=follow_walls]");
      await waitFor(() => read(`${jobOps}[0].follow_walls === false`), "Face the walls off", 20000).catch(() => {});
    }
    const fixed = await ys();
    check("rotary flowline on blade sides: \"Face the walls\" in its form, on", !!box && box.on, JSON.stringify(box));
    check("facing the walls, Y varies along the passes; off, one Y a side; verified clean both ways",
      follow.n > 20 && fixed.n <= 2 && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(follow.verifier) && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(fixed.verifier) && !follow.gouge && !fixed.gouge, JSON.stringify({ follow, fixed }));
    await clean("flowline facing the walls");
  }
  // (Mar: "'face the walls' doesn't seem to vary Y": with a Y offset typed it was silently off, only
  // Y2.000 and Y-2.000 in the G-code) the finned hub, a rotary flowline on both blade sides, its Y
  // offset typed 2, Face the walls on: Y varies along the passes from there; verified clean
  if (want("flowline facing the walls from a typed Y offset")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary flowline added", 60000);
    const id = await read(`${jobOps}[0].id`);
    if (!(await where("#opForm [data-seg-for=sides]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [data-seg-for=sides]"), "Blade sides in its form", 20000);
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].sides === 'both'`), "both sides", 20000).catch(() => {});
    await settled();
    await read("document.querySelector('#opForm [name=y_offset]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm input[name=y_offset]");
    await key("a", 2);
    await type("2");
    await key("Tab");
    await waitFor(() => read(`${jobOps}[0].y_offset === 2`), "Y offset 2", 20000).catch(() => {});
    const box = await read("(() => { const e = document.querySelector('#opForm [name=follow_walls]'); return e ? { on: e.checked } : null; })()");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const r = JSON.parse(await read("JSON.stringify((() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); const y = new Set(); let feed = false; for (const l of g.split(String.fromCharCode(10))) { if (/^G0+(?![0-9])| G0 /.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; const m = l.match(/Y(-?[0-9.]+)/); if (m && feed) y.add(Math.abs(+m[1]).toFixed(2)); } return { n: y.size, typed: JSON.parse(document.getElementById('job').value).setups[0].operations[0].y_offset }; })())"));
    r.lines = await fileLines();
    // (the verifier's line and any cut into the part: in the warnings and errors bar under the views)
    r.verifier = await read("[...document.querySelectorAll('#issuesList .issues')].map((e) => e.textContent.trim()).join(' | ')");
    r.gouge = r.lines.some((l) => /GOUGE:/.test(l)) || (await read("!!document.getElementById('gougeErrors')"));
    await shot("flowline_facing_walls_typed_offset");
    check("rotary flowline on blade sides, Y offset typed 2, Face the walls on: Y varies along the passes; verified clean",
      !!box && box.on && r.typed === 2 && r.n > 20 && /^Verifier: 0 issues/.test(r.verifier) && !r.gouge, JSON.stringify({ box, r }));
    await clean("flowline facing the walls from a typed Y offset");
  }
  // (Mar: "flowline finishing with both offsets looks pretty good but it leaves a gap in the
  // middle") the finned hub, a rotary flowline on both blade sides, its Y offset typed 4: the two
  // sides' passes meet in the middle of each channel's floor (from the G-code: the ball's centre
  // round the axis, A and its turn off the A it is under, on the floor at the middle X: no gap
  // wider than a stepover and a half, but across the fins); verified clean
  if (want("flowline both blade sides meet in the middle")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary flowline added", 60000);
    const id = await read(`${jobOps}[0].id`);
    if (!(await where("#opForm [data-seg-for=sides]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [data-seg-for=sides]"), "Blade sides in its form", 20000);
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].sides === 'both'`), "both sides", 20000).catch(() => {});
    await settled();
    await read("document.querySelector('#opForm [name=y_offset]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm input[name=y_offset]");
    await key("a", 2);
    await type("4");
    await key("Tab");
    await waitFor(() => read(`${jobOps}[0].y_offset === 4`), "Y offset 4", 20000).catch(() => {});
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const r = JSON.parse(await read(`JSON.stringify((() => {
      const op = ${jobOps}[0], ball = 3.175 / 2, nl = String.fromCharCode(10);
      const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(nl);
      const st = { X: 0, Y: 0, Z: 0, A: 0 }; let feed = false; const pts = [];
      for (const l of g.split(nl)) {
        if (/^G0+(?![0-9])| G0 /.test(l)) feed = false;
        if (/^G0*1(?![0-9])/.test(l)) feed = true;
        let moved = false;
        for (const k of 'XYZA') { const m = l.match(new RegExp(k + '(-?[0-9.]+)')); if (m) { st[k] = +m[1]; moved = true; } }
        if (feed && moved) pts.push({ x: st.X.toFixed(3), q: ((st.A + Math.atan2(st.Y, st.Z + ball) * 180 / Math.PI) % 360 + 360) % 360, rad: Math.hypot(st.Y, st.Z + ball) });
      }
      if (!pts.length) return { n: 0 };
      const rmin = Math.min(...pts.map((p) => p.rad));
      const floor = pts.filter((p) => p.rad < rmin + 0.2);
      const by = {}; for (const p of floor) (by[p.x] = by[p.x] || []).push(p.q);
      const xs = Object.keys(by).sort((a, b) => a - b).filter((x) => by[x].length > 8);
      const x = xs[Math.floor(xs.length / 2)];
      const qs = (by[x] || []).sort((a, b) => a - b);
      let widest = 0;
      qs.forEach((q, i) => { const d = ((qs[(i + 1) % qs.length] - q) % 360 + 360) % 360; if (d < 30) widest = Math.max(widest, d); });
      return { n: qs.length, x, widest: +widest.toFixed(2), step: +(op.stepover_mm / (rmin) * 180 / Math.PI).toFixed(2), typed: op.y_offset };
    })())`));
    r.lines = await fileLines();
    // (the verifier's line and any cut into the part: in the warnings and errors bar under the views)
    r.verifier = await read("[...document.querySelectorAll('#issuesList .issues')].map((e) => e.textContent.trim()).join(' | ')");
    r.gouge = r.lines.some((l) => /GOUGE:/.test(l)) || (await read("!!document.getElementById('gougeErrors')"));
    await shot("flowline_both_sides_meet");
    check("rotary flowline on both blade sides, Y offset typed 4: the sides' passes meet in the middle of the floor; verified clean",
      r.typed === 4 && r.n > 8 && r.widest > 0 && r.widest < 1.5 * r.step && /^Verifier: 0 issues/.test(r.verifier) && !r.gouge, JSON.stringify(r));
    await clean("flowline both blade sides meet in the middle");
  }
  // (Mar's #16) the finned hub on the 4th axis, a rotary flowline on both blade sides: "Fillet pencil
  // pass" in its form, on; on, more feed moves (a pass along each blade's foot, A and Y together) than
  // off; verified clean both ways
  if (want("fillet pencil pass")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary flowline added", 60000);
    const id = await read(`${jobOps}[0].id`);
    // (added, it is selected, its form open: a click on it would close it)
    if (!(await where("#opForm [data-seg-for=sides]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [data-seg-for=sides]"), "Blade sides in its form", 20000);
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].sides === 'both'`), "both sides", 20000).catch(() => {});
    await settled();
    const box = await read("(() => { const e = document.querySelector('#opForm [name=fillet_pencil]'); return e ? { label: e.closest('label')?.textContent.trim().slice(0, 40), on: e.checked } : null; })()");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    // the G-code's feed lines, and the verifier's line
    const feeds = async () => {
      await planned();
      const r = await read(`JSON.stringify((() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); let n = 0, feed = false; for (const l of g.split(String.fromCharCode(10))) { if (/^G0+(?![0-9])/.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; if (feed && /[XYZA]-?[0-9.]/.test(l)) n++; } return { n, verifier: ${RESULT_TEXT}.split(String.fromCharCode(10)).find((l) => /^Verifier/.test(l)) || '', gouge: /GOUGE/.test(${RESULT_TEXT}) }; })())`);
      const o = JSON.parse(r);
      o.lines = await fileLines();
      o.verifier = o.lines.filter((l) => /^Verifier/.test(l)).join(' | ');
      o.gouge = o.lines.some((l) => /GOUGE:/.test(l));
      return o;
    };
    const on = await feeds();
    await shot("fillet_pencil_pass");
    if (box) {
      await click("#opForm [name=fillet_pencil]");
      await waitFor(() => read(`${jobOps}[0].fillet_pencil === false`), "the pencil pass off", 20000).catch(() => {});
    }
    const off = await feeds();
    // (survey item 8) Fillet pencil finds: foot at first; the pencil on again, rolling_ball: planned
    // again, more feed moves than without it, clean
    if (box) {
      await click("#opForm [name=fillet_pencil]");
      await waitFor(() => read(`${jobOps}[0].fillet_pencil !== false`), "the pencil pass on", 20000).catch(() => {});
    }
    const ff = await read("(() => { const e = document.querySelector('#opForm [name=fillet_find]'); return e ? { value: e.value, options: [...e.options].map((o) => o.textContent.trim()) } : null; })()");
    await read("(() => { const e = document.querySelector('#opForm [name=fillet_find]'); if (!e) return false; e.scrollIntoView({ block: 'center' }); e.value = 'rolling_ball'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].fillet_find === 'rolling_ball'`), "rolling ball", 20000).catch(() => {});
    const ball = await feeds();
    await shot("fillet_pencil_rolling_ball");
    check("Fillet pencil finds: in its form, foot or rolling_ball, foot at first; rolling_ball: a pencil pass (more feed moves than without), clean",
      !!ff && ff.value === "foot" && ff.options.join() === "foot,rolling_ball" && ball.n > off.n + 20 && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(ball.verifier) && !ball.gouge, JSON.stringify({ ff, ball }));
    check("rotary flowline on blade sides: \"Fillet pencil pass\" in its form, on", !!box && box.on, JSON.stringify(box));
    check("with the pencil pass, more feed moves (along the blades' feet) than without; verified clean both ways",
      on.n > off.n + 20 && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(on.verifier) && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(off.verifier) && !on.gouge && !off.gouge, JSON.stringify({ on, off }));
    await clean("fillet pencil pass");
  }
  // (Mar's #17) a hub whose fins end short of its ends, on the 4th axis, a rotary flowline on both
  // blade sides: "Wrap the blade edges" in its form, on; on, more feed moves (round each fin's ends)
  // than off; verified clean both ways
  if (want("blade edges wrapped")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "short_fin_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary flowline added", 60000);
    const id = await read(`${jobOps}[0].id`);
    // (added, it is selected, its form open: a click on it would close it)
    if (!(await where("#opForm [data-seg-for=sides]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [data-seg-for=sides]"), "Blade sides in its form", 20000);
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].sides === 'both'`), "both sides", 20000).catch(() => {});
    await settled();
    const box = await read("(() => { const e = document.querySelector('#opForm [name=edge_wrap]'); return e ? { label: e.closest('label')?.textContent.trim().slice(0, 40), on: e.checked } : null; })()");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    // the G-code's feed lines, and the verifier's line
    const feeds = async () => {
      await planned();
      const r = await read(`JSON.stringify((() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); let n = 0, feed = false; for (const l of g.split(String.fromCharCode(10))) { if (/^G0+(?![0-9])/.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; if (feed && /[XYZA]-?[0-9.]/.test(l)) n++; } return { n, verifier: ${RESULT_TEXT}.split(String.fromCharCode(10)).find((l) => /^Verifier/.test(l)) || '', gouge: /GOUGE/.test(${RESULT_TEXT}) }; })())`);
      const o = JSON.parse(r);
      o.lines = await fileLines();
      o.verifier = o.lines.filter((l) => /^Verifier/.test(l)).join(' | ');
      o.gouge = o.lines.some((l) => /GOUGE:/.test(l));
      return o;
    };
    const on = await feeds();
    await shot("blade_edges_wrapped");
    if (box) {
      await click("#opForm [name=edge_wrap]");
      await waitFor(() => read(`${jobOps}[0].edge_wrap === false`), "the wrap off", 20000).catch(() => {});
    }
    const off = await feeds();
    check("rotary flowline on blade sides: \"Wrap the blade edges\" in its form, on", !!box && box.on, JSON.stringify(box));
    check("with the wrap, more feed moves (round the fins' ends) than without; verified clean both ways",
      on.n > off.n + 20 && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(on.verifier) && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(off.verifier) && !on.gouge && !off.gouge, JSON.stringify({ on, off }));
    await clean("blade edges wrapped");
  }
  // (Mar's #14: wall finishing as flowline, facing the walls) the finned hub on the 4th axis, a rotary
  // wall finishing: "Face the walls" in its form, on; Y varies along the passes (X, Y, Z and A together
  // in the G-code); off, the tool over the axis; clean both ways
  if (want("wall finishing facing the walls")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_wall'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary wall finishing added", 60000);
    const id = await read(`${jobOps}[0].id`);
    if (!(await where("#opForm [name=follow_walls]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [name=follow_walls]"), "Face the walls in its form", 20000).catch(() => {});
    const box = await read("(() => { const e = document.querySelector('#opForm [name=follow_walls]'); return e ? { label: e.closest('label')?.textContent.trim().slice(0, 40), on: e.checked } : null; })()");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    // the G-code's Y words on feed moves: how many different, and the verifier's line
    const ys = async () => {
      await planned();
      const r = await read(`JSON.stringify((() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); const y = new Set(); let feed = false; for (const l of g.split(String.fromCharCode(10))) { if (/^G0+(?![0-9])| G0 /.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; const m = l.match(/Y(-?[0-9.]+)/); if (m && feed) y.add(Math.abs(+m[1]).toFixed(2)); } return { n: y.size, gcodeLines: g.split(String.fromCharCode(10)).length, verifier: ${RESULT_TEXT}.split(String.fromCharCode(10)).find((l) => /^Verifier/.test(l)) || '', gouge: /GOUGE/.test(${RESULT_TEXT}) }; })())`);
      const o = JSON.parse(r);
      o.lines = await fileLines();
      o.verifier = o.lines.filter((l) => /^Verifier/.test(l)).join(' | ');
      o.gouge = o.lines.some((l) => /GOUGE:/.test(l));
      return o;
    };
    const follow = await ys();
    await shot("wall_facing_walls");
    if (box) {
      await click("#opForm [name=follow_walls]");
      await waitFor(() => read(`${jobOps}[0].follow_walls === false`), "Face the walls off", 20000).catch(() => {});
    }
    const fixed = await ys();
    check("rotary wall finishing: \"Face the walls\" in its form, on", !!box && box.on, JSON.stringify(box));
    // (Mar: "fix the facing move count": a level swung 30 degrees and back a degree at a time, some
    // ten times the upright tool's lines)
    check("wall finishing facing the walls: no more than 3 times the G-code lines of the upright tool's", follow.gcodeLines > 100 && follow.gcodeLines <= 3 * fixed.gcodeLines, JSON.stringify({ faced: follow.gcodeLines, upright: fixed.gcodeLines }));
    check("wall finishing facing the walls, Y varies along the passes; off, over the axis; verified clean both ways",
      follow.n > 20 && fixed.n <= 1 && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(follow.verifier) && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(fixed.verifier) && !follow.gouge && !fixed.gouge, JSON.stringify({ follow, fixed }));
    await clean("wall finishing facing the walls");
  }
  if (want("adaptive finish facing the walls")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_adaptive_finish'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary adaptive finishing added", 60000);
    const id = await read(`${jobOps}[0].id`);
    if (!(await where("#opForm [name=follow_walls]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [name=follow_walls]"), "Face the walls in its form", 20000).catch(() => {});
    const box = await read("(() => { const e = document.querySelector('#opForm [name=follow_walls]'); return e ? { label: e.closest('label')?.textContent.trim().slice(0, 40), on: e.checked } : null; })()");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    // the G-code's Y words on feed moves: how many different, and the verifier's line
    const ys = async () => {
      await planned();
      const r = await read(`JSON.stringify((() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); const y = new Set(); let feed = false; for (const l of g.split(String.fromCharCode(10))) { if (/^G0+(?![0-9])| G0 /.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; const m = l.match(/Y(-?[0-9.]+)/); if (m && feed) y.add(Math.abs(+m[1]).toFixed(2)); } return { n: y.size, most: Math.max(0, ...[...y].map(Number)), verifier: ${RESULT_TEXT}.split(String.fromCharCode(10)).find((l) => /^Verifier/.test(l)) || '', gouge: /GOUGE/.test(${RESULT_TEXT}) }; })())`);
      const o = JSON.parse(r);
      o.lines = await fileLines();
      o.verifier = o.lines.filter((l) => /^Verifier/.test(l)).join(' | ');
      o.gouge = o.lines.some((l) => /GOUGE:/.test(l));
      return o;
    };
    const follow = await ys();
    await shot("adaptive_facing_walls");
    if (box) {
      await click("#opForm [name=follow_walls]");
      await waitFor(() => read(`${jobOps}[0].follow_walls === false`), "Face the walls off", 20000).catch(() => {});
    }
    const fixed = await ys();
    check("rotary adaptive finishing: \"Face the walls\" in its form, on", !!box && box.on, JSON.stringify(box));
    // (off, the tool off the axis at most the ball's radius, 1.5875; facing the walls, beyond it)
    check("adaptive finish facing the walls, Y varies along the steep levels beyond the ball's radius; off, within it; verified clean both ways",
      follow.n > 20 && follow.most > 2 && fixed.most <= 1.6 && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(follow.verifier) && /^Verifier[^|]*: 0 issues[^|]*( \| Verifier[^|]*: 0 issues[^|]*)*$/.test(fixed.verifier) && !follow.gouge && !fixed.gouge, JSON.stringify({ follow, fixed }));
    await clean("adaptive finish facing the walls");
  }
}
