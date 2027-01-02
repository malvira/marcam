// usereye: the view and the stock: scrub fields, the wheel over plain number boxes, view modes, only
// the selected, the stock live, its snaps and handles, the stock following them, probe features, facing after a deeper cut, the
// part pane, the fixture.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { stl } from "../open_pockets.mjs";
import { S, SLACK, SUMMARY_LINES, VISIBLE, appUp, check, clean, click, drag, key, read, shot, testsDir, type, url,
  want } from "./common.mjs";

export default async function (shared) {
  const { settled } = shared;
  // ---------------------------------------------------------------- scrub fields
  // (Mar: "lets go with blender sliders") the plate's pocket: a number field found by its name on
  // the screen, dragged sideways (its value live, nothing planned until it is let go, then one
  // edit), the wheel over it (the pane scrolls until the pointer has rested on it), a click (the
  // caret in it, nothing moves), "1/8 in" typed (3.175 mm), and a value under its lowest (red with
  // the reason, not applied; Esc puts it back)
  if (want("scrub fields")) {
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.id === 'op2') && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
    await settled();
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await waitFor(() => read("!!document.querySelector('#opForm .scrub > input[data-scrub]')"), "the pocket's scrub fields", 60000);
    // a field by the name beside it, as a person finds it: its box's middle and its name
    const fieldBy = (re) => read(`(() => { const vis = ${VISIBLE}; for (const l of document.querySelectorAll('#opForm label')) { const name = (l.firstChild?.textContent || '').trim(); const e = l.querySelector(':scope > .scrub > input[data-scrub]'); if (!e || !new RegExp(${JSON.stringify(re)}, 'i').test(name)) continue; e.scrollIntoView({ block: 'center' }); if (!vis(e)) continue; const r = e.getBoundingClientRect(); return { name: e.name, label: name, x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), left: r.left, top: r.top, w: r.width, value: e.value }; } return null; })()`);
    const inProject = (name) => read(`(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === 'op2'); return o[${JSON.stringify(name)}] ?? null; })()`);
    const shown = (name) => read(`document.getElementById('opForm').elements[${JSON.stringify(name)}].value`);
    // (Mar: "yes", centre the numbers that are not scrub fields too) the pocket's top, a position,
    // centred as the scrub fields are; its typing as it was (a click puts the caret in it)
    const top = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('opForm').elements.top; if (!e) return null; e.scrollIntoView({ block: 'center' }); if (!vis(e)) return null; const r = e.getBoundingClientRect(); return { scrub: e.dataset.scrub != null, align: getComputedStyle(e).textAlign, x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
    if (top) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: top.x, y: top.y });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: top.x, y: top.y, button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: top.x, y: top.y, button: "left", clickCount: 1 });
      await sleep(150);
      top.focused = await read("document.activeElement?.name || null");
      await read("(document.activeElement?.blur(), true)");
    }
    check("scrub fields: a position (the pocket's top) is centred too, and a click types in it", !!top && !top.scrub && top.align === "center" && top.focused === "top", JSON.stringify(top));
    // (the feed found after: the top scrolled into view moved the pane)
    const feed = await fieldBy("^feed\\b");
    check("scrub fields: the pocket's feed is a scrub field, found by its name", !!feed, JSON.stringify(feed));
    if (feed) {
      // (every write of the feed to the project, and the plans started, watched)
      await read(`(() => { const j = document.getElementById('job'); const seen = window.__scrubSeen = []; const at = () => { try { return JSON.parse(j.value).setups[0].operations.find((o) => o.id === 'op2').feed ?? null; } catch { return null; } }; let last = at(); clearInterval(window.__scrubWatch); window.__scrubWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); window.__scrubPlans0 = (window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0); return true; })()`);
      const v0 = +feed.value;
      const step = 10 ** (Math.floor(Math.log10(Math.abs(v0)) + 1e-9) - 1);
      // dragged 60 px right: ten fine steps, held there a moment before it is let go
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: feed.x, y: feed.y });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: feed.x, y: feed.y, button: "left", clickCount: 1 });
      for (let i = 1; i <= 15; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: feed.x + i * 4, y: feed.y, button: "left", buttons: 1 });
      await sleep(900);
      const mid = await read(`({ value: document.getElementById('opForm').elements.feed.value, seen: window.__scrubSeen.length, plans: (window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0) - window.__scrubPlans0, dragging: !!document.querySelector('#opForm .scrub.scrubbing') })`);
      check("scrub fields: dragged 60 px, the field shows ten fine steps more, live", +mid.value === +(v0 + 10 * step).toFixed(6) && mid.dragging, JSON.stringify({ v0, step, ...mid }));
      check("scrub fields: while it is dragged nothing is applied or planned", mid.seen === 0 && mid.plans === 0, JSON.stringify(mid));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: feed.x + 60, y: feed.y, button: "left", clickCount: 1 });
      await sleep(1500);
      await settled();
      const after = await read(`({ seen: window.__scrubSeen.slice(), shown: document.getElementById('opForm').elements.feed.value, focused: document.activeElement?.name || null })`);
      check("scrub fields: let go, the operation takes the value once (one edit, one replan)", after.seen.length === 1 && after.seen[0] === +mid.value && +after.shown === +mid.value && after.focused !== "feed", JSON.stringify(after));
      // the wheel, the pointer just arrived: the pane scrolls, the value stays
      const f2 = await fieldBy("^feed\\b");
      const before = await shown("feed");
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f2.x - 30, y: f2.y - 40 });
      // (both sent at once, as a hand does it: one waited for before the other, a slow machine put the 0.3 s
      // of a rest between them)
      const inPassing = async (f) => {
        const arrived = S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y });
        await Promise.all([arrived, S("Input.dispatchMouseEvent", { type: "mouseWheel", x: f.x, y: f.y, deltaX: 0, deltaY: 40 })]);
        await sleep(200);
        return shown("feed");
      };
      const passing = await inPassing(f2);
      check("scrub fields: the wheel over it in passing scrolls the pane, the value stays", passing === before, JSON.stringify({ before, passing }));
      // the same with the page busy, as when a plan lands: not a rest. Busy 0.6 s just after the pointer arrives (that
      // changed the number, and the project took it: v13.6.0 and before); then busy 0.9 s from before it arrives, the
      // wheel turned three times meanwhile, never 0.3 s after the one before.
      // Each stall is started by an event of the page's own queue, the pointer's move or a key, so the order is sure
      const busyFor = async (when, type, ms, turns) => {
        const before = await shown("feed");
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f2.x - 30, y: f2.y - 40 });
        await sleep(400);
        const f = await fieldBy("^feed\\b");
        await read("(() => { const w = window.__wheelIn = { busy: 0, wheels: 0 }; w.block = (ms) => { const t = performance.now(); while (performance.now() - t < ms); w.busy = performance.now() - t; }; w.on = (e) => { if (e.target?.name === 'feed') w.wheels++; }; addEventListener('wheel', w.on, { capture: true, passive: true }); return true; })()");
        await read(`(() => { const go = (e) => { if ('${type}' === 'pointermove' ? e.target?.name !== 'feed' : e.key !== 'F13') return; removeEventListener('${type}', go, true); window.__wheelIn.block(${ms}); }; addEventListener('${type}', go, true); return true; })()`);
        const sent = [];
        if (type === "keydown") {
          sent.push(S("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "F13", code: "F13", windowsVirtualKeyCode: 124 }));
          await sleep(50);
        }
        sent.push(S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y }));
        for (const wait of turns) {
          await sleep(wait);
          sent.push(S("Input.dispatchMouseEvent", { type: "mouseWheel", x: f.x, y: f.y, deltaX: 0, deltaY: 10 }));
        }
        await Promise.all(sent);
        if (type === "keydown") await S("Input.dispatchKeyEvent", { type: "keyUp", key: "F13", code: "F13", windowsVirtualKeyCode: 124 });
        await sleep(700);
        const got = await read("(() => { const w = window.__wheelIn; removeEventListener('wheel', w.on, true); return { busy: Math.round(w.busy), wheels: w.wheels }; })()");
        const seen = { before, shown: await shown("feed"), project: await inProject("feed"), ...got };
        check(`scrub fields: the wheel over it in passing, the page busy ${when}: the value stays, in the project too`, got.busy >= 600 && got.wheels > 0 && seen.shown === before && seen.project === +before, JSON.stringify(seen));
      };
      await busyFor("just after the pointer arrives", "pointermove", 600, [0]);
      await busyFor("from before it arrives", "keydown", 900, [10, 220, 220]);
      // scrolling is not pointing: the wheel turned slowly over a field that stays under the pointer (the pane at its
      // end), and a field scrolled away and back under a pointer that is still (it changed the number both times, the
      // page not busy at all: v13.6.0 and before)
      const paneOf = "(() => { for (let e = document.getElementById('opForm').elements.feed; e; e = e.parentElement) if (/auto|scroll/.test(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 20) return e; return document.scrollingElement; })()";
      const feedAt = () => read("(() => { const r = document.getElementById('opForm').elements.feed.getBoundingClientRect(); const x = Math.round(r.left + r.width / 2), y = Math.round(r.top + r.height / 2); return { x, y, over: document.elementFromPoint(x, y)?.name === 'feed' }; })()");
      const wheelsOnFeed = async (what, act) => {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f2.x - 30, y: f2.y - 40 });
        await sleep(400);
        const before = await shown("feed");
        await read("(() => { const w = window.__wheelIn = { wheels: 0 }; w.on = (e) => { if (e.target?.name === 'feed') w.wheels++; }; addEventListener('wheel', w.on, { capture: true, passive: true }); return true; })()");
        const want = await act();
        await sleep(700);
        const wheels = await read("(() => { const w = window.__wheelIn; removeEventListener('wheel', w.on, true); return w.wheels; })()");
        const seen = { before, shown: await shown("feed"), project: await inProject("feed"), wheels, want };
        check(`scrub fields: ${what}: the value stays, in the project too`, wheels >= want && seen.shown === before && seen.project === +before, JSON.stringify(seen));
      };
      const wheelAt = (f, deltaY) => S("Input.dispatchMouseEvent", { type: "mouseWheel", x: f.x, y: f.y, deltaX: 0, deltaY });
      await wheelsOnFeed("the wheel turned slowly over it, the pane at its end", async () => {
        await read(`(${paneOf}.scrollTop = 1e6, true)`);
        await sleep(200);
        const f = await feedAt();
        const arrived = S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y });
        await Promise.all([arrived, wheelAt(f, 100)]);
        for (let i = 0; i < 3; i++) await sleep(450), await wheelAt(f, 100);
        return f.over ? 4 : Infinity;
      });
      await wheelsOnFeed("scrolled away and back under a still pointer, then the wheel", async () => {
        await fieldBy("^feed\\b");
        const f = await feedAt();
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y });
        const top = await read(`(() => { const p = ${paneOf}; const top = p.scrollTop; p.scrollTop = top > 250 ? top - 250 : top + 250; return top; })()`);
        // (the browser has seen it go)
        await waitFor(() => read("!document.querySelector('#opForm [name=feed]:hover')"), "the feed gone from under the pointer", 20000 * SLACK);
        await sleep(300);
        await read(`(${paneOf}.scrollTop = ${top}, true)`);
        await sleep(200);
        await wheelAt(f, 40);
        return f.over ? 1 : Infinity;
      });
      // scrolled over it, then the pointer moved 1 px and rested: still a scroll; moved 8 px and rested: pointed at
      {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f2.x - 30, y: f2.y - 40 });
        await sleep(400);
        await read(`(${paneOf}.scrollTop = 1e6, true)`);
        await sleep(200);
        const f = await feedAt(), was = +(await shown("feed"));
        const arrived = S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y });
        await Promise.all([arrived, wheelAt(f, 100)]);
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x + 1, y: f.y });
        await sleep(450);
        await wheelAt({ x: f.x + 1, y: f.y }, 100);
        await sleep(100);
        const shaken = +(await shown("feed"));
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x + 8, y: f.y });
        await sleep(450);
        await wheelAt({ x: f.x + 8, y: f.y }, -100);
        await sleep(100);
        const moved = +(await shown("feed"));
        check("scrub fields: scrolled over it, the pointer shaken 1 px: not pointed at; moved 8 px and rested: the wheel nudges it", f.over && shaken === was && moved > was, JSON.stringify({ was, shaken, moved, over: f.over }));
        await sleep(1200);
        await settled();
      }
      // rested on it 400 ms: the wheel nudges it one fine step (up for a wheel turned up); the pointer moved onto it,
      // as a hand does (it is where the wheel last scrolled)
      const f3 = await fieldBy("^feed\\b");
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f3.x - 30, y: f3.y - 40 });
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f3.x, y: f3.y });
      await sleep(450);
      const v1 = +(await shown("feed"));
      await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: f3.x, y: f3.y, deltaX: 0, deltaY: -100 });
      await sleep(100);
      const v2 = +(await shown("feed"));
      const step1 = 10 ** (Math.floor(Math.log10(Math.abs(v1)) + 1e-9) - 1);
      check("scrub fields: rested on it, the wheel nudges it one fine step", Math.abs(v2 - (v1 + step1)) < 1e-6, JSON.stringify({ v1, v2, step1 }));
      await sleep(1200);
      await settled();
      check("scrub fields: the nudge applied", (await inProject("feed")) === v2, JSON.stringify({ v2, project: await inProject("feed") }));
      // a hand on the wheel shakes: rested, a turn, 1 px, a turn: both nudge it (sent together: once a nudge is
      // applied the form is drawn again)
      {
        const f = await fieldBy("^feed\\b"), was = +(await shown("feed"));
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x - 30, y: f.y - 40 });
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y });
        await sleep(450);
        await Promise.all([wheelAt(f, -100), S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x + 1, y: f.y }), wheelAt({ x: f.x + 1, y: f.y }, -100)]);
        await sleep(1500);
        await settled();
        const now = +(await shown("feed"));
        check("scrub fields: the pointer shaken 1 px between two turns while rested: both nudge it", Math.abs(now - (was + 2 * step1)) < 1e-6 && (await inProject("feed")) === now, JSON.stringify({ was, now, step1, project: await inProject("feed") }));
      }
      await read("(() => { clearInterval(window.__scrubWatch); return true; })()");
    }
    // a click: the caret in the field, where it was clicked; the field does not move
    const mm = await read(`(() => { for (const l of document.querySelectorAll('#opForm label')) { const e = l.querySelector(':scope > .scrub > input[data-scrub][data-unit=mm]'); if (e && e.dataset.min != null && +e.dataset.min >= 0 && e.offsetParent) return (l.firstChild?.textContent || '').trim(); } return null; })()`);
    const reOf = (name) => "^" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const field = mm ? await fieldBy(reOf(mm)) : null;
    check("scrub fields: a mm field found by its name", !!field, JSON.stringify({ mm, field }));
    if (field) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: field.x, y: field.y });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: field.x, y: field.y, button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: field.x, y: field.y, button: "left", clickCount: 1 });
      await sleep(150);
      const typing = await read(`(() => { const e = document.activeElement; const r = e.getBoundingClientRect(); return { name: e.name, value: e.value, caret: e.selectionStart, end: e.selectionEnd, left: r.left, top: r.top, w: r.width }; })()`);
      check("scrub fields: a click puts the caret in the field, as it was, nothing moved", typing.name === field.name && typing.value === field.value && typing.caret === typing.end && Math.abs(typing.left - field.left) < 0.5 && Math.abs(typing.top - field.top) < 0.5 && Math.abs(typing.w - field.w) < 0.5, JSON.stringify({ field, typing }));
      // "1/8 in" typed, Enter: 3.175 mm
      await read("(document.activeElement.select(), true)");
      for (const ch of "1/8 in") await type(ch);
      await key("Enter");
      await sleep(1200);
      await settled();
      const got = { shown: await shown(field.name), project: await inProject(field.name) };
      check("scrub fields: \"1/8 in\" typed in a mm field is 3.175, applied", +got.shown === 3.175 && got.project === 3.175, JSON.stringify(got));
      // a value under its lowest: red with the reason, not applied, Esc puts it back
      const f4 = await fieldBy(reOf(mm));
      for (const t of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: t, x: f4.x, y: f4.y, button: t === "mouseMoved" ? "none" : "left", clickCount: t === "mouseMoved" ? 0 : 1 });
      await read("(document.activeElement.select(), true)");
      for (const ch of "-5") await type(ch);
      await key("Enter");
      await sleep(900);
      const bad = await read(`(() => { const e = document.getElementById('opForm').elements[${JSON.stringify(field.name)}]; const why = e.closest('.scrub').querySelector('.scrub-why'); const vis = ${VISIBLE}; return { value: e.value, red: e.closest('.scrub').classList.contains('bad'), why: why && vis(why) ? why.textContent : null, color: getComputedStyle(e).color }; })()`);
      check("scrub fields: -5 in a field whose lowest is 0 stays red, with the reason on the screen, not clamped", bad.red && bad.value === "-5" && /^Lowest is 0/.test(bad.why || ""), JSON.stringify(bad));
      check("scrub fields: what cannot be taken is not applied", (await inProject(field.name)) === 3.175, String(await inProject(field.name)));
      await key("Escape");
      await sleep(300);
      const back = await read(`(() => { const e = document.getElementById('opForm').elements[${JSON.stringify(field.name)}]; return { value: e.value, red: e.closest('.scrub').classList.contains('bad') }; })()`);
      check("scrub fields: Esc puts back what it was", +back.value === 3.175 && !back.red, JSON.stringify(back));
    }
    await clean("scrub fields");
  }
  // ---------------------------------------------------------------- the wheel over plain number boxes
  // (Mar: "yes stop it") a number box that is no scrub field, clicked into: the browser stepped its value at each
  // turn of the wheel over it. Now the pane scrolls and the value, the focus and the caret stay; typing on and the
  // arrow keys work. In a setup's Origin, the simulation grid's cell and a tool's feeds table
  if (want("the wheel over plain number boxes")) {
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // (a low window, so the panes have somewhere to scroll)
    await S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 420, deviceScaleFactor: 1, mobile: false });
    const grid = await read("document.getElementById('simRes').value");
    // (as a keyboard sends them: with no key code the caret does not move)
    const arrow = async (k, code) => {
      for (const t of ["keyDown", "keyUp"]) await S("Input.dispatchKeyEvent", { type: t, key: k, code: k, windowsVirtualKeyCode: code });
    };
    const inBox = async (name, css) => {
      const at = await waitFor(() => read(`(() => { const vis = ${VISIBLE}; const e = document.querySelector(${JSON.stringify(css)}); if (!e) return null; e.scrollIntoView({ block: 'center' }); if (!vis(e)) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width * 0.5, y: r.top + r.height / 2, type: e.type, scrub: e.dataset.scrub != null }; })()`), name, 30000);
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x, y: at.y });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x, y: at.y, button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at.x, y: at.y, button: "left", clickCount: 1 });
      // "1.5" typed, the caret put after the 1
      await key("a", 2);
      await S("Input.insertText", { text: "1.5" });
      await arrow("Home", 36);
      await arrow("ArrowRight", 39);
      const now = () => read(`(() => { const e = document.querySelector(${JSON.stringify(css)}); return { value: e.value, focused: document.activeElement === e, locked: e.readOnly, top: Math.round(e.getBoundingClientRect().top) }; })()`);
      const turns = [];
      let last = await now(), moved = 0;
      // (up as well: a pane may be at its end one way; each turn over the box where it then is)
      for (const deltaY of [60, -60, -60]) {
        const from = last.top;
        await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: at.x, y: last.top + 8, deltaX: 0, deltaY });
        // (once it moved, or 1.5 s: a pane at its end that way does not; then a moment, for it to come to rest)
        await waitFor(async () => (await now()).top !== from, "the pane moved", 1500).catch(() => {});
        await sleep(300);
        last = await now();
        moved = Math.max(moved, Math.abs(last.top - from));
        turns.push(last.value);
      }
      check(`the wheel over a plain number box, clicked into (${name}): the value stays, the pane scrolls`, at.type === "number" && !at.scrub && turns.every((v) => v === "1.5") && moved >= 20, JSON.stringify({ ...at, turns, moved }));
      await S("Input.insertText", { text: "0" });
      const typed = await now();
      check(`${name}: still typed in where the caret was, after the wheel`, typed.value === "10.5" && typed.focused && !typed.locked, JSON.stringify(typed));
      const step = await read(`(+document.querySelector(${JSON.stringify(css)}).step || 1)`);
      await arrow("ArrowUp", 38);
      const up = await now();
      check(`${name}: the arrow key still steps it`, Math.abs(+up.value - 10.5) > 0 && Math.abs(+up.value - 10.5) <= step + 1e-9, JSON.stringify({ step, ...up }));
    };
    await click("#tree .tree-setup.active [data-act=setup]");
    await inBox("a setup's origin", "#sdOrigin");
    await read("(document.activeElement?.blur(), true)");
    await settled();
    await read("(() => { const s = document.getElementById('simRes'); s.value = 'custom'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await inBox("the simulation's cell", "#simCell");
    await read(`(() => { document.activeElement?.blur(); const c = document.getElementById('simCell'); c.value = '0.25'; c.dispatchEvent(new Event('change', { bubbles: true })); const s = document.getElementById('simRes'); s.value = ${JSON.stringify(grid)}; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await settled();
    await click("#tree [data-act=library]");
    await read("(() => { document.getElementById('libraryPanel').open = true; const l = document.getElementById('library'); l.value = 'my-tools'; l.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read("!!document.querySelector('#toolTable button[data-edit]')"), "the tools", 30000);
    await read("(document.querySelector('#toolTable button[data-edit]').click(), true)");
    await waitFor(() => read("!!document.getElementById('tfCutAdd')?.offsetWidth"), "the tool's form", 30000);
    await read("(document.getElementById('tfCutAdd').click(), true)");
    await inBox("a feed in a tool's table", "#tfCutTable tr.cut-row:last-child .cut-feed");
    await S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
    await clean("the wheel over plain number boxes");
  }
  // ---------------------------------------------------------------- view modes
  // (Mar, 2026-12-11) planning and the simulation each keep their own view toggles: planning the
  // part with its toolpaths, the simulation the simulated stock with no toolpaths; switching brings
  // each back as it was left. A fresh browser (both sets forgotten): the plate, the view's
  // buttons read as a person sees them (pressed or not), the play button, the playback closed,
  // a toggle changed in each, back and forth; nothing planned, the camera still
  if (want("view modes")) {
    await read("localStorage.removeItem('marcam.view.plan'); localStorage.removeItem('marcam.view.sim'); true");
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].operations.length > 0 && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
    await settled();
    const pressed = () => read(`(() => { const vis = ${VISIBLE}; const o = {}; for (const b of document.querySelectorAll('#viewToggles button[data-v]')) if (vis(b)) o[b.dataset.v] = b.dataset.v === 'paths' ? b.dataset.state : b.getAttribute('aria-pressed') === 'true'; return o; })()`);
    const cam = () => read("(() => { const c = window.__marcam.state.three.camera; return [...c.position.toArray(), c.zoom].map((x) => +x.toFixed(4)).join(','); })()");
    const plans = () => read("(window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0)");
    const plan0 = await pressed();
    check("view modes: a fresh browser plans with the part and its toolpaths (no simulated stock)", plan0.part === true && plan0.paths === "all" && plan0.stock === false && plan0.left === false, JSON.stringify(plan0));
    const cam0 = await cam();
    const p0 = await plans();
    // the simulation: the play button, then paused
    await click("#vtPlay");
    await waitFor(() => read("document.body.dataset.playback === 'open'"), "the playback open", 60000);
    await sleep(800);
    await read("(() => { if (window.__marcam.state.machining.playing) document.getElementById('simPlay').click(); return true; })()");
    const sim0 = await pressed();
    check("view modes: the simulation shows the simulated stock, no toolpaths", sim0.stock === true && sim0.paths === "off" && sim0.part === false, JSON.stringify(sim0));
    // a toggle changed there: the part on
    await click("#viewToggles button[data-v=part]");
    await sleep(200);
    await click("#simClose");
    await waitFor(() => read("document.body.dataset.playback !== 'open'"), "the playback closed", 30000);
    await sleep(300);
    const plan1 = await pressed();
    check("view modes: back to planning, planning's toggles as they were", plan1.part === true && plan1.paths === "all" && plan1.stock === false, JSON.stringify(plan1));
    // one changed in planning: the rapids on
    await click("#viewToggles button[data-v=rapids]");
    await sleep(200);
    await click("#vtPlay");
    await waitFor(() => read("document.body.dataset.playback === 'open'"), "the playback open again", 60000);
    await sleep(800);
    await read("(() => { if (window.__marcam.state.machining.playing) document.getElementById('simPlay').click(); return true; })()");
    const sim1 = await pressed();
    check("view modes: the simulation again as it was left (the part on), planning's rapids not carried", sim1.part === true && sim1.stock === true && sim1.paths === "off" && sim1.rapids === false, JSON.stringify(sim1));
    await click("#viewToggles button[data-v=part]");
    await click("#simClose");
    await waitFor(() => read("document.body.dataset.playback !== 'open'"), "the playback closed again", 30000);
    await sleep(300);
    const plan2 = await pressed();
    check("view modes: planning again with its rapids on", plan2.rapids === true && plan2.part === true && plan2.paths === "all" && plan2.stock === false, JSON.stringify(plan2));
    await click("#viewToggles button[data-v=rapids]");
    const p1 = await plans();
    const cam1 = await cam();
    check("view modes: switching planned nothing and the camera stayed", p1 === p0 && cam1 === cam0, JSON.stringify({ p0, p1, cam0, cam1 }));
    const saved = await read("({ plan: JSON.parse(localStorage.getItem('marcam.view.plan') || '{}'), sim: JSON.parse(localStorage.getItem('marcam.view.sim') || '{}') })");
    check("view modes: each set remembered in this browser", saved.plan.paths === "all" && saved.sim.paths === "off" && saved.sim.stock === true, JSON.stringify(saved));
    await clean("view modes");
  }
  // ---------------------------------------------------------------- only the selected, the playback closed
  // (Mar, 2026-12-24: the tree's operation selected and Only on showed every toolpath until the
  // playback was opened) the plate, the playback closed: an operation clicked in the tree, Only
  // clicked: its cuts alone are drawn, whichever lines draw them (the playback's own at rest, or
  // the view's without it while the operation's faces are there to pick); another operation
  // clicked: that one's; Only off: all of them again; nothing planned, the camera still
  if (want("only the selected, the playback closed")) {
    await read("localStorage.removeItem('marcam.view.plan'); localStorage.removeItem('marcam.view.sim'); true");
    await S("Page.navigate", { url });
    await appUp();
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.open && !m.busy && document.body.dataset.state === 'done'; })()"), "the plate planned", 240000 * SLACK);
    await settled();
    // the cuts a person sees: the segments drawn (not folded to a point) of the lines shown, per operation
    const seenCuts = () => read(`(() => { const st = window.__marcam.state, m = st.machining, v = st.three;
      const seen = (o) => { if (!o) return false; for (; o; o = o.parent) if (!o.visible) return false; return true; };
      const drawn = (line, k) => { const p = line.geometry.attributes.position.array, r = line.geometry.drawRange; return 2 * k >= r.start && 2 * k < r.start + r.count && (p[6 * k] !== p[6 * k + 3] || p[6 * k + 1] !== p[6 * k + 4] || p[6 * k + 2] !== p[6 * k + 5]); };
      const by = {}; let lines = "none";
      if (m.paths && m.session && seen(m.paths.cut[0])) {
        lines = "playback";
        const ids = {}; for (const o of m.session.ops) ids[o.tag] = o.project_id;
        for (let k = 0; k < m.session.segments; k++) if (drawn(m.paths.cut[0], k)) { const id = ids[m.session.path[7 * k + 6]] ?? "?"; by[id] = (by[id] || 0) + 1; }
      } else if (seen(v.cutLines) && v.cutBase) {
        lines = "view";
        for (let k = 0; k < v.cutBase.op.length; k++) if (drawn(v.cutLines, k)) { const id = v.cutBase.ids[v.cutBase.op[k]] ?? "?"; by[id] = (by[id] || 0) + 1; }
      } else if (seen(v.cutLines)) { lines = "view"; by["?"] = v.cutLines.geometry.attributes.position.count / 2; }
      return { lines, by, total: Object.values(by).reduce((a, b) => a + b, 0), sel: st.tree.selected, only: m.view.only, playback: document.body.dataset.playback === "open" }; })()`);
    const cam = () => read("(() => { const c = window.__marcam.state.three.camera; return [...c.position.toArray(), c.zoom].map((x) => +x.toFixed(4)).join(','); })()");
    const plans = () => read("(window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0)");
    const all = await seenCuts();
    const cut = Object.keys(all.by).filter((id) => id !== "?" && all.by[id] > 0);
    check("only the selected: the plate's toolpaths drawn, of two operations or more, the playback closed", cut.length >= 2 && !all.playback, JSON.stringify(all));
    const p0 = await plans();
    const steps = [];
    let cam0 = null;
    for (const id of cut.slice(0, 3)) {
      await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
      await settled();
      await sleep(600);
      cam0 ??= await cam();
      const off = await seenCuts();
      await click("#viewToggles button[data-v=only]");
      await sleep(400);
      const on = await seenCuts();
      if (!steps.length) await shot("only_selected_closed");
      steps.push({ id, off, on });
      await click("#viewToggles button[data-v=only]");
      await sleep(300);
    }
    for (const { id, off, on } of steps) {
      check(`only the selected: ${id} selected with the playback closed, Only off: its toolpath and the others' drawn`, off.sel === id && !off.playback && off.by[id] > 0 && Object.keys(off.by).length >= 2, JSON.stringify(off));
      check(`only the selected: ${id} selected with the playback closed, Only on: its toolpath alone drawn (the others' not)`, on.only && !on.playback && on.by[id] > 0 && Object.keys(on.by).every((x) => x === id) && on.by[id] === off.by[id], JSON.stringify(on));
    }
    // Only left on, another operation clicked: that one's alone; Only off: all again
    await click("#viewToggles button[data-v=only]");
    await click(`#tree .tree-op[data-op="${cut[1]}"] .tree-label`);
    await settled();
    await sleep(600);
    const moved = await seenCuts();
    check("only the selected: Only on, another operation clicked: that one's toolpath alone", moved.sel === cut[1] && moved.by[cut[1]] > 0 && Object.keys(moved.by).every((x) => x === cut[1]), JSON.stringify(moved));
    await click("#viewToggles button[data-v=only]");
    await sleep(400);
    const back = await seenCuts();
    check("only the selected: Only off again: the toolpaths drawn as before it", !back.only && JSON.stringify(back.by) === JSON.stringify(steps[1].off.by), JSON.stringify(back));
    const p1 = await plans();
    const cam1 = await cam();
    check("only the selected: nothing planned, the camera still", p1 === p0 && cam1 === cam0, JSON.stringify({ p0, p1, cam0, cam1 }));
    await clean("only the selected");
  }
  // ---------------------------------------------------------------- stock live
  // (Mar: "using the blender sliders should live update the view on the right"; "stock sizing
  // should get visual gizmos as well") the plate's Stock: its X size dragged as a scrub field (the
  // stock drawn wider in the view before it is let go, nothing applied or planned meanwhile, one
  // edit after), then its X handle in the view dragged out (the field and the stock follow live,
  // one edit after)
  if (want("stock live")) {
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].stock?.shape === 'box' && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
    await settled();
    await click("#tree [data-act=stock]");
    await waitFor(() => read("!!document.querySelector('#stockPane #stX')"), "the Stock's pane", 30000);
    await sleep(600);
    const drawnX = () => read("(() => { const v = window.__marcam.state.three; const b = new v.THREE.Box3().setFromObject(v.groups.stock); return b.isEmpty() ? null : +(b.max.x - b.min.x).toFixed(3); })()");
    const projX = () => read("(() => { const st = JSON.parse(document.getElementById('job').value).setups[0].stock; return +(st.max[0] - st.min[0]).toFixed(3); })()");
    const watch = () => read(`(() => { const j = document.getElementById('job'); const seen = window.__stockSeen = []; const at = () => { try { return JSON.stringify(JSON.parse(j.value).setups[0].stock); } catch { return null; } }; let last = at(); clearInterval(window.__stockWatch); window.__stockWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); window.__stockPlans0 = (window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0); return true; })()`);
    const seenNow = () => read("({ edits: window.__stockSeen.length, plans: (window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0) - window.__stockPlans0 })");
    const cam = () => read("(() => { const c = window.__marcam.state.three.camera; return [...c.position.toArray(), c.zoom].map((x) => +x.toFixed(3)).join(','); })()");
    const cam0 = await cam();
    // the X size dragged as a scrub field: 60 px right, ten fine steps
    const f = await read(`(() => { const e = document.getElementById('stX'); e.scrollIntoView({ block: 'center' }); const vis = ${VISIBLE}; if (!vis(e)) return null; const r = e.getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), value: +e.value }; })()`);
    check("stock live: the Stock's X size is a field on the screen", !!f, JSON.stringify(f));
    if (f) {
      const x0 = await drawnX(), p0 = await projX();
      const step = 10 ** (Math.floor(Math.log10(Math.abs(f.value)) + 1e-9) - 1);
      await watch();
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x, y: f.y });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: f.x, y: f.y, button: "left", clickCount: 1 });
      for (let i = 1; i <= 15; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: f.x + i * 4, y: f.y, button: "left", buttons: 1 });
      await sleep(500);
      const mid = { field: +(await read("document.getElementById('stX').value")), drawn: await drawnX(), ...(await seenNow()) };
      check("stock live: dragging the X size draws the stock wider at once, before it is let go", Math.abs(mid.field - (f.value + 10 * step)) < 1e-6 && Math.abs(mid.drawn - x0 - 10 * step) < 0.01, JSON.stringify({ x0, f: f.value, step, ...mid }));
      check("stock live: while it is dragged nothing is applied or planned", mid.edits === 0 && mid.plans === 0 && (await projX()) === p0, JSON.stringify(mid));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: f.x + 60, y: f.y, button: "left", clickCount: 1 });
      await sleep(1500);
      await settled();
      const after = { ...(await seenNow()), proj: await projX(), drawn: await drawnX() };
      check("stock live: let go, the stock takes the size once (one edit, planned)", after.edits === 1 && Math.abs(after.proj - mid.field) < 1e-6 && Math.abs(after.drawn - mid.field) < 0.01 && after.plans >= 1, JSON.stringify(after));
    }
    // the X handle in the view: dragged 40 px outward
    await click("#tree [data-act=stock]");
    await sleep(800);
    const h = await read(`(() => { const sh = window.__marcam.stockHandles; const p = sh?.screenOf('stX'); if (!p) return null; const v = window.__marcam.state.three; const g = sh.state.handles[0]; const w = new v.THREE.Vector3(); g.getWorldPosition(w); const q = w.clone().add(new v.THREE.Vector3(10, 0, 0)).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); const s = [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height]; const d = [s[0] - p[0], s[1] - p[1]]; const n = Math.hypot(...d) || 1; return { p, d: [d[0] / n, d[1] / n], top: (() => { const e = document.elementFromPoint(p[0], p[1]); return e?.tagName; })() }; })()`);
    check("stock live: the Stock selected, its X handle in the view", !!h && h.top === "CANVAS", JSON.stringify(h));
    if (h) {
      const v0 = +(await read("document.getElementById('stX').value"));
      const x0 = await drawnX();
      await watch();
      const [px, py] = h.p;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      for (let i = 1; i <= 10; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px + h.d[0] * 4 * i, y: py + h.d[1] * 4 * i, button: "left", buttons: 1 });
      await sleep(500);
      const mid = { field: +(await read("document.getElementById('stX').value")), drawn: await drawnX(), readout: await read("document.getElementById('stockReadout')?.textContent || ''"), ...(await seenNow()) };
      check("stock live: the handle dragged out, the field and the stock follow live", mid.field > v0 && Math.abs(mid.drawn - mid.field) < 0.01 && mid.drawn > x0 && /mm/.test(mid.readout), JSON.stringify({ v0, x0, ...mid }));
      check("stock live: while the handle is dragged nothing is applied or planned", mid.edits === 0 && mid.plans === 0, JSON.stringify(mid));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: px + h.d[0] * 40, y: py + h.d[1] * 40, button: "left", clickCount: 1 });
      await sleep(1500);
      await settled();
      const after = { ...(await seenNow()), proj: await projX(), field: +(await read("document.getElementById('stX').value")) };
      check("stock live: let go, the stock takes the handle's size once (one edit, planned)", after.edits === 1 && Math.abs(after.proj - mid.field) < 1e-6 && after.field === mid.field && after.plans >= 1, JSON.stringify(after));
    }
    check("stock live: the camera stayed where it was", (await cam()) === cam0, `${cam0} -> ${await cam()}`);
    // (Mar: "are you going to add handles to vise stock?") the plate's stock made a round bar lying
    // in its vise: its length's and diameter's handles; the length's dragged out, the field and the
    // bar follow live, one edit after
    await read("(() => { const e = document.getElementById('stType'); e.value = 'round'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].stock.radius > 0 && !!document.getElementById('stLen'); } catch { return false; } })()"), "a round bar in the vise", 30000);
    await settled();
    await click("#tree [data-act=stock]");
    await sleep(800);
    const barShown = await read("({ len: !!window.__marcam.stockHandles?.screenOf('stLen'), dia: !!window.__marcam.stockHandles?.screenOf('stDia') })");
    check("stock live: a bar in the vise has its length's and diameter's handles", barShown.len && barShown.dia, JSON.stringify(barShown));
    const hb = barShown.len ? await read(`(() => { const sh = window.__marcam.stockHandles; const p = sh.screenOf('stLen'); const h = sh.state.handles.find((x) => x.visible && x.userData.id === 'stLen'); const v = window.__marcam.state.three; const w = new v.THREE.Vector3(); h.getWorldPosition(w); const ax = h.userData.ax, sg = h.userData.sign; const q = w.clone().add(new v.THREE.Vector3(ax === 'x' ? 10 * sg : 0, ax === 'y' ? 10 * sg : 0, ax === 'z' ? 10 * sg : 0)).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); const s = [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height]; const n = Math.hypot(s[0] - p[0], s[1] - p[1]) || 1; return { p, d: [(s[0] - p[0]) / n, (s[1] - p[1]) / n] }; })()`) : null;
    if (hb) {
      const len0 = +(await read("document.getElementById('stLen').value"));
      const projLen = () => read("JSON.parse(document.getElementById('job').value).setups[0].stock.length");
      await watch();
      const [px, py] = hb.p;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      for (let i = 1; i <= 10; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px + hb.d[0] * 4 * i, y: py + hb.d[1] * 4 * i, button: "left", buttons: 1 });
      await sleep(500);
      const mid = { field: +(await read("document.getElementById('stLen').value")), proj: await projLen(), ...(await seenNow()) };
      check("stock live: the bar's length handle dragged, its field follows live, nothing applied yet", mid.field > len0 && mid.proj === len0 && mid.edits === 0 && mid.plans === 0, JSON.stringify({ len0, ...mid }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: px + hb.d[0] * 40, y: py + hb.d[1] * 40, button: "left", clickCount: 1 });
      await sleep(1500);
      await settled();
      const after = { ...(await seenNow()), proj: await projLen() };
      check("stock live: let go, the bar takes the length once", after.edits === 1 && Math.abs(after.proj - mid.field) < 1e-6, JSON.stringify(after));
    }
    await read("(() => { clearInterval(window.__stockWatch); return true; })()");
    await clean("stock live");
  }
  // ---------------------------------------------------------------- stock snaps
  // (Mar: "changing stock size with handles should have snaps, maybe 0.1mm and shift goes to fine
  // adjust") the plate's Stock: its X handle dragged out with the mouse, the size field a 0.1 mm
  // multiple at every step; then, the same drag going on, Shift pressed: the size moves in 0.01 mm
  // (some value off the 0.1 grid seen) and far less for the same pointer travel, with no jump as
  // Shift goes down; let go, one edit with the size shown
  if (want("stock snaps")) {
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].stock?.shape === 'box' && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
    await settled();
    await click("#tree [data-act=stock]");
    await waitFor(() => read("!!document.querySelector('#stockPane #stX')"), "the Stock's pane", 30000);
    await sleep(800);
    const h = await read(`(() => { const sh = window.__marcam.stockHandles; const p = sh?.screenOf('stX'); if (!p) return null; const v = window.__marcam.state.three; const g = sh.state.handles[0]; const w = new v.THREE.Vector3(); g.getWorldPosition(w); const q = w.clone().add(new v.THREE.Vector3(10, 0, 0)).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); const s = [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height]; const d = [s[0] - p[0], s[1] - p[1]]; const n = Math.hypot(...d) || 1; return { p, d: [d[0] / n, d[1] / n], pxPerMm: n / 10, top: document.elementFromPoint(p[0], p[1])?.tagName }; })()`);
    check("stock snaps: the Stock selected, its X handle in the view", !!h && h.top === "CANVAS", JSON.stringify(h));
    if (h) {
      const field = () => read("+document.getElementById('stX').value");
      const readout = () => read("document.getElementById('stockReadout')?.textContent || ''");
      const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6;
      const hundredth = (x) => Math.abs(x * 100 - Math.round(x * 100)) < 1e-6;
      await read("(() => { const j = document.getElementById('job'); const seen = window.__snapSeen = []; const at = () => { try { return JSON.stringify(JSON.parse(j.value).setups[0].stock); } catch { return null; } }; let last = at(); clearInterval(window.__snapWatch); window.__snapWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()");
      const v0 = await field();
      const [px, py] = h.p;
      // (moves of 1.7 px: a pointer's travel off any whole number of 0.1 mm)
      const at = (i) => [px + h.d[0] * 1.7 * i, py + h.d[1] * 1.7 * i];
      const move = (i, shift) => S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(i)[0], y: at(i)[1], button: "left", buttons: 1, modifiers: shift ? 8 : 0 });
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      const coarse = [];
      for (let i = 1; i <= 24; i++) {
        await move(i, false);
        coarse.push(await field());
      }
      await sleep(300);
      const c = { field: await field(), readout: await readout() };
      await shot("stock_snap_coarse");
      check("stock snaps: the handle dragged, the size a 0.1 mm multiple at every step, the readout says it",
        c.field > v0 && coarse.every(tenth) && c.readout.includes(`${c.field} mm`), JSON.stringify({ v0, ...c, coarse }));
      // Shift pressed (as a person: the key down, then the pointer goes on with it held)
      await S("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, modifiers: 8 });
      await move(24, true);
      const atPress = await field();
      const fine = [];
      for (let i = 25; i <= 48; i++) {
        await move(i, true);
        fine.push(await field());
      }
      await sleep(300);
      const f = { field: await field(), readout: await readout() };
      await shot("stock_snap_fine");
      const coarseMoved = c.field - v0, fineMoved = f.field - atPress;
      check("stock snaps: Shift pressed mid-drag, the size does not jump", Math.abs(atPress - c.field) < 1e-6, JSON.stringify({ before: c.field, atPress }));
      check("stock snaps: Shift held, the size moves in 0.01 mm (off the 0.1 grid seen) and the readout says it",
        fine.every(hundredth) && fine.some((x) => !tenth(x)) && f.readout.includes(`${f.field} mm`), JSON.stringify({ ...f, fine }));
      check("stock snaps: Shift held, the same pointer travel moves the size far less (about a tenth)",
        fineMoved > 0 && fineMoved < coarseMoved / 5, JSON.stringify({ coarseMoved: +coarseMoved.toFixed(2), fineMoved: +fineMoved.toFixed(2), pxPerMm: h.pxPerMm }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at(48)[0], y: at(48)[1], button: "left", clickCount: 1, modifiers: 8 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, modifiers: 0 });
      await sleep(1500);
      await settled();
      const after = await read("(() => { const st = JSON.parse(document.getElementById('job').value).setups[0].stock; return { edits: window.__snapSeen.length, proj: +(st.max[0] - st.min[0]).toFixed(3), field: +document.getElementById('stX').value }; })()");
      check("stock snaps: let go, the stock takes the size shown, once", after.edits === 1 && Math.abs(after.proj - f.field) < 1e-6 && after.field === f.field, JSON.stringify(after));
      await read("(() => { clearInterval(window.__snapWatch); return true; })()");
    }
    await clean("stock snaps");
  }
  // ---------------------------------------------------------------- stock transform handles
  // (Mar: "this is good, but we also need handles to translate and rotate the stock") the plate's
  // Stock, its Position handles: the X arrow dragged with the mouse, the middle-X field a 0.1 mm
  // multiple at every step and the stock drawn moved live, Shift fine (0.01 mm, no jump); let go,
  // one edit and the block moved whole. Then a square bar on the 4th axis, its Rotation ring:
  // dragged round, the Turned field whole degrees, Shift 0.1 degree, the bar's section drawn turned.
  if (want("stock transform handles")) {
    const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6;
    const hundredth = (x) => Math.abs(x * 100 - Math.round(x * 100)) < 1e-6;
    const whole = (x) => Math.abs(x - Math.round(x)) < 1e-6;
    const boxNow = () => read("(() => { const v = window.__marcam.state.three, b = new v.THREE.Box3(); v.groups.stock.traverse((o) => { if ((o.isMesh || o.isLineSegments) && !o.userData.guide && o.geometry) b.expandByObject(o); }); return b.isEmpty() ? null : { min: b.min.toArray(), max: b.max.toArray() }; })()");
    const stockNow = () => read("JSON.stringify(JSON.parse(document.getElementById('job').value).setups[0].stock)").then((t) => JSON.parse(t));
    const watchEdits = () => read("(() => { const j = document.getElementById('job'); const seen = window.__xfSeen = []; const at = () => { try { return JSON.stringify(JSON.parse(j.value).setups[0].stock); } catch { return null; } }; let last = at(); clearInterval(window.__xfWatch); window.__xfWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()");
    const dir = (id, ang) => read(`(() => { const sh = window.__marcam.stockHandles; const p = sh?.screenOf('${id}'${ang == null ? "" : `, ${ang}`}); if (!p) return null; const v = window.__marcam.state.three; const el = document.elementFromPoint(p[0], p[1]); return { p, top: el?.tagName }; })()`);
    await read("window.confirm = () => true; true");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].stock?.shape === 'box' && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
    await settled();
    await click("#tree [data-act=stock]");
    await waitFor(() => read("!!document.querySelector('#stockPane #stPX')"), "the Stock's Position fields", 30000);
    check("stock transform: the Stock's pane has the Position fields and the Handles row (Size, Position)", await read("!!document.querySelector('#stockPane #stPY') && !!document.querySelector('#stockPane #stPZ') && [...document.querySelectorAll('#stockPane [data-shmode]')].map((b) => b.dataset.shmode).join() === 'size,move'"), "");
    // (Mar: "stock handles should allow you to translate the stock") the block's position arrows are
    // there with its size handles, in the Size choice the pane opens on: no Handles click needed
    await sleep(800);
    const h = await read(`(() => { const sh = window.__marcam.stockHandles; const p = sh?.screenOf('stPX'); if (!p) return null; const v = window.__marcam.state.three; const g = sh.state.handles.find((x) => x.visible && x.userData.id === 'stPX'); const w = new v.THREE.Vector3(); g.getWorldPosition(w); const q = w.clone().add(new v.THREE.Vector3(10, 0, 0)).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); const s = [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height]; const d = [s[0] - p[0], s[1] - p[1]]; const n = Math.hypot(...d) || 1; return { p, d: [d[0] / n, d[1] / n], pxPerMm: n / 10, top: document.elementFromPoint(p[0], p[1])?.tagName, size: sh.state.handles.filter((x) => x.visible).map((x) => x.userData.id) }; })()`);
    check("stock transform: with the size handles (Size chosen), the block's Position arrows are in the view too, the X one under the pointer", !!h && h.top === "CANVAS" && h.size.join() === "stX,stY,stZ,stPX,stPY,stPZ", JSON.stringify(h));
    if (h) {
      const field = () => read("+document.getElementById('stPX').value");
      const readout = () => read("document.getElementById('stockReadout')?.textContent || ''");
      await watchEdits();
      const v0 = await field();
      const b0 = await boxNow();
      const s0 = await stockNow();
      const [px, py] = h.p;
      const at = (i) => [px + h.d[0] * 1.7 * i, py + h.d[1] * 1.7 * i];
      const move = (i, shift) => S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(i)[0], y: at(i)[1], button: "left", buttons: 1, modifiers: shift ? 8 : 0 });
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      const coarse = [];
      for (let i = 1; i <= 24; i++) {
        await move(i, false);
        coarse.push(await field());
      }
      await sleep(300);
      const c = { field: await field(), readout: await readout(), box: await boxNow(), edits: await read("window.__xfSeen.length") };
      await shot("stock_xform_move_mid");
      check("stock transform: the arrow dragged, the position a 0.1 mm multiple at every step, the readout says it", c.field > v0 && coarse.every(tenth) && c.readout.includes(`${c.field} mm`), JSON.stringify({ v0, ...c, coarse }));
      check("stock transform: the stock outline moved with it live (its middle at the field), its size the same, nothing applied yet", Math.abs((c.box.min[0] + c.box.max[0]) / 2 - c.field) < 0.05 && Math.abs((c.box.max[0] - c.box.min[0]) - (b0.max[0] - b0.min[0])) < 0.01 && c.edits === 0, JSON.stringify({ b0, box: c.box, edits: c.edits }));
      await S("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, modifiers: 8 });
      await move(24, true);
      const atPress = await field();
      const fine = [];
      for (let i = 25; i <= 48; i++) {
        await move(i, true);
        fine.push(await field());
      }
      await sleep(300);
      const f = { field: await field(), readout: await readout() };
      check("stock transform: Shift pressed mid-drag, the position does not jump", Math.abs(atPress - c.field) < 1e-6, JSON.stringify({ before: c.field, atPress }));
      check("stock transform: Shift held, the position moves in 0.01 mm (off the 0.1 grid seen) and far less for the same travel", fine.every(hundredth) && fine.some((x) => !tenth(x)) && f.field - atPress > 0 && f.field - atPress < (c.field - v0) / 5 && f.readout.includes(`${f.field} mm`), JSON.stringify({ f, fine, coarse: c.field - v0 }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at(48)[0], y: at(48)[1], button: "left", clickCount: 1, modifiers: 8 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, modifiers: 0 });
      await sleep(1500);
      await settled();
      const st = await stockNow();
      const after = { edits: await read("window.__xfSeen.length"), mid: (st.min[0] + st.max[0]) / 2, w: st.max[0] - st.min[0], w0: s0.max[0] - s0.min[0], y: [st.min[1], st.max[1]].join(), y0: [s0.min[1], s0.max[1]].join(), field: await field(), box: await boxNow() };
      check("stock transform: let go, the block moved whole (its size the same, Y and Z kept), once", after.edits === 1 && Math.abs(after.mid - f.field) < 1e-6 && Math.abs(after.w - after.w0) < 1e-6 && after.y === after.y0 && after.field === f.field && Math.abs((after.box.min[0] + after.box.max[0]) / 2 - f.field) < 0.05, JSON.stringify(after));
      // (typed too: the field is a number to type, the stock follows)
      await read("clearInterval(window.__xfWatch); true");
    }
    await click("#stockPane [data-shmode=move]");
    await sleep(800);
    check("stock transform: Handles > Position shows the position arrows alone", await read("window.__marcam.stockHandles.state.handles.filter((x) => x.visible).map((x) => x.userData.id).join() === 'stPX,stPY,stPZ'"), "");
    // (the Z arrow: the top; the field in step with it)
    const hz = await dir("stPZ");
    check("stock transform: the Z arrow is under the pointer too", !!hz && hz.top === "CANVAS", JSON.stringify(hz));
    await clean("stock transform (move)");

    // ---- a square bar on the 4th axis: the Rotation ring
    await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 3"), "the knob", 60000);
    await settled();
    await click("#tree [data-act=stock]");
    await waitFor(() => read("!!document.querySelector('#stockPane #stType')"), "the Stock's pane", 30000);
    check("stock transform: a round bar has nothing to turn (no Handles row)", await read("!document.querySelector('#stockPane [data-shmode]')"), "");
    await read("(() => { const e = document.getElementById('stType'); e.value = 'square'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].stock.shape === 'square' && !!document.getElementById('stAngle'); } catch { return false; } })()"), "a square bar", 30000);
    await settled();
    await click("#tree [data-act=stock]");
    await waitFor(() => read("!!document.querySelector('#stockPane [data-shmode=turn]')"), "the Rotation button", 30000);
    await click("#stockPane [data-shmode=turn]");
    await sleep(800);
    const ang = 40;
    const hr = await dir("stAngle", ang);
    check("stock transform: the Rotation ring in the view, under the pointer", !!hr && hr.top === "CANVAS", JSON.stringify(hr));
    if (hr) {
      const field = () => read("+document.getElementById('stAngle').value");
      const readout = () => read("document.getElementById('stockReadout')?.textContent || ''");
      const ringAt = (a) => read(`window.__marcam.stockHandles.screenOf('stAngle', ${a})`);
      await watchEdits();
      const a0 = await field();
      const b0 = await boxNow();
      const side = (await stockNow()).side;
      // the square's extent across Y and Z when turned to `a` degrees: side (|cos| + |sin|)
      const ext = (a) => side * (Math.abs(Math.cos((a * Math.PI) / 180)) + Math.abs(Math.sin((a * Math.PI) / 180)));
      const [px, py] = hr.p;
      const move = async (a, shift) => {
        const q = await ringAt(a);
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: q[0], y: q[1], button: "left", buttons: 1, modifiers: shift ? 8 : 0 });
      };
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      const coarse = [];
      for (let i = 1; i <= 8; i++) {
        await move(ang + 0.93 * i * 3.1, false);
        coarse.push(await field());
      }
      await sleep(300);
      const c = { field: await field(), readout: await readout(), box: await boxNow(), edits: await read("window.__xfSeen.length") };
      await shot("stock_xform_rotate_mid");
      const dy = c.box.max[1] - c.box.min[1], dz = c.box.max[2] - c.box.min[2];
      check("stock transform: the ring dragged, the Turned field whole degrees at every step, the readout says it", c.field !== a0 && coarse.every(whole) && c.readout.includes(`${c.field}°`), JSON.stringify({ a0, ...c, coarse }));
      check("stock transform: the bar's section drawn turned live (its extent across is that of the field's angle), nothing applied yet", Math.abs(dy - ext(c.field)) < 0.3 && Math.abs(dz - ext(c.field)) < 0.3 && c.edits === 0, JSON.stringify({ side, field: c.field, dy, dz, want: ext(c.field), b0, edits: c.edits }));
      await S("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, modifiers: 8 });
      const last = ang + 0.93 * 8 * 3.1;
      await move(last, true);
      const atPress = await field();
      const fine = [];
      for (let i = 1; i <= 10; i++) {
        await move(last + 0.9 * i * 1.37, true);
        fine.push(await field());
      }
      await sleep(300);
      const f = { field: await field(), readout: await readout() };
      check("stock transform: Shift pressed mid-drag, the angle does not jump", Math.abs(atPress - c.field) < 1e-6, JSON.stringify({ before: c.field, atPress }));
      check("stock transform: Shift held, the angle moves in 0.1 degree (off whole degrees seen) and far less for the same travel", fine.every(tenth) && fine.some((x) => !whole(x)) && Math.abs(f.field - atPress) < 3 && f.readout.includes(`${f.field}°`), JSON.stringify({ f, fine, atPress }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: px, y: py, button: "left", clickCount: 1, modifiers: 8 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, modifiers: 0 });
      await sleep(1500);
      await settled();
      const st = await stockNow();
      const after = { edits: await read("window.__xfSeen.length"), angle: st.angle, field: await field(), side: st.side };
      check("stock transform: let go, the bar takes the angle shown, once", after.edits === 1 && Math.abs(after.angle - f.field) < 1e-6 && after.field === f.field && after.side === side, JSON.stringify(after));
      await read("clearInterval(window.__xfWatch); true");
    }
    await clean("stock transform (rotate)");
  }
  // ---------------------------------------------------------------- the stock follows its handles
  // (Mar, 2027-01-01: "when postioning stock with handles, the stock needs to live update as the handles
  // are moved") a handle pressed, moved and held: the stock on the screen (whichever of the view's
  // drawings of it is shown) has gone by the handle's amount, with its jaws, its part (a carried piece)
  // and its fields, nothing applied or planned; let go: it stays there at every frame until the plan is
  // in, one edit, one plan, the engine's own drawing in the same place; Undo takes it back whole. The
  // kinds that stood still: a stock from a file, a carried piece (moved, turned, and by its Part's
  // handles), and any stock with Simulated stock on. A plain block, which did follow, with them.
  if (want("the stock follows its handles")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const SHOWN = `(() => { const v = window.__marcam.state.three, T = v.THREE;
      const vis = (o) => { for (; o; o = o.parent) if (!o.visible) return false; return true; };
      const box = (list) => { const b = new T.Box3(); for (const r of list) if (!r.userData.guide) { r.updateWorldMatrix(true, true); r.traverse((o) => o.isMesh && vis(o) && b.expandByObject(o, true)); } return b.isEmpty() ? null : [...b.min.toArray(), ...b.max.toArray()].map((x) => +x.toFixed(2)); };
      const g = v.groups, copies = (k) => (g.work?.children || []).filter((c) => c.userData.copy === k);
      return { stock: box([...g.stock.children, ...copies('outline'), ...(g.simFinal?.children || [])]), part: box([...g.part.children, ...copies('part')]), jaws: box(g.jaws?.children || []), zero: v.axes.position.toArray().map((x) => +x.toFixed(2)) }; })()`;
    const PLANS = "((window.__marcam.calls.planPreview || 0) + (window.__marcam.calls.planAndPost || 0))";
    const calls = () => read("Object.values(window.__marcam.calls).reduce((a, b) => a + b, 0)");
    const now = () => read(`(() => { const s = ${SHOWN}; const t = window.__marcam.state.tree; const val = (id) => { const e = document.getElementById(id); return e ? +e.value : null; }; return { ...s, plans: ${PLANS}, stockDef: JSON.stringify(JSON.parse(document.getElementById('job').value).setups.find((x) => x.id === t.setup).stock), fields: Object.fromEntries(['stPX', 'stX', 'stFOffX', 'stOffX', 'stRotZ'].map((id) => [id, val(id)])), cam: window.__marcam.state.three.camera.position.toArray().map((x) => +x.toFixed(3)).join() }; })()`);
    const settle = async () => {
      await sleep(700);
      await settled();
      await waitFor(() => read("!window.__marcam.state.three.drawing"), "the stock drawn", 120000 * SLACK);
      await sleep(400);
    };
    const near = (a, b, e = 0.15) => !!a && !!b && a.every((x, k) => Math.abs(x - b[k]) < e);
    const by = (b, d) => b?.map((x, k) => x + d[k % 3]);
    const along = (id, mm) => read(`(() => { const sh = window.__marcam.stockHandles; const p = sh.screenOf('${id}'); if (!p) return null; const h = sh.state.handles.find((x) => x.visible && x.userData.id === '${id}'); const v = window.__marcam.state.three; const w = new v.THREE.Vector3(); h.getWorldPosition(w); w[h.userData.ax] += ${mm} * h.userData.sign; w.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [p, [r.left + ((w.x + 1) / 2) * r.width, r.top + ((1 - w.y) / 2) * r.height]]; })()`);
    const line = ([a, b], n = 10) => Array.from({ length: n + 1 }, (_, i) => [0, 1].map((k) => a[k] + ((b[k] - a[k]) * i) / n));
    /** The points `path` dragged along with the button held (then what is there), then let go. */
    const held = async (name, path) => {
      const rest = await now(), c0 = await calls();
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: path[0][0], y: path[0][1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: path[0][0], y: path[0][1], button: "left", clickCount: 1 });
      for (const q of path.slice(1)) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: q[0], y: q[1], button: "left", buttons: 1 });
        await sleep(20);
      }
      await sleep(350);
      const mid = { ...(await now()), calls: (await calls()) - c0 };
      await shot(`stock_follows_${name}_mid`);
      // (every frame from here on: no frame may show it anywhere else, or none at all)
      await read(`(() => { const seen = window.__followSeen = []; const st = window.__followOn = {}; const at = () => { if (window.__followOn !== st) return; const t = JSON.stringify(${SHOWN}.stock); if (seen.at(-1) !== t) seen.push(t); requestAnimationFrame(at); }; at(); return true; })()`);
      const q = path.at(-1);
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: q[0], y: q[1], button: "left", clickCount: 1 });
      await settle();
      const seen = (await read("(() => { window.__followOn = null; return window.__followSeen; })()")).map((t) => JSON.parse(t));
      return { rest, mid, end: await now(), seen };
    };
    /** What every kind is held to: `moved` the stock's box where the handle has it (mid-drag). */
    const follows = (name, r, moved, e = 0.15) => {
      const said = JSON.stringify({ rest: r.rest, mid: r.mid, end: r.end });
      check(`the stock follows its handles: ${name}: held, the stock on the screen has gone with the handle`, near(r.mid.stock, moved, e), `want ${JSON.stringify(moved)} ${said}`);
      check(`the stock follows its handles: ${name}: held, nothing applied, planned or asked of the engine`, r.mid.calls === 0 && r.mid.plans === r.rest.plans && r.mid.stockDef === r.rest.stockDef && r.mid.cam === r.rest.cam, said);
      check(`the stock follows its handles: ${name}: let go, one plan, the stock, jaws, part and zero where they were drawn`, r.end.plans === r.rest.plans + 1 && r.end.stockDef !== r.rest.stockDef && near(r.end.stock, r.mid.stock, 0.55) && near(r.end.jaws, r.mid.jaws) && (r.end.part === null || near(r.end.part, r.mid.part)) && near(r.end.zero, r.mid.zero) && r.end.cam === r.rest.cam, said);
      // (half a simulated cell and the faced top: the cut stock is a little inside the block)
      check(`the stock follows its handles: ${name}: no frame after it shows the stock elsewhere, or not at all`, r.seen.every((b) => near(b, r.mid.stock, 0.55)), JSON.stringify(r.seen));
    };
    const undone = async (name, r) => {
      await read("document.activeElement?.blur?.(); true");
      await key("z", 2);
      await settle();
      const u = await now();
      check(`the stock follows its handles: ${name}: one Undo takes the drag back`, near(u.stock, r.rest.stock, 0.55) && near(u.jaws, r.rest.jaws), JSON.stringify({ rest: r.rest, undone: u }));
    };
    const plate = async () => {
      await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].stock?.shape === 'box' && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate", 240000 * SLACK);
      await settle();
      await click("#tree .tree-setup.active [data-act=stock]");
      await settle();
    };

    // ---- a block
    await plate();
    let r = await held("block", line(await along("stPX", 12)));
    let d = [r.mid.fields.stPX - r.rest.fields.stPX, 0, 0];
    check("the stock follows its handles: a block: its field says how far", d[0] > 8, JSON.stringify(d));
    follows("a block", r, by(r.rest.stock, d));
    await undone("a block", r);
    // ---- the same with Simulated stock on: the cut stock of where it was steps aside
    await click("[data-v=stock]");
    await waitFor(() => read("!!window.__marcam.state.sim && window.__marcam.state.three.groups.simFinal?.children.length > 0"), "the simulated stock", 240000 * SLACK);
    await settle();
    r = await held("simulated", line(await along("stPX", 12)));
    d = [r.mid.fields.stPX - r.rest.fields.stPX, 0, 0];
    const whole = JSON.parse(r.rest.stockDef);
    follows("a block shown simulated", r, by([...whole.min, ...whole.max], d));
    await click("[data-v=stock]");
    await settle();

    // ---- a stock from a file: a slab with a step
    await plate();
    const L = [[0, -10], [60, -10], [60, -2], [30, -2], [30, 0], [0, 0]], T = [];
    const P = (q, y) => [q[0], y, q[1]];
    for (let k = 1; k + 1 < L.length; k++) T.push([P(L[0], 0), P(L[k], 0), P(L[k + 1], 0)], [P(L[0], 40), P(L[k + 1], 40), P(L[k], 40)]);
    L.forEach((a, k) => { const b = L[(k + 1) % L.length]; T.push([P(a, 0), P(a, 40), P(b, 40)], [P(a, 0), P(b, 40), P(b, 0)]); });
    const slab = join(mkdtempSync(join(tmpdir(), "marcam-slab-")), "slab.stl");
    writeFileSync(slab, stl({ triangles: () => T }));
    await read("(() => { const s = document.getElementById('stType'); s.value = 'file'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(500);
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#stockFile" });
      await S("DOM.setFileInputFiles", { files: [slab], nodeId });
    }
    await waitFor(() => read("window.__marcam.state.three.groups.stock.children.some((o) => o.userData.carried)"), "the file's solid", 120000 * SLACK);
    await settle();
    r = await held("file", line(await along("stFOffX", 10)));
    d = [r.mid.fields.stFOffX - r.rest.fields.stFOffX, 0, 0];
    check("the stock follows its handles: a stock from a file: its Offset field follows, its jaws with it, the part stays", d[0] > 6 && near(r.mid.jaws, by(r.rest.jaws, d)) && near(r.mid.part, r.rest.part), JSON.stringify({ rest: r.rest, mid: r.mid }));
    follows("a stock from a file", r, by(r.rest.stock, d));
    await undone("a stock from a file", r);
    // (its other arrows, the ones the Part has too)
    let ax = await read("window.__marcam.handles.screenOf('translate', 'X')");
    r = await held("file_arrows", line([ax, [ax[0] + 60, ax[1]]]));
    d = [r.mid.fields.stFOffX - r.rest.fields.stFOffX, 0, 0];
    check("the stock follows its handles: a stock from a file by its long arrows: its Offset field follows", d[0] > 1, JSON.stringify(r.mid.fields));
    follows("a stock from a file by its long arrows", r, by(r.rest.stock, d));

    // ---- a carried piece, turned over: what the first setup left
    await plate();
    await click("#treeAddSetup");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups.length === 2"), "the second setup", 60000);
    await settle();
    await click("#tree .tree-setup.active [data-act=stock]");
    await settle();
    await read("(() => { const e = document.getElementById('stTurn'); e.value = 'x180'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settle();
    await waitFor(() => read("(() => { const v = window.__marcam.state.three; return v.carry?.prev && v.carry.st.turn === 'x180' && !v.drawing && v.groups.stock.children.some((o) => o.userData.carried); })()").catch(() => false), "the piece turned over", 120000 * SLACK).catch(() => {});
    await settle();
    r = await held("carried", line(await along("stOffX", 12)));
    d = [r.mid.fields.stOffX - r.rest.fields.stOffX, 0, 0];
    check("the stock follows its handles: a carried piece: its part, its jaws and its work zero go with it", d[0] > 8 && near(r.mid.part, by(r.rest.part, d)) && near(r.mid.jaws, by(r.rest.jaws, d)) && near(r.mid.zero, r.end.zero), JSON.stringify({ rest: r.rest, mid: r.mid, end: r.end }));
    follows("a carried piece", r, by(r.rest.stock, d));
    const look = await read("(() => { const g = window.__marcam.state.three.groups.stock; let solid = 0, seeThrough = 0, lines = 0; g.traverse((o) => { if (o.isLineSegments) lines++; else if (o.isMesh) o.material.transparent && o.material.opacity < 0.9 ? seeThrough++ : solid++; }); return { solid, seeThrough, lines }; })()");
    check("the stock follows its handles: a carried piece stays see-through, with its outline", look.solid === 0 && look.seeThrough === 1 && look.lines >= 1, JSON.stringify(look));
    await undone("a carried piece", r);
    // (let go and taken hold of again at once, then held still: the first drag's own drawing, come in
    // meanwhile, leaves it in the hand)
    {
      const [a, b] = line(await along("stOffX", 8), 1), c = await now();
      const mouse = (type, q, o = {}) => S("Input.dispatchMouseEvent", { type, x: q[0], y: q[1], button: "left", clickCount: 1, ...o });
      for (const [p, q] of [[a, b], [b, a.map((x, k) => 2 * b[k] - x)]]) {
        await mouse("mousePressed", p);
        for (const w of line([p, q], 6).slice(1)) await mouse("mouseMoved", w, { buttons: 1 });
        if (p === a) await mouse("mouseReleased", q), await sleep(60);
      }
      await sleep(300);
      const held2 = await now();
      await sleep(2500 * Math.min(SLACK, 4));
      const later = await now();
      await mouse("mouseReleased", a.map((x, k) => 2 * b[k] - x));
      await settle();
      const e = await now();
      const said = JSON.stringify({ c, held2, later, e });
      check("the stock follows its handles: a second drag right after the first: held still, it stays in the hand as the first one's plan comes in", held2.stock[0] - c.stock[0] > 8 && near(later.stock, held2.stock) && near(later.jaws, held2.jaws) && near(later.part, held2.part), said);
      check("the stock follows its handles: a second drag right after the first: let go, both are in the project", near(e.stock, held2.stock) && near(e.stock, by(c.stock, [e.fields.stOffX - c.fields.stOffX, 0, 0])), said);
    }
    await click("#stockPane [data-shmode=turn]");
    await sleep(800);
    const ring = [];
    for (let i = 0; i <= 10; i++) ring.push(await read(`window.__marcam.stockHandles.screenOf('stRotZ', ${40 + 2.5 * i})`));
    r = await held("carried_turn", ring);
    check("the stock follows its handles: a carried piece turned: its angle field follows", Math.abs(r.mid.fields.stRotZ) > 15, JSON.stringify(r.mid.fields));
    // (the plate's 60 x 40, turned: wider than it was)
    const a = (r.mid.fields.stRotZ * Math.PI) / 180, w = 60 * Math.cos(a) + 40 * Math.sin(a), l = 60 * Math.sin(a) + 40 * Math.cos(a);
    follows("a carried piece turned", r, [r.rest.stock[0], r.rest.stock[1], r.rest.stock[2], r.rest.stock[0] + w, r.rest.stock[1] + l, r.rest.stock[5]], 0.3);
    await click("#tree .tree-setup.active [data-act=part]");
    await settle();
    ax = await read("window.__marcam.handles.screenOf('translate', 'X')");
    r = await held("carried_part", line([ax, [ax[0] + 60, ax[1]]]));
    d = [r.end.stock[0] - r.rest.stock[0], 0, 0];
    follows("a carried piece by its Part's arrows", r, by(r.rest.stock, d));
    check("the stock follows its handles: a carried piece by its Part's arrows: it moved", d[0] > 1, JSON.stringify(d));
    await clean("the stock follows its handles");
  }
  // ---------------------------------------------------------------- probe features
  // (Mar: "probe feature needs X Y Z handles to position it") an arm of the selected probe feature dragged `mm`
  // along its axis with the real mouse, in the view's own scale there: the fields at each step, the edits made
  // before and after it is let go, the operation then
  const PROBE_OP = "JSON.parse(document.getElementById('job').value).setups[0].operations.find((x) => x.id === 'probe1')";
  const PROBE_FIELDS = "(() => { const e = document.getElementById('opForm').elements; return { x: e.x.value, y: e.y.value, top: e.top.value, depth: e.depth.value, a: e.index_a?.value ?? null }; })()";
  const probeArm = async (key, mm, { shift = false, pic = null, n = 16 } = {}) => {
    const mods = shift ? 8 : 0;
    await read(`(() => { const at = () => { try { return JSON.stringify(${PROBE_OP}); } catch { return null; } }; const seen = window.__armSeen = []; let last = at(); clearInterval(window.__armWatch); window.__armWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()`);
    const g = await read(`(() => { const v = window.__marcam.state.three, st = window.__marcam.probeHandles.state, h = st.handles.${key}; const p = window.__marcam.probeHandles.screenOf('${key}'); if (!p) return null; const a = new v.THREE.Vector3(); h.userData.pick.getWorldPosition(a); const b = a.clone().add(new v.THREE.Vector3().setComponent(${"xyz".indexOf(key)}, ${mm}).applyQuaternion(st.root.quaternion)).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return { p, q: [r.left + ((b.x + 1) / 2) * r.width, r.top + ((1 - b.y) / 2) * r.height], tag: document.elementFromPoint(p[0], p[1])?.tagName }; })()`);
    if (!g) return null;
    const was = await read(PROBE_FIELDS);
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: g.p[0], y: g.p[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: g.p[0], y: g.p[1], button: "left", clickCount: 1, modifiers: mods });
    const seen = [];
    for (let i = 1; i <= n; i++) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: g.p[0] + ((g.q[0] - g.p[0]) * i) / n, y: g.p[1] + ((g.q[1] - g.p[1]) * i) / n, button: "left", buttons: 1, modifiers: mods });
      seen.push(await read(PROBE_FIELDS));
    }
    await sleep(700);
    const mid = await read("({ edits: window.__armSeen.length, ro: document.getElementById('probeReadout')?.textContent || '', grey: !!document.getElementById('opForm').elements.top.closest('.scrub')?.classList.contains('at-default') })");
    if (pic) await shot(pic);
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: g.q[0], y: g.q[1], button: "left", clickCount: 1, modifiers: mods });
    await sleep(1200);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const after = await read(`({ edits: window.__armSeen.length, op: ${PROBE_OP}, sel: window.__marcam.state.tree.selected, error: document.getElementById('error')?.offsetParent ? document.getElementById('error').textContent.trim() : '' })`);
    await read("(() => { clearInterval(window.__armWatch); return true; })()");
    return { tag: g.tag, was, seen, last: seen[n - 1], mid, after };
  };
  // (Mar: "x and y position fields need to be scrub sliders ... 3d view should live update as it is changed") a field
  // dragged sideways with the real mouse: where the feature stands in the view at each step, the edits and the plans
  // begun before and after it is let go
  const probeScrub = async (name, px) => {
    const r = await read(`(() => { const e = document.getElementById('opForm').elements['${name}']; e.scrollIntoView({ block: 'center' }); const b = e.getBoundingClientRect(); return { p: [b.left + b.width / 2, b.top + b.height / 2], scrub: !!e.closest('.scrub') && e.dataset.scrub != null }; })()`);
    await read(`(() => { const at = () => { try { return JSON.stringify(${PROBE_OP}); } catch { return null; } }; const w = window.__fieldSeen = { edits: 0, plans: 0 }; let last = at(), busy = document.body.dataset.state === 'busy'; clearInterval(window.__fieldWatch); window.__fieldWatch = setInterval(() => { const v = at(); if (v !== last) w.edits++, (last = v); }, 10); window.__fieldObs?.disconnect(); (window.__fieldObs = new MutationObserver(() => { const b = document.body.dataset.state === 'busy'; if (b && !busy) w.plans++; busy = b; })).observe(document.body, { attributes: true, attributeFilter: ['data-state'] }); return true; })()`);
    const look = () => read(`(() => { const g = window.__marcam.probeHandles, v = window.__marcam.state.three, b = new v.THREE.Box3().setFromObject(g.state.outline), m = b.getCenter(new v.THREE.Vector3()); return { value: document.getElementById('opForm').elements['${name}'].value, at: g.screenOf('centre'), out: [m.x, m.y, m.z].map((x) => +x.toFixed(3)), size: +(b.max.x - b.min.x).toFixed(3), cam: v.camera.position.toArray().map((x) => +x.toFixed(4)).join() }; })()`);
    const was = await look();
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: r.p[0], y: r.p[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: r.p[0], y: r.p[1], button: "left", clickCount: 1 });
    const seen = [];
    for (let i = 1; i <= 8; i++) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: r.p[0] + (px * i) / 8, y: r.p[1], button: "left", buttons: 1 });
      seen.push(await look());
    }
    await sleep(700);
    const mid = await read("({ ...window.__fieldSeen })");
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: r.p[0] + px, y: r.p[1], button: "left", clickCount: 1 });
    await sleep(1200);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const after = { ...(await read("({ ...window.__fieldSeen })")), op: await read(PROBE_OP), ...(await look()) };
    await read("(() => { clearInterval(window.__fieldWatch); window.__fieldObs.disconnect(); return true; })()");
    return { scrub: r.scrub, was, seen, last: seen[7], mid, after };
  };
  /** A field scrubbed: a scrub field, the view followed before it was let go (`moved`), one edit and one plan after, the camera still. */
  const scrubOk = (d, name, moved) => d.scrub && d.last.value !== d.was.value && moved(d.was, d.last) && d.mid.edits === 0 && d.mid.plans === 0 && d.after.edits === 1 && d.after.plans === 1
    && Math.abs(d.after.op[name] - +d.last.value) < 1e-6 && d.after.value === d.last.value && [...d.seen, d.after].every((x) => x.cam === d.was.cam);
  const onGrid = (v, k) => Math.abs(v * k - Math.round(v * k)) < 1e-6;
  /** An arm's drag: only `key` moved, `mm` of it, on the grid, in one edit on release, the operation as shown. */
  const armOk = (d, key, mm, grid = 10) => {
    if (!d) return false;
    const others = ["x", "y", "top", "depth", "a"].filter((k) => k !== key);
    return d.tag === "CANVAS" && d.seen.every((f) => onGrid(+f[key], grid) && others.every((k) => f[k] === d.was[k])) && Math.abs(+d.last[key] - +d.was[key] - mm) < 0.35
      && d.mid.edits === 0 && d.after.edits === 1 && Math.abs(d.after.op[key] - +d.last[key]) < 1e-6 && d.after.sel === "probe1" && !d.after.error;
  };
  /** How near an arm's tip is to any other handle shown on the screen: the least distance (px) and which. */
  const armsApart = () => read("(() => { const g = window.__marcam.probeHandles, at = Object.keys(g.state.handles).map((k) => [k, g.screenOf(k)]).filter((x) => x[1]); let best = [1e9]; for (let i = 0; i < at.length; i++) for (let j = 0; j < i; j++) { if (at[i][0].length > 1) continue; const d = Math.hypot(at[i][1][0] - at[j][1][0], at[i][1][1] - at[j][1][1]); if (d < best[0]) best = [Math.round(d), at[i][0], at[j][0]]; } return { shown: at.map((x) => x[0]), best }; })()");
  const dbl = async (key) => {
    const p = await read(`window.__marcam.probeHandles.screenOf('${key}')`);
    for (const clickCount of [1, 2]) for (const type of ["mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", clickCount });
    await sleep(1200);
    await settled();
  };
  const lowestCut = () => read("(() => { const z = [...document.getElementById('gcode').value.matchAll(/^G[123]\\b.*?Z(-?[\\d.]+)/gm)].map((m) => +m[1]); return Math.min(...z); })()");
  // (Mar: "the features should be manually placed and moved with gizmo handles ... the operator will use
  // these features to establish the machine origin") a probe feature added from the tree's Add
  // operation, moved with its handle (the real mouse): the fields follow in 0.1 mm steps, one edit on
  // release, the G-code carries no probing; then tests/fixtures/probe_feature (a hole in setup 1, the
  // block turned over in setup 2): the second setup's Work zero lists the feature and puts the zero on it
  if (want("probe features")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "probe_feature", "probe_feature.marcam.toml");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=probe1]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await settled();
    const opCss = "#tree .tree-op[data-op=probe1] .tree-label";
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the probe feature's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await sleep(800);
    const proj = () => read("(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((x) => x.id === 'probe1'); return { x: o.x, y: o.y, width: o.width }; })()");
    const was = await proj();
    const h = await read("(() => { const p = window.__marcam.probeHandles?.screenOf('centre'); return p ? { p, top: document.elementFromPoint(p[0], p[1])?.tagName } : null; })()");
    check("probe features: the feature selected, its centre handle in the view", !!h && h.top === "CANVAS", JSON.stringify(h));
    const w = await read("(() => { const p = window.__marcam.probeHandles?.screenOf('width'); return p ? { p } : null; })()");
    check("probe features: its size handle too", !!w, JSON.stringify(w));
    if (h) {
      const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6;
      await read("(() => { const j = document.getElementById('job'); const seen = window.__probeSeen = []; const at = () => { try { return JSON.stringify(JSON.parse(j.value).setups[0].operations.find((x) => x.id === 'probe1')); } catch { return null; } }; let last = at(); clearInterval(window.__probeWatch); window.__probeWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()");
      const [px, py] = h.p;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      const seen = [];
      for (let i = 1; i <= 20; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px - 1.7 * i, y: py + 1.1 * i, button: "left", buttons: 1 });
        seen.push(await read("[+document.getElementById('opForm').elements.x.value, +document.getElementById('opForm').elements.y.value]"));
      }
      await sleep(300);
      const mid = await read("(() => ({ edits: window.__probeSeen.length, ro: document.getElementById('probeReadout')?.textContent || '' }))()");
      await shot("probe_feature_drag");
      check("probe features: dragged, X and Y follow in 0.1 mm steps and move, the readout says so, nothing applied yet",
        seen.every(([x, y]) => tenth(x) && tenth(y)) && seen[19][0] !== was.x && seen[19][1] !== was.y && mid.edits === 0 && /X .* Y /.test(mid.ro), JSON.stringify({ was, last: seen[19], ...mid }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: px - 1.7 * 20, y: py + 1.1 * 20, button: "left", clickCount: 1 });
      await sleep(1500);
      await settled();
      const after = await read("(() => ({ edits: window.__probeSeen.length, o: JSON.parse(document.getElementById('job').value).setups[0].operations.find((x) => x.id === 'probe1') }))()");
      check("probe features: let go, the operation takes the place shown, once", after.edits === 1 && Math.abs(after.o.x - seen[19][0]) < 1e-6 && Math.abs(after.o.y - seen[19][1]) < 1e-6, JSON.stringify({ after, shown: seen[19] }));
      await read("(() => { clearInterval(window.__probeWatch); return true; })()");
      // (the program: no probing code, only the cut)
      await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      // (Mar: snap the feature on the part's centre axes) dragged on towards the middle of the stock (no part in
      // this setup: X 30, 7 px to the mm), it lands on it exactly, the readout says so; Shift off the snap
      const c2 = await read("(() => { const p = window.__marcam.probeHandles.screenOf('centre'); const f = document.getElementById('opForm').elements; return { p, x: +f.x.value, y: +f.y.value }; })()");
      const pxmm = (await read("(() => { const v = window.__marcam.state.three; const a = window.__marcam.probeHandles.state.handles.centre.position.clone(); const b = a.clone(); b.x += 10; const r = v.renderer.domElement.getBoundingClientRect(); const s = (q) => { q = q.clone().project(v.camera); return [((q.x + 1) / 2) * r.width, ((1 - q.y) / 2) * r.height]; }; const p = s(a), q = s(b); return Math.hypot(q[0] - p[0], q[1] - p[1]) / 10; })()"));
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c2.p[0], y: c2.p[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: c2.p[0], y: c2.p[1], button: "left", clickCount: 1 });
      // (to about 0.4 mm short of X 30 along the screen's X: the drag's own steps are 0.1 mm)
      const dirX = await read("(() => { const v = window.__marcam.state.three; const a = window.__marcam.probeHandles.state.handles.centre.position.clone(); const b = a.clone(); b.x += 10; const r = v.renderer.domElement.getBoundingClientRect(); const s = (q) => { q = q.clone().project(v.camera); return [((q.x + 1) / 2) * r.width, ((1 - q.y) / 2) * r.height]; }; const p = s(a), q = s(b); const n = Math.hypot(q[0] - p[0], q[1] - p[1]); return [(q[0] - p[0]) / n, (q[1] - p[1]) / n]; })()");
      // (steer by the field, since perspective makes px per mm vary: aim 0.5 mm short of X 30, inside the snap)
      let goMm = 0, lastText = "";
      for (let k = 0; k < 10; k++) {
        const cur = +(await read("document.getElementById('opForm').elements.x.value"));
        if (cur === 30 || Math.abs(cur - 30.5) < 0.2) break;
        goMm += (30.5 - cur) * 0.9;
        for (let i = 1; i <= 4; i++) {
          const mm = goMm - ((30.5 - cur) * 0.9 * (4 - i)) / 4;
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c2.p[0] + dirX[0] * pxmm * mm, y: c2.p[1] + dirX[1] * pxmm * mm, button: "left", buttons: 1 });
        }
      }
      lastText = await read("document.getElementById('probeReadout')?.textContent || ''");
      const snapped = await read("+document.getElementById('opForm').elements.x.value");
      check("probe features: dragged to within 1 mm of the middle, X lands exactly on it and the readout says so", snapped === 30 && /centre/.test(lastText), JSON.stringify({ snapped, lastText, c2, pxmm }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: c2.p[0] + dirX[0] * pxmm * goMm, y: c2.p[1] + dirX[1] * pxmm * goMm, button: "left", clickCount: 1 });
      await sleep(1200);
      await settled();
      const g = await read("document.getElementById('gcode').value");
      check("probe features: the G-code is the cut, no probing code", /G1/.test(g) && !/G38|G10 L20/.test(g), g.slice(0, 200));
      // (Mar: "probe feature needs X Y Z handles to position it") an arm each
      const apart = await armsApart();
      check("probe features: an X, a Y and a Z arm in the view, none over another or over the size handle", ["x", "y", "z"].every((k) => apart.shown.includes(k)) && apart.best[0] >= 20, JSON.stringify(apart));
      const ax = await probeArm("x", 8);
      check("probe features: the X arm dragged 8 mm: X alone follows in 0.1 mm steps, one edit on release", armOk(ax, "x", 8) && /^X /.test(ax.mid.ro), JSON.stringify(ax));
      const ay = await probeArm("y", -5);
      check("probe features: the Y arm dragged 5 mm back: Y alone follows, one edit on release", armOk(ay, "y", -5) && /^Y /.test(ay.mid.ro), JSON.stringify(ay));
      const low0 = await lowestCut();
      const az = await probeArm("z", -3, { pic: "probe_feature_z_arm" });
      // (its top empty or the stock's 0 before)
      if (az) for (const f of [az.was, ...az.seen]) f.top = f.top || "0";
      check("probe features: the Z arm dragged 3 mm down: its top alone follows, its depth kept, one edit on release", armOk(az, "top", -3) && /^top Z /.test(az.mid.ro) && !az.mid.grey, JSON.stringify(az));
      const low1 = await lowestCut();
      const notes = await read("document.getElementById('gcode').value");
      check("probe features: its cut goes as much deeper, and no rapid is stopped over stock left above it", Math.abs(low1 - low0 - az.after.op.top) < 0.02 && !/rapid descent/.test(notes), JSON.stringify({ low0, low1, top: az.after.op.top }));
      await S("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, modifiers: 2 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, modifiers: 2 });
      await sleep(1200);
      await settled();
      const undone = await read(PROBE_OP);
      check("probe features: one undo puts its top back", (undone.top ?? 0) === 0 && undone.x === az.after.op.x && undone.y === az.after.op.y, JSON.stringify(undone));
      if (!(await read("!!document.getElementById('opForm') && !!window.__marcam.probeHandles.screenOf('x')"))) await click(opCss), await sleep(800);
      const fine = await probeArm("x", 10, { shift: true });
      check("probe features: with Shift the X arm goes in 0.01 mm steps at a tenth of the travel", armOk(fine, "x", 1, 100), JSON.stringify(fine));
      await dbl("x");
      const mid0 = await read(PROBE_OP);
      check("probe features: the X arm double-clicked: X at the stock's middle, the feature still selected", mid0.x === 30 && mid0.y === fine.after.op.y && (await read("window.__marcam.state.tree.selected")) === "probe1", JSON.stringify(mid0));
    }
    // (Mar: "probe feature when in "bore" -- width parameter should become diameter") each shape clicked: the
    // field's name as it is then, its value and its name in the project as they were
    const sized = () => read(`(() => { const e = document.getElementById('opForm').elements.width, l = e.closest('label'), t = [...l.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join('').trim(); return { label: t, title: l.title, value: e.value, shape: document.getElementById('opForm').elements.shape.value, width: ${PROBE_OP}.width }; })()`);
    const pickShape = async (shape) => {
      const p = await read(`(() => { const l = document.getElementById('opForm').elements.shape.closest('label'); const b = [...l.querySelectorAll('button, [role=radio]')].find((x) => x.textContent.trim() === '${shape}'); if (!b) return null; b.scrollIntoView({ block: 'center' }); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
      if (!p) return null;
      for (const type of ["mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", clickCount: 1 });
      await sleep(1000);
      await settled();
      return sized();
    };
    const named = { start: await sized() };
    for (const shape of ["pocket", "boss", "bore"]) named[shape] = await pickShape(shape);
    await shot("probe_feature_diameter");
    check("probe features: a bore's and a boss's size is called diameter, a pocket's width, as the shape is clicked; the value kept",
      named.start.label === "diameter (mm)" && named.bore?.label === "diameter (mm)" && named.boss?.label === "diameter (mm)" && named.pocket?.label === "width (mm)"
        && ["pocket", "boss", "bore"].every((k) => named[k].shape === k && named[k].value === named.start.value && named[k].width === named.start.width) && /diameter/.test(named.bore.title), JSON.stringify(named));
    // (Mar: "x and y position fields need to be scrub sliders ... 3d view should live update")
    for (const [name, px, k] of [["x", 30, 0], ["y", 120, 1]]) {
      const d = await probeScrub(name, px);
      if (name === "x") await shot("probe_feature_scrubbed");
      check(`probe features: the ${name.toUpperCase()} field is a scrub slider; dragged, the outline goes with it before it is let go, then one edit and one plan`,
        scrubOk(d, name, (a, b) => Math.abs(b.out[k] - a.out[k] - (+b.value - +a.value)) < 0.01 && Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]) > 5), JSON.stringify(d));
    }
    const sw = await probeScrub("width", 18);
    check("probe features: the diameter scrubbed: the outline grows with it before it is let go", scrubOk(sw, "width", (a, b) => Math.abs(b.size - +b.value) < 0.05 && b.size > a.size), JSON.stringify(sw));
    const st = await probeScrub("top", -36);
    check("probe features: the top scrubbed down from the stock's (its field empty, 0 shown grey): the outline goes down with it", scrubOk(st, "top", (a, b) => a.value === "" && +b.value < 0 && +b.value > -5 && Math.abs(b.out[2] - +b.value - 0.05) < 0.01), JSON.stringify(st));
    // (typed: followed as it is typed)
    const typedAt = await read("(() => { const e = document.getElementById('opForm').elements.x; e.focus(); e.select(); return window.__marcam.probeHandles.screenOf('centre'); })()");
    await S("Input.insertText", { text: "12.5" });
    const typedNow = await read("({ at: window.__marcam.probeHandles.screenOf('centre'), x: window.__marcam.probeHandles.state.now.x })");
    await sleep(1500);
    await settled();
    const typedOp = await read(PROBE_OP);
    check("probe features: X typed: the handles are there at once, then the operation", typedNow.x === 12.5 && Math.hypot(typedNow.at[0] - typedAt[0], typedNow.at[1] - typedAt[1]) > 5 && typedOp.x === 12.5, JSON.stringify({ typedAt, typedNow, x: typedOp.x }));
    await read("document.activeElement.blur(), true");
    // setup 2: its Work zero lists the feature and sits on it
    await click("#tree [data-setup=vise2] .tree-label").catch(() => {});
    await sleep(600);
    const sel = await read("(() => { const z = document.getElementById('wcsZero'); return z ? [...z.options].map((o) => o.textContent) : null; })()");
    check("probe features: the second setup's Work zero lists the probe feature", !!sel && sel.some((x) => /probe/i.test(x)), JSON.stringify(sel));
    const zero = await read("(() => JSON.parse(document.getElementById('job').value).setups[1].post?.zero)()");
    check("probe features: its zero is on that feature", zero?.on === "feature" && zero.op === "probe1", JSON.stringify(zero));
    // (Mar: "the WCS needs translation handles") the triad's X arm dragged: the offset field follows in 0.1 mm
    // steps, one edit on release, the offset in the project
    await waitFor(() => read("!!window.__marcam.tree.state.wcs.handleAt('x')"), "the triad's handles", 20000 * SLACK).catch(() => {});
    const th = await read("(() => { const p = window.__marcam.tree.state.wcs.handleAt('x'); return p ? { p, top: document.elementFromPoint(p[0], p[1])?.tagName } : null; })()");
    check("probe features: the zero's triad has its X handle in the view", !!th && th.top === "CANVAS", JSON.stringify(th));
    if (th) {
      const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6;
      await read("(() => { const j = document.getElementById('job'); const seen = window.__triadSeen = []; const at = () => { try { return JSON.stringify(JSON.parse(j.value).setups[1].post); } catch { return null; } }; let last = at(); clearInterval(window.__triadWatch); window.__triadWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()");
      const [qx, qy] = th.p;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: qx, y: qy });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: qx, y: qy, button: "left", clickCount: 1 });
      const vals = [];
      for (let i = 1; i <= 16; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: qx + 2.3 * i, y: qy, button: "left", buttons: 1 });
        vals.push(await read("+document.getElementById('wcsX').value"));
      }
      const midTriad = await read("window.__triadSeen.length");
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: qx + 2.3 * 16, y: qy, button: "left", clickCount: 1 });
      await sleep(1200);
      await settled();
      const fin = await read("(() => ({ edits: window.__triadSeen.length, origin: JSON.parse(document.getElementById('job').value).setups[1].post?.origin, field: +document.getElementById('wcsX').value }))()");
      check("probe features: the triad's X arm dragged, the offset field follows in 0.1 mm steps and moves, nothing applied until let go",
        vals.every(tenth) && vals[15] !== 0 && midTriad === 0, JSON.stringify({ vals, midTriad }));
      check("probe features: let go, the setup's offset is the one shown, in one edit", fin.edits === 1 && Math.abs((fin.origin?.[0] ?? NaN) - vals[15]) < 1e-6 && fin.field === vals[15], JSON.stringify({ fin, shown: vals[15] }));
      await read("(() => { clearInterval(window.__triadWatch); return true; })()");
    }
    await clean("probe features");
  }
  // ---------------------------------------------------------------- probe features on the 4th axis
  // (Mar: "build the 4th axis probe pocket": indexed, X and A zero) tests/fixtures/probe_feature/probe_bar: a hole
  // indexed to A 60 on a 25 mm bar. Its centre handle rides on the bar: dragged with the mouse its X follows in
  // 0.1 mm steps and its A angle in whole degrees, one edit on release; and the bar turned end for end, the second
  // setup's Work zero lists the hole with its angle, X0 on it (X -40) and A0 at A 120.
  if (want("probe features on the bar")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "probe_feature", "probe_bar.marcam.toml");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=probe1]') && document.body.dataset.state !== 'busy'"), "the bar project opened", 120000 * SLACK);
    await settled();
    const opCss = "#tree .tree-op[data-op=probe1] .tree-label";
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the probe feature's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await sleep(800);
    const at = () => read("(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((x) => x.id === 'probe1'); return { x: o.x, a: o.index_a ?? 0 }; })()");
    const was = await at();
    const h = await read("(() => { const p = window.__marcam.probeHandles?.screenOf('centre'); return p ? { p, top: document.elementFromPoint(p[0], p[1])?.tagName } : null; })()");
    check("probe features on the bar: the feature selected, its centre handle on the bar in the view", !!h && h.top === "CANVAS" && was.a === 60, JSON.stringify({ h, was }));
    if (h) {
      await read("(() => { const j = document.getElementById('job'); const seen = window.__barSeen = []; const g = () => { try { return JSON.stringify(JSON.parse(j.value).setups[0].operations.find((x) => x.id === 'probe1')); } catch { return null; } }; let last = g(); clearInterval(window.__barWatch); window.__barWatch = setInterval(() => { const v = g(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()");
      const [px, py] = h.p;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
      const seen = [];
      for (let i = 1; i <= 16; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: px + 3 * i, y: py - 1.5 * i, button: "left", buttons: 1 });
        seen.push(await read("[+document.getElementById('opForm').elements.x.value, +document.getElementById('opForm').elements.index_a.value]"));
      }
      await sleep(300);
      const mid = await read("(() => ({ edits: window.__barSeen.length, ro: document.getElementById('probeReadout')?.textContent || '' }))()");
      await shot("probe_feature_bar_drag");
      const last = seen[15];
      check("probe features on the bar: dragged, X follows in 0.1 mm steps and A in whole degrees, the readout says so, nothing applied yet",
        seen.every(([x, a]) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6 && Number.isInteger(a)) && (last[0] !== was.x || last[1] !== was.a) && mid.edits === 0 && /X .* A /.test(mid.ro), JSON.stringify({ was, last, ...mid }));
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: px + 48, y: py - 24, button: "left", clickCount: 1 });
      await sleep(1500);
      await settled();
      const after = await read("(() => ({ edits: window.__barSeen.length, o: JSON.parse(document.getElementById('job').value).setups[0].operations.find((x) => x.id === 'probe1') }))()");
      check("probe features on the bar: let go, the hole takes the X and angle shown, once", after.edits === 1 && Math.abs(after.o.x - last[0]) < 1e-6 && Math.abs((after.o.index_a ?? 0) - last[1]) < 1e-6, JSON.stringify({ after, shown: last }));
      await read("(() => { clearInterval(window.__barWatch); return true; })()");
      // (its arms: X along the bar, Z out from the axis at its angle; the angle is the centre's: no Y)
      const apart = await armsApart();
      check("probe features on the bar: an X and a Z arm, no Y, none over another", apart.shown.includes("x") && apart.shown.includes("z") && !apart.shown.includes("y") && apart.best[0] >= 20, JSON.stringify(apart));
      const ax = await probeArm("x", -8);
      check("probe features on the bar: the X arm dragged 8 mm along it: X alone follows, the angle kept, one edit on release", armOk(ax, "x", -8) && ax.after.op.index_a === ax.was.a * 1, JSON.stringify(ax));
      const az = await probeArm("z", -3, { pic: "probe_feature_bar_z_arm" });
      if (az) for (const f of [az.was, ...az.seen]) f.top = f.top || "12.5";
      check("probe features on the bar: the Z arm dragged 3 mm in: its top alone follows, one edit on release", armOk(az, "top", -3) && /^top r /.test(az.mid.ro) && !az.mid.grey, JSON.stringify(az));
      const ang = await probeScrub("index_a", -60);
      check("probe features on the bar: the index angle scrubbed: the feature goes round the bar before it is let go, then one edit and one plan", scrubOk(ang, "index_a", (a, b) => Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]) > 5), JSON.stringify(ang));
      const sx = await probeScrub("x", -18);
      check("probe features on the bar: X scrubbed: the feature goes along the bar before it is let go", scrubOk(sx, "x", (a, b) => Math.abs(b.out[0] - a.out[0] - (+b.value - +a.value)) < 0.01), JSON.stringify(sx));
      await dbl("z");
      const back = await read(PROBE_OP);
      check("probe features on the bar: the Z arm double-clicked: its top the stock's again", back.top == null && back.x === sx.after.op.x, JSON.stringify(back));
    }
    // (the bar turned end for end: the hole where it is now, in the Work zero's list)
    await click("#tree [data-setup=bar2] .tree-label");
    await waitFor(() => read("!!document.getElementById('wcsZero')"), "the Work zero field", 30000 * SLACK).catch(() => {});
    const sel = await read("(() => { const z = document.getElementById('wcsZero'); return z ? [...z.options].map((o) => o.textContent) : null; })()");
    check("probe features on the bar: the second setup's Work zero lists the hole, with its angle", !!sel && sel.some((x) => /probe .*\bA -?\d/i.test(x)), JSON.stringify(sel));
    await clean("probe features on the bar");
  }
  // ---------------------------------------------------------------- facing after a deeper cut
  // (Mar: "it doesn't seem like 3axis facing or pocket takes previous cuts into consideration and
  // recuts them") tests/fixtures/rest_facing: a pocket clears [8, 8, 32, 32] to -5, then the
  // facing takes the plate to -3. Opened as a person opens it, the facing clicked in the tree: its
  // G-code feeds round the pocket, not over it, and the program plans clean
  if (want("facing after a deeper cut")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "rest_facing", "rest_facing.marcam.toml");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=face1]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await settled();
    const opCss = "#tree .tree-op[data-op=face1] .tree-label";
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the facing's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy' && /--- facing ---/.test(document.getElementById('gcode').value)"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // the facing's feeds at depth (its G-code from its comment on): how far with the tool wholly
    // over the pocket (0.1 mm in from the tool's edge), and in all
    const fed = await read(`(() => {
      const g = document.getElementById('gcode').value;
      const k = g.indexOf('--- facing ---');
      if (k < 0) return null;
      const r = 3.175 / 2 + 0.1;
      const inside = (x, y) => x > 8 + r && x < 32 - r && y > 8 + r && y < 32 - r;
      let at = null, g1 = false, over = 0, all = 0;
      for (const line of g.slice(k).split('\\n')) {
        if (line.startsWith('(')) continue;
        const m = line.match(/\\bG0?([01])\\b/);
        if (m) g1 = m[1] === '1';
        const v = {};
        for (const [, a, n] of line.matchAll(/([XYZ])(-?[\\d.]+)/g)) v[a] = +n;
        if (!Object.keys(v).length) continue;
        const to = [v.X ?? at?.[0], v.Y ?? at?.[1], v.Z ?? at?.[2]];
        if (g1 && at && Math.abs(to[2] - at[2]) < 1e-9) {
          const l = Math.hypot(to[0] - at[0], to[1] - at[1]);
          const n = Math.max(1, Math.ceil(l / 0.1));
          for (let i = 0; i < n; i++) {
            const t = (i + 0.5) / n;
            if (inside(at[0] + (to[0] - at[0]) * t, at[1] + (to[1] - at[1]) * t)) over += l / n;
          }
          all += l;
        }
        at = to;
      }
      return { over: Math.round(over), all: Math.round(all) };
    })()`);
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE|COLLISION/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rest_facing");
    // (each stretch's way in from the air beside the pocket: a sample's worth at most)
    check("facing after a deeper cut: the facing feeds round the cleared pocket, not over it",
      !!fed && fed.all > 2000 && fed.over < 30, JSON.stringify(fed));
    check("facing after a deeper cut: the program plans clean",
      res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("facing after a deeper cut");
  }
  // ---------------------------------------------------------------- an export without the cut it skips
  // (machine safety) tests/fixtures/rest_export: the facing after the pocket skips what the pocket
  // cleared. Its NC exports in order: the facing alone, the pocket, then the facing again. Planned in
  // that order the facing skips nothing: all written. The pocket's export deleted (the pocket is in none):
  // neither facing is written, and its row says which operation to tick
  if (want("an export without the cut it skips")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "rest_export", "rest_export.marcam.toml");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=face1]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await settled();
    await waitFor(() => read("window.__marcam.planIdle() && (window.__marcam.state.result?.exports || []).length === 3"), "its exports made", 240000 * SLACK).catch(() => {});
    await settled();
    const made = () => read("(window.__marcam.state.result?.exports || []).map((e) => ({ name: e.name, refused: e.refused || null, fp: !!e.fingerprint, lines: e.lines }))");
    const ex0 = await made();
    check("an export without the cut it skips: the facing before the pocket, as its exports are: nothing skipped, all written",
      ex0.length === 3 && ex0.every((e) => e.fp && !e.refused && e.lines > 100), JSON.stringify(ex0));
    await click("#treeExports .tree-exp[data-export='2-pocket'] .tree-label");
    await sleep(300);
    await click("#expDelete");
    await sleep(500);
    await settled();
    await waitFor(() => read("window.__marcam.planIdle() && (window.__marcam.state.result?.exports || []).length === 2"), "its exports made", 60000 * SLACK).catch(() => {});
    const ex = await made();
    const rows = await read(`(() => { const vis = ${VISIBLE}; return [...document.querySelectorAll('#treeExports .tree-exp')].map((r) => { r.scrollIntoView({ block: 'nearest' }); return { text: vis(r) ? r.textContent.replace(/\\s+/g, ' ').trim() : '', title: [...r.querySelectorAll('[title]')].map((e) => e.title).join(' | ') }; }); })()`);
    await shot("export_refused");
    check("an export without the cut it skips: the pocket in no export: neither facing is written, and each says to tick the pocket",
      ex.length === 2 && ex.every((e) => !e.fp && /face1/.test(e.refused || "") && /Tick pocket1/.test(e.refused || "")), JSON.stringify(ex));
    check("an export without the cut it skips: its rows in the tree say not written (⚠), with why",
      rows.length === 2 && rows.every((r) => /⚠ not written/.test(r.text) && /Tick pocket1/.test(r.title)), JSON.stringify(rows));
    await clean("an export without the cut it skips");
  }
  // (full-19, Ubuntu: "X, Y and Z -90° clicked at once", the Z press landed beside its button) the
  // part's size, longer after a turn, wrapped to two lines as it came in and moved the buttons under
  // it down a line while the person was clicking. The settings panel made as narrow as the new size
  // wraps in and the old does not (the splitter dragged, as a person does): a turn clicked, the Z
  // buttons watched every 25 ms until the new size is in: they never move
  if (want("the part pane's buttons stay put")) {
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
    await settled();
    await click("#tree .tree-setup.active [data-act=part]");
    const size = () => read("document.getElementById('ptSize')?.textContent || ''");
    const sizeIn = async (not) => waitFor(async () => { const t = await size(); return /^Size [0-9]/.test(t) && t !== not ? t : null; }, "the part's size", 60000).catch(() => "");
    const t1 = await sizeIn("");
    const turn = (deg) => click(`[data-preset=turn][data-axis=X][data-deg="${deg}"]`);
    // the size after the turn, then back
    await turn(-90);
    const t2 = await sizeIn(t1);
    await turn(90);
    await sizeIn(t2);
    await settled();
    // how wide each is in the size line's own font (the page's canvas measures it)
    const wOf = (t) => read(`(() => { const e = document.getElementById('ptSize'); const c = document.createElement('canvas').getContext('2d'); c.font = getComputedStyle(e).font; return c.measureText(${JSON.stringify(t)}).width; })()`);
    const [w1, w2] = [await wOf(t1), await wOf(t2)];
    // the panel dragged narrower until the size line is between the two
    const want_ = (w1 + w2) / 2;
    const lineW = () => read("document.getElementById('ptSize').clientWidth");
    const bar = await read("(() => { const r = document.getElementById('splitLeft').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
    await drag(bar, [bar[0] - ((await lineW()) - want_), bar[1]], 10);
    await sleep(600);
    const narrowed = await lineW();
    await click("#tree .tree-setup.active [data-act=part]");
    await sleep(600);
    // a turn clicked; Z's buttons watched until the new size is in (every 25 ms by a timer, each read
    // laying the page out: GitHub's ubuntu runner, 12-07, drew 18 frames in the 8 s, too few to tell, where
    // the frames had been the clock)
    await read(`(() => { const L = (window.__zRects = []); const t0 = performance.now(); const tick = () => { const b = document.querySelector('[data-preset=turn][data-axis=Z][data-deg="-90"]'); if (b) L.push([Math.round(b.getBoundingClientRect().top), document.getElementById('ptSize')?.textContent || '']); if (performance.now() - t0 < 8000) setTimeout(tick, 25); }; tick(); return true; })()`);
    await turn(-90);
    await sizeIn(t1);
    await sleep(1500);
    const seen = await read("window.__zRects");
    const tops = seen.map(([y]) => y);
    const moved = Math.max(...tops) - Math.min(...tops);
    // (watched through the change: read with the old size in, then with the new; full-25, both GitHub
    // runners: too few samples in the 8 s for the count of 20 asked before, where a busy page lets the
    // 25 ms timer run seldom)
    const before = seen.filter(([, t]) => t === t1).length;
    const after = seen.filter(([, t]) => t === t2).length;
    await shot("part_pane_size_line");
    // (GitHub's ubuntu runner, 12-07: red, its numbers past the 300 characters a summary keeps; the
    // ones that tell why first, and the tops seen)
    check("the part's size longer after a turn, the panel as narrow as it wraps in: the buttons under it do not move as it comes in (none lost to a click)",
      w2 > w1 + 8 && Math.abs(narrowed - want_) < 12 && before > 0 && after > 0 && moved === 0, JSON.stringify({ moved, samples: tops.length, before, after, narrowed, want: Math.round(want_), w1: Math.round(w1), w2: Math.round(w2), tops: [...new Set(tops)].slice(0, 8), t1, t2 }));
    // (the panel back as it was: the sections after this one see it at its usual width)
    await read("(() => { localStorage.removeItem('marcam.split'); return true; })()");
    await clean("the part pane's buttons stay put");
  }
  // (Mar: "Stock margin field must NOT be hidden under More; put it right alongside the Fit to part
  // button") the plate in a vise: the Stock's pane shows Margin on Fit to part's own row, nothing to
  // unfold; 0 typed there and Fit to part clicked: the block the part's own size
  if (want("margin beside fit to part")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    // (the plate: a part's mesh in a 3-axis vise; the knob example is a revolved profile on the 4th axis now)
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    if (!(await read("/vise/i.test(document.querySelector('#tree .tree-setup.active')?.textContent || '')"))) {
      await click("#tree .tree-setup.active [data-act=setup]");
      await sleep(600);
      await click(".sd-kind", "3-axis vise");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await sleep(800);
    const row = await read(`(() => { const vis = ${VISIBLE}; const m = document.getElementById('stMargin'), f = document.getElementById('stFit'); if (!m || !f) return null; const a = m.getBoundingClientRect(), b = f.getBoundingClientRect(); return { margin: vis(m), fit: vis(f), sameRow: a.top < b.bottom && b.top < a.bottom, inDetails: !!m.closest('details.op-more'), more: !!document.querySelector('#stockPane #stMore') }; })()`);
    await click("#stMargin");
    await key("a", 2);
    await type("0");
    await sleep(500);
    await click("#stFit");
    await settled();
    const sizes = await read("(() => { const d = JSON.parse(document.getElementById('job').value); const s = d.setups.find((x) => x.id === window.__marcam.state.tree.setup); return { stock: s.stock, part: document.getElementById('ptSize')?.textContent || null }; })()");
    await shot("margin_beside_fit");
    const st = sizes.stock;
    const size = st?.shape === "box" ? [0, 1].map((k) => +(st.max[k] - st.min[k]).toFixed(3)) : null;
    // (the knob's own size across, from its Part pane)
    await click("#tree .tree-setup.active [data-act=part]");
    const ps = await waitFor(async () => /^Size [0-9]/.test(await read("document.getElementById('ptSize')?.textContent || ''")) && read("document.getElementById('ptSize').textContent"), "the part's size", 60000).catch(() => "");
    const part = /^Size ([0-9.]+) x ([0-9.]+)/.exec(ps)?.slice(1).map(Number);
    check("the Stock's Margin on Fit to part's row, nothing to unfold; 0 there and Fit to part: the block the part's own size across",
      !!row && row.margin && row.fit && row.sameRow && !row.inDetails && !row.more && !!size && !!part && Math.abs(size[0] - part[0]) < 0.01 && Math.abs(size[1] - part[1]) < 0.01, JSON.stringify({ row, size, part, ps }));
    await clean("margin beside fit to part");
  }
  // (the chuck and tailstock toggles: on a 4th-axis setup only; their button style hid them never)
  if (want("chuck toggles only on the 4th axis")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const load = async (ex) => {
      await read(`(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = '${ex}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await click("#loadExample");
      await settled();
    };
    const toggles = () => read(`(() => { const vis = ${VISIBLE}; return ['chuck', 'tailstock'].filter((k) => vis(document.querySelector('button[data-v=' + k + ']'))); })()`);
    await load("plate");
    const vise = await toggles();
    await shot("toggles_vise");
    await load("knob");
    // (GitHub's ubuntu runner, 12-06: none read at once after the knob loaded, twice; on the PC
    // there at once) as a person waits for the bar to show what the new setup has
    const rotary = await waitFor(async () => { const t = await toggles(); return t.includes("chuck") && t; }, "the 4th axis's toggles", 30000 * SLACK).catch(() => toggles());
    const tail = await read("(() => { const d = window.__marcam.state.tree?.doc; const j = JSON.parse(document.getElementById('job').value); return !!(d?.setups?.[0]?.holding?.tailstock ?? j.setups?.[0]?.holding?.tailstock ?? j.holding?.tailstock); })()");
    check("The chuck and tailstock view toggles: none on a vise setup; the chuck's (and the tailstock's when it has one) on the 4th axis",
      vise.length === 0 && rotary.includes("chuck") && rotary.includes("tailstock") === tail, JSON.stringify({ vise, rotary, tail }));
    await clean("chuck toggles only on the 4th axis");
  }
  // (Mar: "need a fixturing option that's none, so no fixture") the plate in its vise: Fixture
  // None picked: the jaws gone from the view and the Fixture line says None, nothing to size,
  // the project keeps it; Vise again: the jaws back. The knob on the 4th axis: None, and the
  // chuck's and tailstock's view toggles go
  if (want("no fixture")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const jaws = () => read("(() => { const g = window.__marcam.state.three.groups.jaws; return g ? g.children.filter((c) => c.userData.jaw).length : 0; })()");
    const preset = async (v) => {
      await read(`(() => { const s = document.getElementById('fxPreset'); s.value = '${v}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    await click("#tree .tree-setup.active [data-act=fixture]");
    await settled();
    const before = await jaws();
    const offered = await read("[...(document.getElementById('fxPreset')?.options || [])].map((o) => o.textContent).join(',')");
    await preset("none");
    const none = await read(`(() => { const vis = ${VISIBLE}; const s = JSON.parse(document.getElementById('job').value).setups[0]; const line = document.querySelector('#tree .tree-setup.active [data-act=fixture]')?.textContent || ''; return { saved: s.holding?.none === true, line: line.trim().slice(0, 40), sizes: [...document.querySelectorAll('#fixturePane input')].filter(vis).length, said: document.querySelector('#fixturePane .muted.small')?.textContent || '' }; })()`);
    const after = await jaws();
    await shot("fixture_none_vise");
    await preset("vise");
    const back = await jaws();
    check("Fixture None in a vise: the jaws gone from the view, nothing to size, said so, kept in the project; Vise again: the jaws back",
      offered === "Vise,None" && before === 2 && after === 0 && none.saved && /None/.test(none.line) && none.sizes === 0 && /^Nothing drawn/.test(none.said) && back === 2, JSON.stringify({ offered, before, after, back, ...none }));
    // the 4th axis: the knob; None: no chuck or tailstock toggles in the view's bar
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    await click("#tree .tree-setup.active [data-act=fixture]");
    await settled();
    await preset("chuck_tailstock");
    const toggles = () => read(`(() => { const vis = ${VISIBLE}; return ['chuck', 'tailstock'].filter((k) => vis(document.querySelector('button[data-v=' + k + ']'))); })()`);
    const held = await toggles();
    await preset("none");
    const free = await toggles();
    const fx = await read("JSON.parse(document.getElementById('job').value).setups[0].holding");
    await shot("fixture_none_rotary");
    check("Fixture None on the 4th axis: the chuck's and tailstock's view toggles gone; the sizes kept for when one is picked again",
      held.length === 2 && free.length === 0 && fx.none === true && fx.tailstock === true, JSON.stringify({ held, free, fx }));
    await clean("no fixture");
  }
}
