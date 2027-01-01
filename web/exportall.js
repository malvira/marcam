// "Export all NC" (Mar, 2027-01-01: "there needs to be an 'export all NC' button. and an option to
// export for all setups and a way to export per setup"): every NC export of the project, or of one
// setup, written in one go. Where the browser lets a page write into a folder (Chrome, Edge) the
// folder is asked for once; elsewhere they are downloaded as one zip (a single file as it is).
//
// The G-code is the one the export's own Write writes (see exports.js): the engine posts it with the
// setup's plan. The page holds one setup's results at a time, so another setup's are those kept from
// when it was last shown, as long as nothing they are made from changed; a setup with none is planned
// once, on a worker of its own (exportsNow and planExports in app.js). What cannot be written whole
// and up to date (paused, in error, refused, its setup not planned) is left out and said, with why;
// the others are written all the same.

import { canPickFile, exportKey, getHandle, putHandle } from "./exports.js";
import { fileName } from "./project.js";

const lower = (x) => x.toLowerCase();

/** Where each export goes, by setup id and export name: { dir, file, path }. With several setups each
 *  has a folder of its own, named after it: two setups' exports often have the same default name
 *  (1-T1-Facing in each), and a name that changed with the other setups would leave old files about.
 *  The same whether every setup or only one is exported, so one never writes over another's. Names
 *  that differ only in case are told apart too (Windows and macOS take them as one file). */
export function exportPlaces(doc) {
  const setups = doc?.setups || [];
  const dirs = new Set();
  const free = (base, taken) => {
    let name = base;
    for (let k = 2; taken(lower(name)); k++) name = `${base}-${k}`;
    return name;
  };
  return new Map(setups.map((s) => {
    const dir = setups.length > 1 ? free(fileName(s.name || s.id) || fileName(s.id) || "setup", (x) => dirs.has(x)) : "";
    dirs.add(lower(dir));
    const names = (s.exports || []).map((e) => e.name);
    const all = new Set(names.map(lower)), used = new Set();
    return [s.id, new Map(names.map((name) => {
      const own = used.has(lower(name)) ? free(name, (x) => used.has(x) || all.has(x)) : name;
      used.add(lower(own));
      const file = `${own}.nc`;
      return [name, { dir, file, path: dir ? `${dir}/${file}` : file }];
    }))];
  }));
}

