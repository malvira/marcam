// One run of OpenSCAD (see scad.js), off the main thread: a fresh instance each time (a program's
// main runs once), from the module the page compiled. Ended by the page when it is superseded.
import OpenSCAD from "./pkg/openscad/openscad.js";

self.onmessage = async ({ data: { module, text, args, outFile } }) => {
  const log = [];
  const say = (l) => log.push(String(l));
  try {
    const m = await OpenSCAD({
      noInitialRun: true,
      print: say,
      printErr: say,
      instantiateWasm: (imports, done) => {
        WebAssembly.instantiate(module, imports).then(
          (i) => done(i, module),
          (e) => self.postMessage({ error: `OpenSCAD could not be started: ${e.message}` }),
        );
        return {};
      },
    });
    m.FS.writeFile("/part.scad", text);
    let code;
    try {
      code = m.callMain(args);
    } catch (e) {
      // (exit, or a C++ exception: a thrown number)
      code = e?.name === "ExitStatus" ? e.status : 1;
      if (code) say(`ERROR: OpenSCAD stopped: ${e?.message || e}`);
    }
    let out = null;
    try {
      out = m.FS.readFile(outFile);
    } catch {}
    self.postMessage({ code, out, log }, out ? [out.buffer] : []);
  } catch (e) {
    self.postMessage({ error: e?.message || String(e) });
  }
};
