// usereye: planning: operations paused, toolpaths drawn as planned, the playback's outline, rotary
// adaptive finish painted and its x range, the release, chuck fields, rotary rest finishing, a tapered
// ball, progress, replans.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { capWait, sleep, waitFor } from "../harness.mjs";
import { B, RESULT_TEXT, S, SLACK, VISIBLE, appAsIs, appUp, arg, check, clean, click, key, knobUp, nextStep, partDrawn, png,
  read, root, shot, shots, stockToggleOn, type, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled, typeInto } = shared;

  // ---------------------------------------------------------------- operations paused
  // (Mar: "clicking on the toolpath generation wait circle should pause it with a little pause
  // symbol. that lets you pick geos and fiddle with settings without triggering regens"; "new ops
  // should start paused"; "adding a new operation is triggering a full regen") the app as it is
  // (no test knob): the plate example planned; an operation added with Add operation: a pause mark
  // on its badge (two bars, seen in the pixels), nothing planned, no other badge being planned;
  // its setting typed: still nothing planned; its mark clicked: one plan, that operation alone
  // planned. Then an operation's tick clicked: paused, the ones after it waiting; its setting
  // typed: nothing planned; resumed: one plan. Then the wheel itself clicked while an edit is
  // planned: paused.
  if (want("operations paused")) {
    const asIs = appAsIs(url);
    await S("Page.navigate", { url: asIs });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const allPlanned = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => v === "planned") && (await read("document.body.dataset.state !== 'busy'"));
    };
    await waitFor(allPlanned, "the plate example planned", 180000 * SLACK);
    await settled();
    // the badge as drawn, 4 times over: columns inked over most of its height, in runs (a pause
    // mark: two bars; a tick: none)
    const bars = async (css, name) => {
      const r = await read(`(() => { const e = document.querySelector(${JSON.stringify(css)}); e.scrollIntoView({ block: 'nearest' }); const b = e.getBoundingClientRect(); return [b.left, b.top, b.width, b.height]; })()`);
      const sc = 4;
      const { data } = await S("Page.captureScreenshot", { format: "png", clip: { x: r[0], y: r[1], width: r[2], height: r[3], scale: sc } });
      const buf = Buffer.from(data, "base64");
      writeFileSync(join(shots, `${String(nextStep()).padStart(2, "0")}_${name}.png`), buf);
      const img = png(buf);
      const bg = img.at(0, 0);
      const inked = (x, y) => {
        const p = img.at(x, y);
        return Math.abs(p[0] - bg[0]) + Math.abs(p[1] - bg[1]) + Math.abs(p[2] - bg[2]) > 90;
      };
      const cols = [];
      for (let x = 0; x < img.w; x++) {
        let n = 0;
        for (let y = 0; y < img.h; y++) n += inked(x, y);
        cols.push(n / img.h);
      }
      let runs = 0, on = false;
      for (const f of cols) {
        if (f > 0.55 && !on) (runs++, (on = true));
        else if (f < 0.2) on = false;
      }
      return { runs, cols: cols.map((f) => Math.round(f * 9)).join("") };
    };
    const badgeOf = (id) => `#tree .tree-op[data-op="${id}"] .op-state`;
    const title = (id) => read(`document.querySelector(${JSON.stringify(badgeOf(id))})?.title || ''`);
    // (engine calls counted: the plans asked for, and the added operation's preview)
    const plans = () => read("JSON.stringify([window.__marcam.calls.planAndPost || 0, window.__marcam.calls.planPreview || 0])").then(JSON.parse);
    const dimmed = () => read("+getComputedStyle(document.getElementById('view3d')).opacity < 0.9");
    const status = () => read("document.getElementById('status').textContent");
    /** Badge states seen, and whether the page said it was planning, over `ms`. */
    const watch = async (ms) => {
      const seen = {};
      let busy = false;
      const t0 = Date.now();
      while (Date.now() - t0 < capWait(ms)) {
        for (const [k, v] of Object.entries(await states())) (seen[k] ||= new Set()).add(v);
        busy ||= await read("document.body.dataset.state === 'busy' || /Updating/.test(document.getElementById('status').textContent)");
        await sleep(100);
      }
      return { seen: Object.fromEntries(Object.entries(seen).map(([k, v]) => [k, [...v]])), busy };
    };
    const typeInto = async (css, text) => {
      await click(css);
      await key("a", 2);
      for (const ch of text) await type(ch);
      await key("Tab");
    };
    const before = Object.keys(await states());
    // ---- an operation added: paused, nothing planned
    const [a0, v0] = await plans();
    await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => /^Facing/.test(o.textContent.trim())); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "flat"), "the library", 4000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "flat");
    await waitFor(async () => Object.keys(await states()).length > before.length, "the operation added", 60000).catch(() => {});
    const added = Object.keys(await states()).find((k) => !before.includes(k));
    const w1 = await watch(4000);
    const [a1, v1] = await plans();
    const m1 = added ? await bars(badgeOf(added), "paused_new_op") : null;
    const t1 = added ? await title(added) : "";
    await shot("paused_new_op_tree");
    check(
      "an operation added: a pause mark on its badge, saying a click plans it; nothing planned, not even its preview; no other badge being planned",
      !!added && m1?.runs === 2 && /paused.*click to resume/i.test(t1) && a1 === a0 && v1 === v0 && !w1.busy && before.every((k) => !w1.seen[k]?.includes("planning")),
      JSON.stringify({ added, m1, t1, plans: a1 - a0, previews: v1 - v0, w1 }),
    );
    // its setting typed while paused: nothing planned, the field keeps it
    const fieldCss = (await where("#opForm [name=step_down]")) ? "#opForm [name=step_down]" : "#opForm [name=feed]";
    const f0 = await read(`document.querySelector('${fieldCss}')?.value`);
    const want1 = f0 === "0.5" ? "0.4" : "0.5";
    await typeInto(fieldCss, want1);
    const w2 = await watch(4000);
    const [a2, v2] = await plans();
    const kept = await read(`document.querySelector('${fieldCss}')?.value`);
    check("the paused operation's setting typed: nothing planned, the field keeps it, still paused", a2 === a0 && v2 === v0 && !w2.busy && kept === want1 && (await states())[added] === "paused", JSON.stringify({ fieldCss, kept, plans: a2 - a0, w2 }));
    // resumed: one plan, the added operation alone planned
    await click(badgeOf(added));
    const w3 = await watch(1500);
    await waitFor(allPlanned, "planned again", 120000 * SLACK).catch(() => {});
    await settled();
    const [a3] = await plans();
    const st3 = await status();
    const m3 = await bars(badgeOf(added), "resumed_new_op");
    check(
      "its pause mark clicked: planned once, the added operation alone (the others reused, never shown as being planned), every badge planned",
      a3 - a2 === 1 && /planned 1 operation\b/.test(st3) && m3.runs === 0 && (await allPlanned()) && before.every((k) => !w3.seen[k]?.includes("planning")),
      JSON.stringify({ plans: a3 - a2, st3, m3, w3 }),
    );
    // ---- an operation planned paused from its tick: the ones after it wait
    await click(badgeOf("op2"));
    await sleep(500);
    await settled();
    const p4 = await bars(badgeOf("op2"), "paused_op2");
    const s4 = await states();
    const t4 = await title("op2");
    await shot("paused_op2");
    const order = await read("JSON.parse(document.getElementById('job').value).setups[0].outputs.flatMap((o) => o.operations)");
    const after2 = order.slice(order.indexOf("op2") + 1).filter((k) => s4[k]);
    check("a planned operation's tick clicked: a pause mark in its place, the operations after it waiting on it", p4.runs === 2 && s4.op2 === "paused" && after2.length > 0 && after2.every((k) => s4[k] === "held") && /click to resume/i.test(t4), JSON.stringify({ p4, s4, t4, order }));
    await click(`#tree .tree-op[data-op="op2"] .tree-label`);
    await settled();
    const [b0] = await plans();
    const sd0 = await read("document.querySelector('#opForm [name=step_down]')?.value");
    const want2 = sd0 === "1.5" ? "1.25" : "1.5";
    await typeInto("#opForm [name=step_down]", want2);
    const w5 = await watch(4000);
    const [b1] = await plans();
    const st5 = await status();
    check("op2 paused, its step down typed: nothing planned, the field keeps it, the status says the results are without it", b1 === b0 && !w5.busy && (await read("document.querySelector('#opForm [name=step_down]')?.value")) === want2 && /without 1 paused operation and \d+ waiting/.test(st5), JSON.stringify({ plans: b1 - b0, w5, st5 }));
    await click(badgeOf("op2"));
    await waitFor(allPlanned, "planned again", 120000 * SLACK).catch(() => {});
    await settled();
    const [b2] = await plans();
    const saved = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === 'op2').step_down");
    const st6 = await status();
    check("op2 resumed: planned once with the step down typed, every badge planned, the results current", b2 - b1 === 1 && String(saved) === want2 && (await allPlanned()) && !(await dimmed()) && !/paused/.test(st6), JSON.stringify({ plans: b2 - b1, saved, st6 }));
    // ---- the wheel itself clicked while an edit is planned: paused
    await click(`#tree .tree-op[data-op="op5"] .tree-label`);
    await settled();
    const so0 = await read("document.querySelector('#opForm [name=stepover]')?.value");
    await click("#opForm [name=stepover]");
    await key("a", 2);
    for (const ch of so0 === "0.35" ? "0.4" : "0.35") await type(ch);
    let caught = false;
    const t6 = Date.now();
    while (Date.now() - t6 < 15000) {
      if ((await states()).op5 === "planning") {
        const at = await where(badgeOf("op5"));
        if (at) {
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
          await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
          await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
          caught = true;
          break;
        }
      }
      await sleep(30);
    }
    await sleep(1000);
    await settled();
    if (caught) {
      const p6 = await bars(badgeOf("op5"), "paused_wheel");
      check("the progress wheel clicked while its operation is planned: paused, a pause mark in its place", (await states()).op5 === "paused" && p6.runs === 2, JSON.stringify({ p6, s: await states() }));
      await click(badgeOf("op5"));
      await waitFor(allPlanned, "planned again", 120000 * SLACK).catch(() => {});
      await settled();
      check("resumed from the wheel's pause mark: every operation planned", await allPlanned(), JSON.stringify(await states()));
    } else console.log("      (the plan was over before the wheel could be clicked: that case not checked here)");
    await clean("operations paused");
    // (the sections after: operations added planned at once again)
    await S("Page.navigate", { url });
    await appUp();
  }
  // ---------------------------------------------------------------- toolpaths drawn as they are planned
  // (Mar: "can you draw the toolpaths as they are being generated? this would give a sense of
  // progress but also allow people to terminate generation early if parameters look bad") the
  // plate example planned; its dome finish's stepover typed finer, as a person does: while it is
  // planned, its new lines on the screen in the colour of an operation being made (pixels of the
  // view, against the view before); its progress wheel clicked: paused, the lines as far as they
  // got stay; its pause mark clicked: planned, those lines gone, the result's in their place.
  if (want("toolpaths drawn as they are planned")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const allPlanned = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => v === "planned") && (await read("document.body.dataset.state !== 'busy'"));
    };
    await waitFor(allPlanned, "the plate example planned", 180000 * SLACK);
    await settled();
    await read("window.__marcam.setView('top', {})");
    await sleep(1500);
    const vr = await viewRect();
    // (the colour an operation being made is drawn in: read from what the view draws)
    // (the dome's colour, as its swatch in the tree shows it: its lines as they come drawn in it, faint)
    const draftRgb = await read(`(() => { const h = document.querySelector('#tree .tree-op[data-op="op5"] input[type=color]').value; return [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)); })()`);
    const hs = ([r, g, b]) => {
      const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn;
      if (!d || mx < 90) return [0, 0];
      const h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
      return [(h * 60 + 360) % 360, d / mx];
    };
    const [h0] = hs(draftRgb);
    /** Pixels of the view in the dome's colour, faint (its finished lines drawn bright are not
     *  counted): its lines as they are planned. */
    const vmax = Math.max(...draftRgb);
    const draftPx = (img) => {
      let n = 0;
      for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
        for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
          // (by hue, and dimmer than the colour itself: drawn faint, over the view's background)
          const p = img.at(x, y);
          const [h, sat] = hs(p);
          if (sat > 0.35 && Math.max(...p) < 0.8 * vmax && Math.min(Math.abs(h - h0), 360 - Math.abs(h - h0)) < 12) n++;
        }
      return n;
    };
    const px0 = draftPx(await shot("partial_before"));
    await click(`#tree .tree-op[data-op="op5"] .tree-label`);
    await settled();
    // (0.03 mm: the dome planned again for about 3 s, as a person sees a slow plan)
    await click("#opForm [name=stepover]");
    await key("a", 2);
    for (const ch of "0.03") await type(ch);
    // while it is planned: its lines grow on the screen, sampled as a person looks again (from
    // what is drawn when first seen: a replan clears every toolpath first, 31ddd03, and the
    // outline's purple, the draft's hue, counted before is gone)
    const seen = [];
    let caught = false;
    const t0 = Date.now();
    while (Date.now() - t0 < capWait(60000 * SLACK)) {
      const s = await states();
      if (s.op5 === "planning" && (await read("window.__marcam.partialLines() > 0"))) {
        const n = draftPx(await shot("partial_during"));
        if (!seen.length || n > seen[seen.length - 1] + 20) seen.push(n);
        // (grown twice: its wheel clicked, the plan still going)
        if (seen.length >= 3) {
          const at = await where(`#tree .tree-op[data-op="op5"] .op-state`);
          if ((await states()).op5 === "planning" && at) {
            await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
            await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
            await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
            caught = true;
          }
          break;
        }
      } else if (s.op5 === "planned" && seen.length) break;
      await sleep(150);
    }
    check("the dome finish's stepover typed finer: while it is planned (seconds), its lines on the screen in its own colour, faint, growing as it goes (two steps at least)", seen.length >= 3 && seen[seen.length - 1] > seen[0] + 50, JSON.stringify({ px0, seen, draftRgb, batches: await read("window.__marcam.partialBatches()") }));
    if (caught) {
      await sleep(1500);
      await settled();
      const kept = draftPx(await shot("partial_paused"));
      const s = await states();
      check("its progress wheel clicked while still planned: paused, its lines as far as they got still on the screen", s.op5 === "paused" && kept > px0 + 50 && (await read("window.__marcam.partialLines() > 0")), JSON.stringify({ s, kept, px0 }));
      await click(`#tree .tree-op[data-op="op5"] .op-state`);
      await waitFor(allPlanned, "planned again", 180000 * SLACK).catch(() => {});
      await settled();
      await sleep(1000);
      const after = draftPx(await shot("partial_resumed"));
      // (the finer result itself has more lines than before: measured against what was kept)
      const left = await read("window.__marcam.partialLines()");
      check("its pause mark clicked: planned, the lines drawn as it went gone (the result's in their place)", (await allPlanned()) && left === 0 && after < kept, JSON.stringify({ after, kept, px0, left }));
    } else check("its progress wheel clicked while it was still planned (the plan not over before it grew twice)", false, JSON.stringify(seen));
    await read("document.activeElement?.blur?.(); true");
    await clean("toolpaths drawn as they are planned");
    // (the cost on a slow plan: Mar's small impeller opened and planned with its lines drawn as
    // they come, and without them (?testNoStream), twice with: its time to planned, the page's
    // long tasks meanwhile, the line objects drawn. A local fixture: skipped where it is not.)
    const impF = join(process.env.MARCAM_FIXTURES_LOCAL || join(root, "..", "fixtures-local"), "impeller-adaptive-finish.marcam");
    if (!existsSync(impF)) console.log("      (skipped: no impeller-adaptive-finish.marcam beside the checkout)");
    else {
      const timeOpen = async (u, name) => {
        await S("Page.navigate", { url: u });
        await appUp();
        await sleep(1000);
        await read("(() => { window.confirm = () => true; window.__longs = []; new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__longs.push(Math.round(e.duration)); }).observe({ type: 'longtask' }); window.__maxObjects = 0; const tick = () => { window.__maxObjects = Math.max(window.__maxObjects, window.__marcam.state.three?.groups?.partial?.children.length || 0); requestAnimationFrame(tick); }; tick(); window.__samples = []; const t0 = performance.now(); window.__sampler = setInterval(() => window.__samples.push([Math.round(performance.now() - t0), window.__marcam.partialBatches(), document.body.dataset.state, document.getElementById('status').textContent.slice(0, 60), window.__marcam.planProgress?.phase || '']), 100); return true; })()");
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        const t0 = Date.now();
        await S("DOM.setFileInputFiles", { files: [impF], nodeId });
        await sleep(3000);
        await waitFor(allPlanned, "the impeller planned", 900000 * SLACK).catch(() => {});
        const ms = Date.now() - t0;
        const longs = await read("window.__longs");
        const samples = await read("(() => { clearInterval(window.__sampler); return window.__samples; })()");
        await shot(`impeller_${name}`);
        // (while its lines come: the longest wait for the next batch; after the last one, until
        // planned, what the status line says)
        const arrivals = [];
        for (let i = 1; i < samples.length; i++) if (samples[i][1] > samples[i - 1][1]) arrivals.push(samples[i][0]);
        let gap = 0;
        for (let i = 1; i < arrivals.length; i++) gap = Math.max(gap, arrivals[i] - arrivals[i - 1]);
        // (what a person sees move: new lines, or the progress wheel stepping on, as an indexed
        // roughing's angle that cuts nothing still turns it)
        const moved = [];
        for (let i = 1; i < samples.length; i++) if (samples[i][1] > samples[i - 1][1] || (samples[i][4] && samples[i][4] !== samples[i - 1][4])) moved.push(samples[i][0]);
        let still = 0;
        const lastLine = arrivals[arrivals.length - 1] ?? 0;
        for (let i = 1; i < moved.length && moved[i] <= lastLine; i++) still = Math.max(still, moved[i] - moved[i - 1]);
        const tail = samples.filter((x) => arrivals.length && x[0] > arrivals[arrivals.length - 1] && x[2] === "busy");
        const tailSaid = [...new Set(samples.filter((x) => arrivals.length && x[0] > arrivals[arrivals.length - 1]).map((x) => `${x[2]}: ${x[3]}`))].slice(0, 6);
        return { ms, longTasks: longs.length, longMs: longs.reduce((a, b) => a + b, 0), longMax: Math.max(0, ...longs), batches: await read("window.__marcam.partialBatches()"), objects: await read("window.__maxObjects"), planned: await allPlanned(), firstLineMs: arrivals[0] ?? null, largestGapMs: gap, stillMs: still, tailBusyMs: tail.length * 100, tailSaid };
      };
      const noStream = url + (url.includes("?") ? "&" : "?") + "testNoStream";
      const on1 = await timeOpen(url, "stream_on");
      const off = await timeOpen(noStream, "stream_off");
      const on2 = await timeOpen(url, "stream_on_again");
      const on = on1.ms <= on2.ms ? on1 : on2;
      console.log(`      (the small impeller opened and planned: with the lines ${on1.ms} / ${on2.ms} ms, without ${off.ms} ms)`);
      check("the small impeller: while it is planned the view never sits still over 3 s (new lines, or its progress wheel stepping on through angles that cut nothing), and after its last lines, until it is planned, the status line says it is still at work",
        !!on1.firstLineMs && on1.stillMs <= 3000 && on1.tailSaid.every((s) => /^busy: |^done: |^ready: /.test(s)) && on1.tailSaid.some((s) => /^busy: .*(Updating|Generating)/.test(s)),
        JSON.stringify({ firstLineMs: on1.firstLineMs, largestGapMs: on1.largestGapMs, stillMs: on1.stillMs, tailBusyMs: on1.tailBusyMs, tailSaid: on1.tailSaid }));
      check("the small impeller planned with its lines drawn as they come: no slower than without (within 15% and 3 s), no more long tasks of the page (within 10 and 1 s), a handful of line objects however many batches",
        on1.planned && off.planned && on2.planned && on.ms <= off.ms * 1.15 + 3000 && on.longTasks <= off.longTasks + 10 && on.longMs <= off.longMs + 1000 && on.batches > 5 && on.objects <= 40,
        JSON.stringify({ on1, on2, off }));
    }
  }
  // (Mar: "the stock outline disappears when you start changing the stock size"; "the part disappears
  // from the view while adjusting stock") the playback's view, shown once a plan has landed, draws the
  // stock's outline as its toggle says, and the part again once the stock simulated along is turned off
  if (want("the playback's part and stock outline")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    // (the finish test's own plate, made as its wizard makes it: a vise block)
    await read(`(async () => {
      const libs = JSON.parse(localStorage.getItem('marcam.libraries') || '[]');
      const params = { ball: { library: 'my-tools', tool: 'ball-metal-2x6' }, flat: { library: 'my-tools', tool: 'spiral-o-metal-2x8' }, material: 'aluminium', rpm: 12000, feed: 500, scallops: [0.004, 0.01], feeds: [1, 1.3], over: 0 };
      const { result } = await window.__marcam.engine('wizardFinishTest', { params, machine: null, libraries: libs }, null);
      const stl = typeof result.stl === 'string' ? Uint8Array.from(atob(result.stl), (c) => c.charCodeAt(0)) : result.stl;
      await window.__marcam.project.openParsed({ project: result.project, mesh: stl, meshName: result.file, view: null }, null);
      document.getElementById('generate')?.click();
      return true;
    })()`);
    const planned = () => waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !!window.__marcam.state.result && !!window.__marcam.machining.state.open"), "planned", 600000 * SLACK).catch(() => {});
    await planned();
    await settled();
    const toggleOn = (k) => read(`document.querySelector('#viewToggles button[data-v=${k}]')?.getAttribute('aria-pressed') === 'true'`);
    const setToggle = async (k, on) => {
      if ((await toggleOn(k)) !== on) await click(`#viewToggles button[data-v=${k}]`);
      await sleep(800);
    };
    for (const [k, on] of [["part", true], ["outline", true], ["stock", false], ["left", false], ["paths", true]]) await setToggle(k, on);
    // the stock made wider than the part, typed digit by digit in the Stock line's pane
    await click("#tree .tree-setup.active [data-act=stock]");
    await sleep(800);
    // (a few mm past the part each side: its outline seen beside it; 30 mm more made a 15 minute plan, the
    // playback still being built when it was looked at)
    const wide = String(Math.round(+(await read("document.getElementById('stX').value")) + 8));
    await click("#stX");
    await key("a", 2);
    for (const ch of wide) {
      await type(ch);
      await sleep(250);
    }
    await sleep(1500);
    await planned();
    await settled();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    const vr = await viewRect();
    const differ = (a, b) => {
      let d = 0;
      for (let y = vr[1]; y < vr[1] + vr[3]; y += 3)
        for (let x = vr[0]; x < vr[0] + vr[2]; x += 3) {
          const p = a.at(x, y), q = b.at(x, y);
          if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 40) d++;
        }
      return d;
    };
    const n = Math.floor(vr[2] / 3) * Math.floor(vr[3] / 3);
    // (looked at once the view is still: the plan in, nothing planned or simulated, the playback built,
    // and two screenshots a second apart alike; full run on main: the first shot was taken while the
    // playback was still being made, its toolpath half drawn)
    const still = async (name) => {
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !window.__marcam.inFlight().length && !!window.__marcam.machining.state.open && !window.__marcam.machining.state.swapping && !window.__marcam.machining.state.busy"), "the view at rest", 600000 * SLACK).catch(() => {});
      let a = await shot(name);
      for (let k = 0; k < 8; k++) {
        await sleep(1000);
        const b = await shot(name);
        if (differ(a, b) < n * 0.0005) return b;
        a = b;
      }
      return a;
    };
    const onShot = await still("playback_outline_on");
    await setToggle("outline", false);
    const offShot = await still("playback_outline_off");
    await setToggle("outline", true);
    const backShot = await still("playback_outline_back");
    const dOff = differ(onShot, offShot), dBack = differ(onShot, backShot);
    const shownView = await read("({ open: window.__marcam.machining.state.open, playbackShown: !!window.__marcam.state.three.groups.machining?.visible, stock: document.querySelector('#tree .tree-setup.active [data-act=stock]')?.textContent.trim() })");
    check("the playback's view (a plan landed, the Stock line selected, its X typed wider than the part): the stock's outline drawn as its toggle says (off, the view changes; on, back)",
      shownView.open && shownView.playbackShown && dOff > n * 0.005 && dBack < n * 0.002, JSON.stringify({ dOff, dBack, n, shownView }));
    // the stock simulated along: Simulated stock on, the job played and paused, the controls closed,
    // Simulated stock off: the part is drawn again, and the Part toggle takes it away and brings it back
    await setToggle("stock", true);
    await settled();
    await click("#vtPlay");
    await waitFor(() => read("window.__marcam.machining.state.expanded && !!window.__marcam.machining.state.stock && !window.__marcam.machining.state.swapping && !!window.__marcam.machining.state.session"), "the playback with the stock", 300000 * SLACK).catch(() => {});
    await sleep(2500);
    if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
    await sleep(800);
    await click("#simClose");
    await sleep(1200);
    await setToggle("stock", false);
    await sleep(1500);
    const partOn = await partDrawn();
    const withPart = await shot("playback_part_after_stock");
    await setToggle("part", false);
    const withoutPart = await shot("playback_part_off");
    const partOff = await partDrawn();
    await setToggle("part", true);
    const dPart = differ(withPart, withoutPart);
    check("played with the stock simulated along, the controls closed and the stock turned off: the part is drawn, and the Part toggle takes it away and back",
      !!partOn && partOn.w > 50 && !partOff && !!(await partDrawn()) && dPart > n * 0.01, JSON.stringify({ partOn, partOff, dPart, n }));
    await clean("the playback's part and stock outline");
  }
  // (Mar: "Rotary adaptive finish gets painted surface picking (Brush/Patches/Grow) like rotary_finish")
  // the finned hub on the 4th axis, rotary adaptive finishing added: its surface tools are there; Patches,
  // a click on the part picks a patch, planned again finishing only it (fewer lines than the whole)
  if (want("rotary adaptive finish painted")) {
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_adaptive_finish'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libP = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (libP) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_adaptive_finish')"), "rotary adaptive finishing added", 60000);
    // (new operations start paused: its badge clicked, it plans)
    const opId = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_adaptive_finish').id");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${opId}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${opId}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const lines = () => read("(() => { const p = window.__marcam.state.result?.programs || []; return p.reduce((n, x) => n + (x.lines || 0), 0); })()");
    const whole = await lines();
    // (its form is open when it is selected: a click on its label then would close it)
    if (!(await read("!!document.getElementById('opForm')"))) await click(`#tree .tree-op[data-op="${opId}"] .tree-label`);
    const toolsSeen = await waitFor(() => where("#surfTools [data-surf=patches]"), "the surface tools", 30000).catch(() => null);
    if (toolsSeen) {
      await read("document.querySelector('#surfTools')?.scrollIntoView({ block: 'center' }), true");
      await click("#surfTools [data-surf=patches]");
      await sleep(1500);
    }
    const [vx, vy, vw, vh] = await viewRect();
    const at = [vx + vw * 0.5, vy + vh * 0.5];
    for (const t of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: t, x: at[0], y: at[1], button: t === "mouseMoved" ? "none" : "left", clickCount: t === "mouseMoved" ? 0 : 1 });
    await sleep(1500);
    await planned();
    // (the picks as the project keeps them: its geometry's ids)
    const faces = await read(`(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === '${opId}'); return [...(o.faces || []), ...(o.geometry || []).flatMap((g) => g.ids || [])]; })()`);
    const picked = await lines();
    await shot("rotary_adaptive_painted");
    check("rotary adaptive finishing: Brush, Patches and Grow offered; a patch clicked on the part is picked (painted) and only it is finished, fewer lines than the whole",
      !!toolsSeen && faces.some((f) => /^tri:/.test(f)) && whole > 0 && picked > 0 && picked < whole, JSON.stringify({ toolsSeen: !!toolsSeen, faces: faces.map((f) => f.slice(0, 40)), whole, picked }));
    await clean("rotary adaptive finish painted");
  }
  // (op test parts, bug 5: an X range typed on rotary adaptive finishing was said not to stick)
  // the finned hub on the 4th axis, rotary adaptive finishing added and planned, an X range typed in
  // its form as a person types it: it is in the project and the form after it is planned again,
  // saved, and opened again
  if (want("a typed x range on rotary adaptive finishing sticks")) {
    await S("Page.navigate", { url });
    await appUp();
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
      await click("button", "^Fit to part$");
      await settled();
    }
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_adaptive_finish'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_adaptive_finish')"), "rotary adaptive finishing added", 60000);
    const opId = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_adaptive_finish').id");
    if (await read(`document.querySelector('#tree .tree-op[data-op="${opId}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${opId}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const openForm = async () => {
      if (!(await read("!!document.getElementById('opForm')"))) await click(`#tree .tree-op[data-op="${opId}"] .tree-label`);
      await waitFor(() => read("!!document.getElementById('opForm')"), "its form", 30000);
      // (full-31's rerun: the field under Advanced, still folded, below the form's fold, read as
      // shown: the typing went to Advanced's title) Advanced open, the field brought into view
      await read("(() => { const d = document.getElementById('opAdvanced'); if (d) d.open = true; document.querySelector('#opForm [name=x_range]')?.scrollIntoView({ block: 'center' }); return true; })()");
      await sleep(300);
    };
    const state = () => read(`(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_adaptive_finish'); return { x: o?.x_range || null, field: document.querySelector('#opForm [name=x_range]')?.value ?? null, badge: document.querySelector('#tree .tree-op .op-state[data-state-for="' + (o?.id || '') + '"]')?.dataset.state || document.querySelector('#tree .tree-op[data-op="' + (o?.id || '') + '"] .op-state')?.dataset.state || '' }; })()`);
    await openForm();
    // (the part's length along the axis, as the view frames it)
    const span = await read("(() => { const b = window.__marcam.state.three.bounds; return [b.xmin, b.xmax]; })()");
    const typed = [span[0] + (span[1] - span[0]) * 0.3, span[0] + (span[1] - span[0]) * 0.7].map((v) => Math.round(v * 10) / 10);
    await typeInto("#opForm [name=x_range]", `${typed[0]} ${typed[1]}`);
    await sleep(1500);
    await planned();
    const same = (x) => Array.isArray(x) && x.length === 2 && Math.abs(x[0] - typed[0]) < 1e-6 && Math.abs(x[1] - typed[1]) < 1e-6;
    await openForm();
    const a = await state();
    await shot("rotary_adaptive_x_range");
    check("rotary adaptive finishing: an X range typed in its form is in the project and still in the form after it is planned again",
      same(a.x) && /^-?[0-9.]+[ ,]+-?[0-9.]+$/.test((a.field || "").trim()) && (a.field || "").trim().split(/[ ,]+/).map(Number).every((v, i) => Math.abs(v - typed[i]) < 1e-6), JSON.stringify({ typed, a }));
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-xrange-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await read("(() => { window.prompt = () => 'hub-x-range'; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectSaveAs");
    const file = join(dl, "hub-x-range.marcam");
    await waitFor(() => existsSync(file) && !readdirSync(dl).some((f) => /\.crdownload$/.test(f)), "hub-x-range.marcam saved", 30000);
    await sleep(500);
    await read("(() => { const d = document.getElementById('menuFile'); if (d) d.open = false; return true; })()");
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_adaptive_finish'); } catch { return false; } })()"), "the project open", 60000);
    await planned();
    await openForm();
    const b = await state();
    check("... saved and opened again: the same X range, in the project and its form",
      same(b.x) && (b.field || "").trim().split(/[ ,]+/).map(Number).every((v, i) => Math.abs(v - typed[i]) < 1e-6), JSON.stringify({ typed, b }));
    rmSync(dl, { recursive: true, force: true });
    await clean("a typed x range on rotary adaptive finishing sticks");
  }
  // (Mar: "show the release version in the web app, e.g. lower-right corner") what the served checkout
  // is, as git describes it, in the page's lower right corner, small, and never in the way of a click
  if (want("the release in the corner")) {
    await S("Page.navigate", { url });
    await appUp();
    const served = arg("--url") ? null : spawnSync("git", ["-C", root, "describe", "--tags", "--always"], { encoding: "utf8" }).stdout.trim();
    const v = await waitFor(() => read(`(() => { const e = document.getElementById('appVersion'); const vis = ${VISIBLE}; if (!e || e.classList.contains('hidden')) return null; const r = e.getBoundingClientRect(); return { text: e.textContent, right: innerWidth - r.right, bottom: innerHeight - r.bottom, h: r.height, w: r.width, under: document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)?.id || '' }; })()`), "the version shown", 20000).catch(() => null);
    await shot("release_in_the_corner");
    check("the release in the page's lower right corner, as git describes the served checkout (a tag, the tag and the commits since, or the commit), small, a click there going to what is under it",
      !!v && (served ? v.text === `marcam ${served}` : /^marcam v?[\w.+-]+$/.test(v.text)) && v.right >= 0 && v.right < 20 && v.bottom >= 0 && v.bottom < 20 && v.h < 20 && v.under !== "appVersion", JSON.stringify({ v, served }));
  }
  // (Mar: "why are the chuck parameters ghosted out ... like I can't edit them") the knob example on the
  // 4th axis: its Fixture's Chuck Ø, length and grip typed digit by digit as a person types them: each
  // keeps every digit, in the field and in the project
  if (want("the fixture's chuck fields take what is typed")) {
    await S("Page.navigate", { url });
    await knobUp();
    await sleep(1000);
    await click("#tree .tree-setup.active [data-act=fixture]");
    await sleep(800);
    const typed = {};
    for (const [id, val] of [["fxChuckD", "70"], ["fxChuckL", "35"], ["fxGripLen", "12"]]) {
      await click(`#${id}`);
      await key("a", 2);
      for (const ch of val) {
        await type(ch);
        await sleep(220);
      }
      await sleep(1200);
      typed[id] = await read(`document.getElementById('${id}')?.value ?? null`);
    }
    await settled();
    const held = await read("JSON.stringify((() => { const d = JSON.parse(document.getElementById('job').value); return d.setups?.find((s) => s.id === window.__marcam.state.tree.setup)?.holding ?? null; })())").then(JSON.parse);
    const shownAfter = await read("['fxChuckD', 'fxChuckL', 'fxGripLen'].map((id) => document.getElementById(id)?.value ?? null)");
    await shot("fixture_chuck_typed");
    check("the fixture's chuck fields: 70, 35 and 12 typed digit by digit are kept, in the fields and in the project",
      typed.fxChuckD === "70" && typed.fxChuckL === "35" && typed.fxGripLen === "12" && held?.chuck_diameter === 70 && held?.chuck_length === 35 && held?.chuck === 12 && shownAfter.join() === "70,35,12",
      JSON.stringify({ typed, held, shownAfter }));
    await clean("the fixture's chuck fields");
  }
  // (Mar: "rotary rest finishing: after flowline, finish only what a bigger ball couldn't reach, with a
  // smaller ball") the finned hub on the 4th axis, a rotary flowline with a 6 mm ball, then one with the
  // 3.175 mm ball: its form's "Rest after tool" set to the 6 mm ball's number (typed): planned again,
  // fewer lines (only the corners)
  if (want("rotary rest finishing")) {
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
    // two flowlines, as Mar finishes: the bigger ball's, then the 3.175 mm ball's
    // (a new project has a 3.175 mm ball: the bigger one picked from the library in the first's tool list)
    const addFlow = async (search) => {
      const n = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.length");
      await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#treeAdd");
      const libP = await waitFor(() => where("dialog[open] #tpList .tp-row"), "the library", 8000).catch(() => null);
      if (libP) await click("dialog[open] #tpList .tp-row", "3\.175");
      await waitFor(() => read(`JSON.parse(document.getElementById('job').value).setups[0].operations.length > ${n}`), "rotary flowline added", 60000);
      const id = await read("(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations; return o[o.length - 1].id; })()");
      if (search) {
        await waitFor(() => where("#opForm select[name=tool]"), "the operation's tool list", 15000);
        await read("(() => { const e = document.querySelector('#opForm select[name=tool]'); e.value = '__add'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
        await waitFor(() => where("dialog[open] #tpList .tp-row"), "the tool dialog", 15000);
        await click("#tpSearch");
        for (const ch of search) await type(ch);
        await sleep(300);
        await click("#tpList .tp-row");
        await settled();
      }
      if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
      await settled();
      return id;
    };
    const bigId = await addFlow("metal 6 x 18");
    const opId = await addFlow(null);
    if (await read(`document.querySelector('#tree .tree-op[data-op="${opId}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${opId}"] .op-state`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const lines = () => read("(window.__marcam.state.result?.programs || []).reduce((n, p) => n + (p.lines || 0), 0)");
    const whole = await lines();
    // the bigger ball: the first flowline's tool, by its number
    const big = await read(`JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === '${bigId}').tool`);
    // (its form is open when it is selected: a click on its label then would close it)
    if (!(await where("#opForm [name=rest_tool]"))) await click(`#tree .tree-op[data-op="${opId}"] .tree-label`);
    await waitFor(() => where("#opForm [name=rest_tool]"), "Rest after tool in its form", 20000).catch(() => {});
    const field = await read("(() => { const e = document.querySelector('#opForm [name=rest_tool]'); return e ? e.closest('label')?.textContent.trim().slice(0, 40) : null; })()");
    if (field) {
      await click("#opForm [name=rest_tool]");
      await key("a", 2);
      for (const ch of String(big)) await type(ch);
      await sleep(800);
    }
    await planned();
    const rest = await lines();
    const saved = await read(`JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === '${opId}').rest_tool ?? null`);
    await shot("rotary_rest_finishing");
    check("rotary flowline: \"Rest after tool\" in its form; the bigger tool's number typed there, it plans again finishing less (only where it reaches deeper)",
      !!field && saved === big && whole > 0 && rest > 0 && rest < whole, JSON.stringify({ field, big, saved, whole, rest }));
    await clean("rotary rest finishing");
  }
  // (Mar's #19: "tapered ball support in rotary flowline and rotary wall, to reach deep narrow channels
  // without long flexy tools") a hub with ten fins, its channels 1.8 mm wide at the hub: a rotary flowline
  // with the 3.175 mm ball, then one and a rotary wall with the HOZLY R0.5 tapered ball (same shank), each
  // picked in the operation's tool picker: planned clean, the tapered ball's paths down near the hub where
  // the ball stays a mm above it, and the simulated stock shows it
  if (want("tapered ball in narrow channels")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub10.stl")], nodeId });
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
    // an operation added (its tool: the project's ball, or the library's, picked if it asks); with
    // `row`, its tool then changed in its form: "Add from library..." in its Tool list, the tool
    // picked there (whether the picker showed it), or the one in the list once it is in the project
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    const add = async (type, row) => {
      const n = await read(`${jobOps}.length`);
      await read(`(() => { const s = document.getElementById('treeAddType'); s.value = '${type}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
      await waitFor(() => read(`${jobOps}.length > ${n}`), `${type} added (${await read("JSON.stringify({ ops: document.getElementById('tree')?.innerText.slice(0, 300), status: document.getElementById('status')?.textContent, dialog: document.querySelector('dialog[open]')?.innerText.slice(0, 200) ?? null })")})`, 60000);
      await settled();
      const id = await read(`(() => { const o = ${jobOps}; return o[o.length - 1]?.id; })()`);
      let shown = null;
      if (row) {
        // (added, it is selected, its form open: a click on it would close it)
        if (!(await where("#opForm [name=tool]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
        await waitFor(() => where("#opForm [name=tool]"), `its Tool field (${id})`, 20000);
        const listed = await read(`(() => { const s = document.querySelector('#opForm [name=tool]'); const o = s && [...s.options].find((o) => /${row}/.test(o.textContent)); return o ? o.value : null; })()`);
        if (listed) {
          await read(`(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '${listed}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
          shown = "in the list";
        } else {
          await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
          const lib2 = await waitFor(() => where("dialog[open] .tp-row", row), "the tapered ball in the picker", 8000).catch(() => null);
          if (lib2) {
            await click("dialog[open] .tp-row", row);
            shown = "in the picker";
          } else await key("Escape").catch(() => {});
        }
        await waitFor(() => read(`(() => { const o = ${jobOps}.find((o) => o.id === '${id}'); const t = JSON.parse(document.getElementById('job').value).tools.find((t) => t.number === o?.tool); return /tapered[_ -]ball/i.test(JSON.stringify(t || {})); })()`), "the tapered ball its tool", 20000).catch(() => {});
      }
      // (a coarse step: a short program, the playback to its end in time; the depth reached the same)
      {
        const f = type === "rotary_wall" ? "step_down" : "stepover_mm";
        if (!(await where(`#opForm [name=${f}]`))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
        await waitFor(() => where(`#opForm [name=${f}]`), `its ${f} field (${id})`, 20000);
        await read(`(() => { const e = document.querySelector('#opForm [name=${f}]'); e.value = '1'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
        await waitFor(() => read(`${jobOps}.find((o) => o.id === '${id}')?.${f} === 1`), `its ${f} 1 (${id})`, 20000);
      }
      // (the wall: Face the walls off, one Y each side; facing on writes a program too long to play
      // to its end here)
      if (type === "rotary_wall") {
        if (!(await where("#opForm [name=follow_walls]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
        await waitFor(() => where("#opForm [name=follow_walls]"), `Face the walls in its form (${id})`, 20000);
        if (await read("document.querySelector('#opForm [name=follow_walls]').checked")) await click("#opForm [name=follow_walls]");
        await waitFor(() => read(`${jobOps}.find((o) => o.id === '${id}')?.follow_walls === false`), `Face the walls off (${id})`, 20000);
      }
      if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
      await settled();
      return shown;
    };
    await add("rotary_flowline", null);
    const flowRow = await add("rotary_flowline", "HOZLY tapered ball R0\.5");
    const wallRow = await add("rotary_wall", "HOZLY tapered ball R0\.5");
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 900000 * SLACK).catch(() => {});
    await settled();
    // each operation's tool and the lowest its cuts go (from the axis): its points from its start
    // in its program to the next operation's
    const got = await read(`JSON.stringify((() => { const d = JSON.parse(document.getElementById('job').value); const ops = d.setups[0].operations; const out = []; for (const p of window.__marcam.state.result?.programs || []) { const q = p.toolpath.points, m = q.length / 4; const st = (p.toolpath.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start); st.forEach((s, k) => { const end = k + 1 < st.length ? st[k + 1].start : m; let low = Infinity, n = 0; for (let i = s.start; i < end; i++) { if (q[4 * i + 3] !== 1) continue; n++; low = Math.min(low, q[4 * i + 1]); } const o = ops.find((o) => o.id === s.id); const t = (d.tools || []).find((x) => x.number === o?.tool); out.push({ op: o?.type, tool: o?.tool, kind: /tapered[_ -]ball/i.test(JSON.stringify(t || {})) ? 'tapered_ball' : t?.shape?.kind ?? t?.kind, cuts: n, low: +low.toFixed(3) }); }); } return out; })())`).then(JSON.parse);
    const ball = got.find((p) => p.kind === "ball"), tapered = got.filter((p) => p.kind === "tapered_ball");
    const ops = await read("JSON.stringify(JSON.parse(document.getElementById('job').value).setups[0].operations.map((o) => [o.type, o.tool]))");
    check("rotary flowline and rotary wall: the HOZLY tapered ball their tool (from the library in the flowline's Tool list, then in the wall's)", flowRow === "in the picker" && !!wallRow && tapered.length === 2, JSON.stringify({ flowRow, wallRow, ops, tools: await read("JSON.stringify(JSON.parse(document.getElementById('job').value).tools)") }));
    check("the tapered ball's flowline and wall planned, down near the hub (radius 6), under 6.6; its flowline half a mm or more below the 3.175 mm ball's (which stays near 7)",
      !!ball && tapered.length === 2 && ball.cuts > 100 && tapered.every((t) => t.cuts > 100 && t.low < 6.6) && ball.low > tapered.find((t) => t.op === "rotary_flowline").low + 0.5, JSON.stringify(got));
    const lines = await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE|^Collision/i.test(l))`);
    check("verified and gouge checked clean", lines.some((x) => /^Verifier: 0 issues/.test(x)) && !lines.some((x) => /GOUGE/.test(x)), lines.join(" | "));
    // the stock, to the end
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
    await click(".view-toggles button[title^='Play']");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.expanded && !m.busy; })()"), "the playback", 240000 * SLACK).catch(() => {});
    await stockToggleOn();
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && !!m.stock && m.expanded && !m.busy && !m.swapping && m.open; })()"), "the playback with its stock", 240000 * SLACK).catch(() => {});
    await waitFor(() => where("#simEnd"), "the playback's controls", 60000 * SLACK).catch(() => {});
    if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
    await click("#simEnd");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.busy && m.pos >= m.session.segments; })()"), "the end", 600000 * SLACK).catch(() => {});
    // (the batch simulation's summary comes after the plan on its own, in the background: read once
    // it is in, not while the line still says "not simulated yet")
    await waitFor(() => read("/Simulated stock: material left max [0-9]/.test(document.body.innerText)"), "the stock simulated", 600000 * SLACK).catch(() => {});
    await sleep(2500);
    await shot("tapered_narrow_channels_stock");
    const simText = await read("document.body.innerText.split(String.fromCharCode(10)).filter((l) => /rapid|collision|gouge/i.test(l)).slice(0, 12)");
    check("simulated to the end: no rapid through the stock, no collision, no gouge", simText.some((l) => /deepest gouge 0\.0[01][0-9]* mm; 0 rapid\(s\) through stock/.test(l)) && !simText.some((l) => /[1-9][0-9]* collision|GOUGE:/i.test(l)), simText.join(" | "));
    await clean("tapered ball in narrow channels");
  }
  // (Mar: "the plan generation circles all progress at the same time and finish all at once. That
  // doesn't make sense. they are planning sequential ops and should be finishing one at a time in
  // turn") a plan of nine operations, its badges looked at every 50 ms as it goes: each finished in
  // turn, in planning order, and while one fills those after it wait empty
  if (want("each operation's progress in turn")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await read(`(async () => {
      const libs = JSON.parse(localStorage.getItem('marcam.libraries') || '[]');
      const params = { ball: { library: 'my-tools', tool: 'ball-metal-2x6' }, flat: { library: 'my-tools', tool: 'spiral-o-metal-2x8' }, material: 'aluminium', rpm: 12000, feed: 500, scallops: [0.004, 0.01], feeds: [1, 1.3], over: 0 };
      const { result } = await window.__marcam.engine('wizardFinishTest', { params, machine: null, libraries: libs }, null);
      const stl = typeof result.stl === 'string' ? Uint8Array.from(atob(result.stl), (c) => c.charCodeAt(0)) : result.stl;
      await window.__marcam.project.openParsed({ project: result.project, mesh: stl, meshName: result.file, view: null }, null);
      return true;
    })()`);
    await sleep(1500);
    // what the badges show, every 50 ms, from the click on Generate until the plan is in
    await read(`(() => { const L = (window.__badges = []), t0 = performance.now(); window.__badgeTimer = setInterval(() => L.push([Math.round(performance.now() - t0), [...document.querySelectorAll('#tree .tree-op:not(.off)')].map((e) => { const b = e.querySelector('.op-state'); return [e.dataset.op, b?.dataset.state || '', b?.classList.contains('spin') ? -1 : +(getComputedStyle(b).getPropertyValue('--p') || 0)]; })]), 50); return true; })()`);
    // (opened, planned once asked: as the wizard asks for it)
    await read("document.getElementById('generate').click(), true");
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
    await sleep(500);
    const log = await read("(() => { clearInterval(window.__badgeTimer); return JSON.stringify(window.__badges); })()").then(JSON.parse);
    const order = await read("(() => { const s = window.__marcam.state.tree.doc.setups[0]; return s.outputs.flatMap((o) => o.operations); })()");
    // when each was first seen planned, while the others were being planned
    const firstDone = {};
    let mixed = 0, apart = 0;
    for (const [t, row] of log) {
      const busy = row.filter(([, st]) => st === "planning");
      if (!busy.length) continue;
      for (const [id, st] of row) if (st === "planned" && firstDone[id] == null) firstDone[id] = t;
      if (row.some(([, st]) => st === "planned")) mixed++;
      if (new Set(busy.map(([, , p]) => p.toFixed(2))).size > 1) apart++;
    }
    const doneOrder = order.filter((id) => firstDone[id] != null);
    const inTurn = doneOrder.every((id, k) => k === 0 || firstDone[doneOrder[k - 1]] <= firstDone[id]);
    check("a plan of nine operations: each badge finishes in turn, in planning order, while those after it are still being planned, and their circles do not fill together",
      doneOrder.length >= order.length - 2 && inTurn && mixed > 3 && apart > 3, JSON.stringify({ firstDone, order, mixed, apart, samples: log.length }));
    await clean("each operation's progress in turn");
  }
  // (full-25, GitHub's slow ubuntu runner: Calculate feeds set 508, and the form drawn again by the
  // 305 applied just before put 305 back) a value typed in an operation's form and not applied yet
  // stays when the form is drawn again with another value for that field (an earlier edit landing),
  // and is the one applied
  // (Mar, 2026-12-09: "when replanning you should clear the toolpaths from the render view and start
  // redrawing them live again") the plate planned; its dome finish's stepover typed finer: while it is
  // planned again, the toolpaths of the plan before are not drawn (the playback's lines hidden), the
  // operations before it drawn again at once and the dome's own growing as it is planned; once
  // planned, the new results' toolpaths drawn and the lines drawn as they came gone
  // (Mar, 2026-12-09: "canceling the sim by clicking the progress wheel makes it so you can't click
  // the play button and regen the sim") the plate, its simulation answered late (?testSimDelayMs):
  // the playback open, the stock simulated along again, its ring clicked (cancelled); then the play
  // button pressed, as a person does: the playback made again and playing, the playhead moving
  if (want("play after the simulation is cancelled from its ring")) {
    const slow = url + (url.includes("?") ? "&" : "?") + "testSimDelayMs=2500";
    await S("Page.navigate", { url: slow });
    await waitFor(() => read("!!document.getElementById('loadExample') && !!window.__marcam?.project"), "the page (slow simulation)", 60000);
    await read("window.confirm = () => true; (() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const openPlayback = async () => {
      for (let i = 0; i < 30 && !(await where("#simPlay")); i++) {
        if (await read("!document.getElementById('vtPlay').disabled")) await click("#vtPlay").catch(() => {});
        await sleep(3000);
      }
      return where("#simPlay");
    };
    const opened = !!(await openPlayback());
    check("the playback opens (its simulation answered late)", opened);
    if (await read("document.body.dataset.playing === 'yes'")) await click("#simPlay");
    const on = (await read("document.querySelector('button[data-v=stock]')?.dataset.state")) === "on";
    if (on) await click("button[data-v=stock]");
    await sleep(300);
    await click("button[data-v=stock]");
    const ring = await waitFor(() => where("#simRing"), "the simulation's ring", 20000).catch(() => null);
    check("the simulation's ring shows while the stock is simulated along", !!ring);
    if (ring) {
      await click("#simRing");
      await sleep(1500);
      const st = () => read("(() => { const m = window.__marcam.state.machining; return { session: !!m.session, expanded: !!m.expanded, play: document.getElementById('vtPlay')?.disabled === false && !!document.getElementById('vtPlay')?.offsetParent, simPlay: !!document.getElementById('simPlay')?.offsetParent && !document.getElementById('simControls').classList.contains('hidden'), playing: document.body.dataset.playing || '' }; })()");
      const after = await st();
      check("cancelled from its ring: the play button there and enabled (or the controls)", after.play || after.simPlay, JSON.stringify(after));
      // play pressed: the small button, or the controls' Play
      if (after.play) await click("#vtPlay");
      else if (after.simPlay) await click("#simPlay");
      // (the playback's own state: had it been playing as the stock was turned off and on, the page's mark still says
      // playing, and the playhead was looked at before the new simulation had answered, 2.5 s late here: full-55,
      // Ubuntu. Its first frame drawn too: until then the slider is where the new playback opened, at the end)
      await waitFor(() => read("(() => { const m = window.__marcam.state.machining; return !!m.session && !!m.playing && m.head != null; })()"), "playing", 120000 * SLACK).catch(() => {});
      const p0 = await read("+document.getElementById('simScrub').value");
      await sleep(2500);
      const p1 = await read("+document.getElementById('simScrub').value");
      const now = await st();
      check("play pressed after the cancel: the simulation made again and playing, the playhead moving", now.session && now.playing === "yes" && p1 > p0, JSON.stringify({ after, now, p0, p1, of: await read("window.__marcam.state.machining.session?.segments ?? null") }));
      if (now.playing === "yes") await click("#simPlay").catch(() => {});
    }
    await clean("play after the simulation is cancelled from its ring");
  }
  if (want("a replan draws its toolpaths again")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const allPlanned = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => v === "planned") && (await read("document.body.dataset.state !== 'busy'"));
    };
    await waitFor(allPlanned, "the plate example planned", 180000 * SLACK);
    await settled();
    await sleep(1500);
    /** The playback's toolpath lines: drawn or not, and the results they are of current. */
    const shown = () => read("(() => { const m = window.__marcam.machining?.state; const c = m?.paths?.cut?.[0]; return { drawn: !!c && c.visible && !!c.parent, current: !!m && m.pathsOf === window.__marcam.state.result, covered: !!m && window.__marcam.pathsCovered(m.pathsOf) }; })()");
    const before = await shown();
    const ops = Object.keys(await states());
    await click(`#tree .tree-op[data-op="op5"] .tree-label`);
    await settled();
    await click("#opForm [name=stepover]");
    await key("a", 2);
    for (const ch of "0.03") await type(ch);
    const seen = [];
    let hidden = null;
    const t0 = Date.now();
    while (Date.now() - t0 < capWait(60000 * SLACK)) {
      const s = await states();
      if (s.op5 === "planning") {
        const sh = await shown();
        const d = await read("window.__marcam.partialDrawn()");
        if (hidden == null) hidden = sh;
        else hidden = { drawn: hidden.drawn || sh.drawn, current: hidden.current, covered: hidden.covered && sh.covered };
        if (!seen.length || d.segs > seen[seen.length - 1].segs) seen.push(d);
        if (seen.length >= 4) break;
      } else if (s.op5 === "planned" && hidden) break;
      await sleep(100);
    }
    const early = ops.filter((o) => o !== "op5" && seen.some((d) => d.ops.includes(o)));
    check("the dome's stepover typed finer: while it is planned again, the old toolpaths are not drawn", before.drawn && hidden && !hidden.drawn && hidden.covered, JSON.stringify({ before, hidden }));
    check("meanwhile the toolpaths are drawn again as they come: the operations before it at once, the dome's growing (two steps at least)",
      early.length > 0 && seen.filter((d) => d.ops.includes("op5")).length >= 2, JSON.stringify({ early, seen }));
    await waitFor(allPlanned, "planned again", 180000 * SLACK).catch(() => {});
    await settled();
    await waitFor(async () => (await shown()).current, "the new playback", 60000 * SLACK).catch(() => {});
    await sleep(500);
    const after = await shown();
    const left = await read("window.__marcam.partialLines()");
    check("planned: the new toolpaths drawn, the lines drawn as they came gone", after.drawn && after.current && !after.covered && left === 0, JSON.stringify({ after, left }));
    await clean("a replan draws its toolpaths again");
  }
  // (Mar, 2026-12-10: "The hide toolpaths buttons aren't always hiding the toolpaths while other
  // paths are generating") the plate, op2's toolpath hidden (its eye), the dome's stepover typed
  // finer: while it plans again, op2's lines never drawn; op3's eye shut meanwhile: its lines gone
  // at once; then the eyes opened again
  if (want("hidden toolpaths stay hidden while it plans")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const allPlanned = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => v === "planned") && (await read("document.body.dataset.state !== 'busy'"));
    };
    await waitFor(allPlanned, "the plate example planned", 180000 * SLACK);
    await settled();
    const eyeOf = (op) => `#tree .tree-op[data-op="${op}"] [data-act=eye]`;
    await click(eyeOf("op2"));
    await sleep(500);
    const hid2 = await read("[...window.__marcam.state.hidden].some((k) => k.endsWith('/op2'))");
    check("op2's eye shut: its toolpath hidden", hid2);
    await click(`#tree .tree-op[data-op="op5"] .tree-label`);
    await settled();
    await click("#opForm [name=stepover]");
    await key("a", 2);
    for (const ch of "0.03") await type(ch);
    const shownSeen = new Set();
    let drawnOps = new Set();
    let op3After = null;
    let shut3 = false;
    const t0 = Date.now();
    while (Date.now() - t0 < capWait(90000 * SLACK)) {
      const s = await states();
      if (s.op5 === "planning") {
        for (const o of await read("window.__marcam.partialShown()")) shownSeen.add(o);
        for (const o of (await read("window.__marcam.partialDrawn()")).ops) drawnOps.add(o);
        if (!shut3 && drawnOps.has("op3")) {
          shut3 = true;
          await click(eyeOf("op3"));
          await sleep(150);
          op3After = await read("window.__marcam.partialShown().includes('op3')");
        }
      } else if (s.op5 === "planned" && shut3) break;
      await sleep(100);
    }
    check("while it plans again: op2's lines drawn but not shown (its eye shut)", drawnOps.has("op2") && !shownSeen.has("op2"), JSON.stringify({ drawn: [...drawnOps], shown: [...shownSeen] }));
    check("op3's eye shut while it plans: its lines gone at once", shut3 && op3After === false, JSON.stringify({ shut3, op3After }));
    await waitFor(allPlanned, "planned again", 180000 * SLACK).catch(() => {});
    await settled();
    const end = await read("({ hidden: [...window.__marcam.state.hidden], left: window.__marcam.partialLines() })");
    check("planned: op2 and op3 still hidden, the lines drawn as planned gone", end.hidden.some((k) => k.endsWith("/op2")) && end.hidden.some((k) => k.endsWith("/op3")) && end.left === 0, JSON.stringify(end));
    await click(eyeOf("op2"));
    await sleep(300);
    await click(eyeOf("op3"));
    await sleep(300);
    await clean("hidden toolpaths stay hidden while it plans");
  }
  if (want("a typed value kept when the form is drawn again")) {
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.id === 'op2') && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
    await settled();
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await waitFor(() => read("!!document.getElementById('opForm')?.elements.feed"), "the pocket's form", 60000);
    // typed (as Calculate feeds sets it), and before it is applied the project's feed changes
    // under the form (as the earlier edit's plan landing brings) and the form is drawn again
    const r = await read(`(async () => {
      const f = document.getElementById('opForm'); const was = +f.elements.feed.defaultValue;
      f.elements.feed.value = String(was + 123); f.elements.feed.dispatchEvent(new Event('input', { bubbles: true }));
      const j = document.getElementById('job'); const d = JSON.parse(j.value); d.setups[0].operations.find((o) => o.id === 'op2').feed = was + 7; j.value = JSON.stringify(d, null, 2);
      await window.__marcam.tree.refresh();
      const shown = +document.getElementById('opForm').elements.feed.value;
      return { was, shown };
    })()`);
    await sleep(1500);
    await settled();
    const applied = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === 'op2').feed");
    check("a value typed and not applied yet stays when the form is drawn again with another value for it, and is the one applied",
      r.shown === r.was + 123 && applied === r.was + 123, JSON.stringify({ ...r, applied }));
    await clean("a typed value kept when the form is drawn again");
  }
}