let crcTable = null;
function crc32(bytes) {
  crcTable ||= Uint32Array.from({ length: 256 }, (_, n) => {
    for (let k = 0; k < 8; k++) n = n & 1 ? (n >>> 1) ^ 0xedb88320 : n >>> 1;
    return n;
  });
  let c = 0xffffffff;
  for (const b of bytes) c = crcTable[(c ^ b) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
/** A zip of `files` ([{ path, text }]), stored: its parts, for a Blob. */
export function zipParts(files, at = new Date()) {
  const enc = new TextEncoder();
  const time = (at.getHours() << 11) | (at.getMinutes() << 5) | (at.getSeconds() >> 1);
  const date = (Math.max(0, at.getFullYear() - 1980) << 9) | ((at.getMonth() + 1) << 5) | at.getDate();
  const parts = [], dir = [];
  let offset = 0;
  // (the fields a file's own header and its entry in the directory share: version, flags (names in
  // UTF-8), stored, time, date, crc, sizes, the name's length, no extra field)
  const shared = (dv, o, name, data, crc) => {
    dv.setUint16(o, 20, true);
    dv.setUint16(o + 2, 0x800, true);
    dv.setUint16(o + 6, time, true);
    dv.setUint16(o + 8, date, true);
    dv.setUint32(o + 10, crc, true);
    dv.setUint32(o + 14, data.length, true);
    dv.setUint32(o + 18, data.length, true);
    dv.setUint16(o + 22, name.length, true);
  };
  for (const f of files) {
    const name = enc.encode(f.path), data = enc.encode(f.text), crc = crc32(data);
    const h = new DataView(new ArrayBuffer(30));
    h.setUint32(0, 0x04034b50, true);
    shared(h, 4, name, data, crc);
    const c = new DataView(new ArrayBuffer(46));
    c.setUint32(0, 0x02014b50, true);
    c.setUint16(4, 20, true);
    shared(c, 6, name, data, crc);
    c.setUint32(42, offset, true);
    parts.push(new Uint8Array(h.buffer), name, data);
    dir.push(new Uint8Array(c.buffer), name);
    offset += 30 + name.length + data.length;
  }
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, dir.reduce((n, b) => n + b.length, 0), true);
  end.setUint32(16, offset, true);
  return [...parts, ...dir, new Uint8Array(end.buffer)];
}

/** Why export `e` of setup `s` cannot be written, or null: `r` its entry in the setup's plan, `paused`
 *  its operations paused or waiting on a paused one. An operation turned off is left out, as the
 *  export's own Write does; one that should be there and is not planned is an error. */
export function whyNot(s, e, r, paused = []) {
  if (paused.length) return `${paused.join(", ")} ${paused.length === 1 ? "is" : "are"} paused or waiting on a paused operation: click the pause mark in the tree to resume.`;
  if (r?.refused) return r.refused.replace(/^Not written: /, "");
  const failed = (r?.missing || []).map((id) => s.operations.find((o) => o.id === id)).filter((o) => o && o.enabled !== false);
  if (failed.length) return `${failed.map((o) => `${o.id} is not planned${o.error ? ` (${o.error})` : ""}`).join("; ")}.`;
  if (!r?.fingerprint) return "nothing to write: none of its operations is planned.";
  return null;
}

/** Whether a page may write into a folder the person chooses. */
const canPickFolder = () => canPickFile() && typeof window.showDirectoryPicker === "function";

function download(name, parts, type) {
  const url = URL.createObjectURL(new Blob(parts, { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}

/** The button and its choice of setups, and the export itself (`t`: the tree's state). */
export function setupExportAll({ t, $, esc, commit, exportsBehind, postExportsNow }) {
  const app = window.__marcam;
  const label = (s) => s.name || s.id;
  const count = (setups) => setups.reduce((n, s) => n + (s.exports?.length || 0), 0);
  const files = (n) => `${n} NC file${n === 1 ? "" : "s"}`;
  /** The setup chosen beside the button, as long as it is there (null: all). */
  const scope = () => (t.doc.setups.some((s) => s.id === t.expScope) ? t.expScope : null);
  const among = (only) => t.doc.setups.filter((s) => only == null || s.id === only);

  function button() {
    if (t.expAll) return { text: "Cancel export", title: "Stop: nothing more is written", off: false };
    const n = count(among(scope()));
    return { text: "Export all NC", title: n ? `Write ${files(n)}: every NC export of ${scope() == null ? "every setup" : "the setup chosen"}` : "No NC export yet: + New under a setup's NC exports makes one", off: !n };
  }
  /** The row under the setups: the button, and which setups (when there are several). */
  function row() {
    const b = button(), one = scope();
    const pick = t.doc.setups.length > 1
      ? `<select id="exportAllOf" aria-label="Which setups' NC exports" title="Which setups' NC exports" ${t.expAll ? "disabled" : ""}><option value="">All setups</option>${t.doc.setups.map((s) => `<option value="${esc(s.id)}" ${s.id === one ? "selected" : ""}>${esc(label(s))}</option>`).join("")}</select>` : "";
    return `<div class="row small export-all"><button type="button" id="exportAll" title="${esc(b.title)}" ${b.off ? "disabled" : ""}>${b.text}</button>${pick}</div>`;
  }
  /** A setup's own, on its line (when it has exports). */
  const ofSetup = (s) => (s.exports?.length ? `<button type="button" class="setup-exp" data-act="exportsetup" ${t.expAll ? "disabled" : ""} aria-label="Export all NC of ${esc(label(s))}" title="Export all NC of this setup (${files(s.exports.length)})">⤓</button>` : "");
  /** The buttons as they are now (the tree not drawn again). */
  function draw() {
    const el = $("exportAll");
    if (el && t.doc) {
      const b = button();
      el.textContent = b.text;
      el.title = b.title;
      el.disabled = b.off;
    }
    if ($("exportAllOf")) $("exportAllOf").disabled = !!t.expAll;
    for (const x of document.querySelectorAll("#tree .setup-exp")) x.disabled = !!t.expAll;
  }
  function choose(id) {
    t.expScope = id || null;
    draw();
  }

  /** A dialog with `html` in it and `buttons` [[value, text]...] (the last one focused): the value of
   *  the one clicked ("" for Escape). */
  function ask(id, title, html, buttons) {
    const dlg = document.createElement("dialog");
    dlg.id = id;
    dlg.className = "tool-dialog export-dialog";
    dlg.innerHTML = `<form method="dialog"><h3>${esc(title)}</h3>${html}<div class="row">${buttons.map(([v, text], i) => `<button value="${v}" ${i === 0 ? 'class="primary"' : ""} ${i === buttons.length - 1 ? "autofocus" : ""}>${esc(text)}</button>`).join(" ")}</div></form>`;
    document.body.appendChild(dlg);
    return new Promise((resolve) => {
      dlg.addEventListener("close", () => (dlg.remove(), resolve(dlg.returnValue)), { once: true });
      dlg.showModal();
    });
  }
  const list = (items) => `<ul class="small">${items.map((x) => `<li>${x}</li>`).join("")}</ul>`;

  const pausedIn = (s, e) => app.pausedAmong?.(s.id, e.operations) || [];
  /** Whether setup `s` has an export that a plan of it could write. */
  const wantsPlan = (s) => (s.exports || []).some((e) => !pausedIn(s, e).length && e.operations.some((id) => s.operations.find((o) => o.id === id && o.enabled !== false)));
  /** The exports of `only` (null: all) as they are now: { ready, failed, issues, unseen }; null while a setup's
   *  G-code is not current. Nothing is awaited in it: all of one state of the project. */
  function collect(only) {
    const places = exportPlaces(t.doc);
    const out = { ready: [], failed: [], issues: [], unseen: [] };
    for (const s of among(only)) {
      if (!s.exports?.length) continue;
      const plan = wantsPlan(s) ? app.exportsNow(s.id) : { exports: [] };
      if (!plan) return null;
      for (const e of s.exports) {
        const at = places.get(s.id).get(e.name);
        const r = plan.exports?.find((x) => x.name === e.name);
        const paused = pausedIn(s, e);
        const why = plan.error && !paused.length ? `${label(s)} could not be planned: ${plan.error}` : whyNot(s, e, r, paused);
        if (why) out.failed.push({ path: at.path, why });
        else out.ready.push({ ...at, sid: s.id, name: e.name, key: exportKey(t.doc.name || "untitled", s.id, e.name), text: r.gcode, fingerprint: r.fingerprint, rapids: (plan.rapids || []).filter((o) => e.operations.includes(o.id)) });
      }
      // (a setup not shown: what its plan warns of is not on the screen)
      if (plan.issues && s.id !== t.setup) out.issues.push(`${label(s)} has ${plan.issues} error${plan.issues === 1 ? "" : "s"}: open it to see ${plan.issues === 1 ? "it" : "them"} before you run its files`);
      if (plan.exports.length && !plan.simulated) out.unseen.push(label(s));
    }
    return out;
  }
  /** [`collect`], once every setup's toolpaths are current; null when stopped. */
  async function gather(me) {
    for (let n = 0; n < 10; n++) {
      await Promise.race([app.whenSettled(), me.stopped]);
      if (me.over()) return null;
      const shown = among(me.only).find((s) => s.id === t.setup);
      // (the exports put in another order, or edited, just before: posted as they are now)
      if (shown && exportsBehind(shown)) await postExportsNow();
      for (const { id } of among(me.only)) {
        if (me.over()) return null;
        const s = t.doc.setups.find((x) => x.id === id);
        if (!s?.exports?.length || !wantsPlan(s) || app.exportsNow(id)) continue;
        app.setStatus(`Export all NC: planning ${label(s)}...`, "busy");
        await app.planExports(id);
      }
      if (me.over()) return null;
      const got = app.planIdle() ? collect(me.only) : null;
      if (got) return got;
    }
    throw new Error("the project kept changing. Try again");
  }

  /** The files of `ready` already in the folder that are not what their export wrote last. */
  async function othersIn(root, ready) {
    const out = [];
    for (const f of ready) {
      try {
        const dir = f.dir ? await root.getDirectoryHandle(f.dir) : root;
        const there = await dir.getFileHandle(f.file);
        const e = t.doc.setups.find((s) => s.id === f.sid)?.exports?.find((x) => x.name === f.as.name);
        const own = e?.posted ? await getHandle(f.key) : null;
        if (!(own && (await own.isSameEntry?.(there)))) out.push(f.path);
      } catch (e) {
        // (not there; anything else is said when it is written)
        if (e?.name === "TypeMismatchError") out.push(f.path);
      }
    }
    return out;
  }
  async function writeInto(root, f) {
    const dir = f.dir ? await root.getDirectoryHandle(f.dir, { create: true }) : root;
    const had = await dir.getFileHandle(f.file).then(() => true, () => false);
    const handle = await dir.getFileHandle(f.file, { create: true });
    try {
      const w = await handle.createWritable();
      try {
        await w.write(f.text);
      } catch (e) {
        await w.abort?.().catch(() => {});
        throw e;
      }
      await w.close();
    } catch (e) {
      // (an empty file where there was none: not left there)
      if (!had) await dir.removeEntry?.(f.file).catch(() => {});
      throw e;
    }
    // (the export's own Write goes there from now on, as after its Save as...)
    await putHandle(f.key, handle);
  }

  /** Every NC export written (`only`: of that setup). Called from the click itself: the browser opens
   *  the folder's chooser only for one. A click while it runs stops it. */
  async function run(only = null) {
    if (t.expAll) return t.expAll.stop();
    if (!t.doc || !count(among(only))) return;
    const gen = t.gen;
    const me = { only, off: false, over: () => me.off || t.gen !== gen };
    me.stopped = new Promise((r) => (me.stop = () => ((me.off = true), app.dropExports("cancelled"), r())));
    t.expAll = me;
    app.retryExports();
    const tracked = [];
    const nothing = () => {
      if (t.gen !== gen) return;
      const said = "Export cancelled: nothing written", idle = app.planIdle();
      // (toolpaths still being updated: busy until they are, unless their plan says so itself)
      app.setStatus(said, idle ? "done" : "busy");
      if (!idle) app.whenSettled().then(() => $("status").textContent === said && app.setStatus(said, "done"));
    };
    try {
      let root = null;
      if (canPickFolder()) {
        try {
          root = await window.showDirectoryPicker({ id: "marcam-nc", mode: "readwrite" });
        } catch (e) {
          if (e?.name === "AbortError") return;
          // (not allowed here, as in a frame: downloaded)
        }
      }
      if (me.over()) return;
      draw();
      app.setStatus("Export all NC: waiting for the toolpaths...", "busy");
      const got = await gather(me);
      if (!got) return nothing();
      const { ready, failed, issues, unseen } = got;
      // (renamed until they are written, by a drag: see moveExport)
      for (const f of ready) {
        f.as = { sid: f.sid, name: f.name };
        tracked.push(f.as);
        (t.expWrites ||= new Set()).add(f.as);
      }
      const rapids = { ops: ready.flatMap((f) => f.rapids.map((o) => ({ ...o, name: `${f.path}, ${o.name}` }))), more: 0 };
      if (!(await app.confirmRapids("the NC files", rapids))) return nothing();
      const written = [];
      let where = "";
      if (root && ready.length) {
        const others = await othersIn(root, ready);
        if (others.length && (await ask("exportReplace", "Replace files?", `<div class="small">Already in the folder ${esc(root.name)}, and not what these exports wrote last:</div>${list(others.map(esc))}`, [["replace", "Replace"], ["", "Cancel"]])) !== "replace") return nothing();
      }
      if (me.over()) return nothing();
      if (root) {
        where = `the folder ${root.name}`;
        for (const f of ready) {
          try {
            if (me.over()) throw new Error("the export was cancelled.");
            await writeInto(root, f);
            written.push(f);
          } catch (e) {
            failed.push({ path: f.path, why: e.message });
          }
        }
      } else if (ready.length) {
        const s = t.doc.setups.find((x) => x.id === only);
        const zip = ready.length > 1;
        where = zip ? `${[t.doc.name || "untitled", ...(s && t.doc.setups.length > 1 ? [label(s)] : []), "nc"].map(fileName).filter(Boolean).join("_")}.zip` : ready[0].file;
        download(where, zip ? zipParts(ready) : [ready[0].text], zip ? "application/zip" : "text/plain");
        written.push(...ready);
      }
      // (another project opened meanwhile: nothing of this one to mark)
      if (t.gen !== gen) return;
      const now = new Date().toISOString();
      for (const f of written) {
        const e = t.doc.setups.find((x) => x.id === f.sid)?.exports?.find((x) => x.name === f.as.name);
        if (!e) continue;
        e.posted = f.fingerprint;
        e.posted_at = now;
        if (f.as.name === f.name) delete e.posted_as;
        else e.posted_as = f.name;
      }
      if (written.length) await commit({ label: `Wrote ${files(written.length)}.`, display: true });
      const all = written.length + failed.length;
      const said = written.length ? `Wrote ${failed.length ? `${written.length} of ${files(all)}` : files(all)} to ${where}` : "No NC file written";
      const notes = [...issues, ...(unseen.length ? [`Rapids through the stock are not checked in ${unseen.join("; ")}: not simulated yet`] : [])];
      app.setStatus([said, ...notes].join(". "), failed.length || issues.length ? "error" : "done");
      // (over: the buttons as they were, behind what is said)
      t.expAll = null;
      draw();
      if (failed.length || issues.length) {
        const ok = written.length ? `<div class="small">Written to ${esc(where)}:</div>${list(written.map((f) => `<span class="ok">✓</span> ${esc(f.path)}`))}` : "";
        await ask("exportReport", said, `${failed.length ? `<div class="small">Not written:</div>${list(failed.map((f) => `<span class="warn">⚠</span> <b>${esc(f.path)}</b>: ${esc(f.why)}`))}` : ""}${ok}${issues.length ? list(issues.map((x) => `<span class="warn">⚠</span> ${esc(x)}`)) : ""}${notes.length > issues.length ? `<div class="muted small">${esc(notes.at(-1))}</div>` : ""}`, [["", "Close"]]);
      }
    } catch (e) {
      if (me.over()) return nothing();
      app.setStatus("Export failed", "error");
      app.showError(`Could not export: ${e.message}`);
    } finally {
      for (const w of tracked) t.expWrites.delete(w);
      if (t.expAll === me) t.expAll = null;
      app.dropExports();
      draw();
    }
  }
  return { row, ofSetup, choose, run };
}
