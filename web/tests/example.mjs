// The Example list, for the browser tests: the app starts with a blank project (Mar, 2027-01-01), so a
// test that works on an example asks for it. A file of its own, with nothing done on import: e2e.mjs and
// stress.mjs have their own browser and do not take harness.mjs.

/** The example `name` loaded from the Example list, as a person does it, and in: its project written and its tree
 *  drawn (its plan may still be coming). `js`: evaluates an expression in the page. */
export async function loadExample(js, name, timeoutMs = 120000) {
  const until = async (expr, what) => {
    let last;
    // (asked while the page is still being navigated to, it may have no body yet: asked again)
    for (const t0 = Date.now(); Date.now() - t0 < timeoutMs; await new Promise((r) => setTimeout(r, 100))) {
      try { last = await js(expr); if (last) return; } catch (e) { last = e; }
    }
    const said = await js("document.getElementById('status').textContent + ' ' + document.getElementById('error').textContent").catch((e) => e.message);
    throw new Error(`timed out waiting for ${what} after ${Math.round(timeoutMs / 1000)} s (${last}): ${said}`);
  };
  await until("['ready', 'done'].includes(document.body.dataset.state)", `the app, before the ${name} example`);
  const n = await js("window.__marcam.state.projectNo || 0");
  await js(`(() => { document.getElementById('example').value = '${name}'; document.getElementById('loadExample').click(); return true; })()`);
  await until(`window.__marcam.state.projectNo > ${n} && !/^Loading/.test(document.getElementById('status').textContent) && document.querySelectorAll('#tree .tree-op').length > 0`, `the ${name} example`);
}
