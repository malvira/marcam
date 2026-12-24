# Third-party code

marcam itself is Apache-2.0. Most of what it depends on comes from crates.io and npm under their
own licences (see each crate's `license` in `Cargo.lock`'s sources, or `cargo metadata`). This page
lists the code that is notable or is shipped with marcam.

## STEP import: SolidCraft's kernel

STEP files are read with [SolidCraft](https://github.com/tangency-labs/solidcraft)'s B-rep kernel,
through the `marcam-step` crate (`crates/marcam-step`). The kernel is a cargo git dependency pinned
to one revision (`60935004cf0b9c4e65f689dc7338da0d8550fd41`, SolidCraft's main of 2026-12-13; see
`crates/marcam-step/Cargo.toml`); nothing of it is copied into this
repository. It is built:

- into the `marcam-step` command (the marcam command line reading STEP parts too:
  `cargo install --path crates/marcam-step`; the published `marcam` does not include it) and the
  Python module's `step` feature;
- into the web app's STEP module (`web/pkg/marcam_step.wasm`, built by
  `scripts/build-step-wasm.sh`), which the browser fetches only when a STEP file is opened.

| Crate | From | Licence |
| --- | --- | --- |
| solidcraft-kernel, solidcraft-geom, solidcraft-profile, solidcraft-smlib | SolidCraft | MIT OR Apache-2.0 |
| solidcore, solidcore-record, solidcore-ops, solidcore-tess, solidcore-step, solidcore-convert | SolidCore (in SolidCraft's repository) | Apache-2.0 |
| solidcraft-exchange, solidcraft-io, solidcraft-doc (SolidCraft designs: open, parameters, build) and their SolidCraft dependencies | SolidCraft | MIT OR Apache-2.0 |
| pgp (SolidCraft's design reader checks signed designs with it) | rPGP | MIT OR Apache-2.0 |
| spade (faces the kernel leaves out, triangulated by marcam-step itself; already in the kernel's tree) | Stefan Altmayer | MIT OR Apache-2.0 |

marcam uses SolidCraft's open geometry code and, for the web app's look, the colour values and
sizes of its theme tokens (below). It uses none of SolidCraft's brand: not its name, logo, app
icon or interface icons, which are under SolidCraft's separate brand licence (`LICENSE-BRAND` in
its repository).

The licences of SolidCraft's own dependencies are listed in its `THIRD-PARTY-LICENSES.txt`.

### `web-time`

SolidCraft's kernel times itself with the `web-time` crate (MIT OR Apache-2.0). marcam replaces
it, through `[patch.crates-io]` in the workspace manifest, with its own stand-in
(`crates/web-time-shim`, Apache-2.0): `std::time` natively, a clock that stands still in
WebAssembly. This way the browser's STEP module needs no wasm-bindgen glue. Its wall clock
(`SystemTime`, which `pgp` reads to date signatures) reads the time the page last gave the module.

### `getrandom` 0.2 and 0.4, `chrono`

SolidCraft's design crates ask `getrandom` 0.2 and 0.4 (MIT OR Apache-2.0) for random bytes (new
object ids, `pgp`, zip's and ahash's seeds), and reach `chrono` (MIT OR Apache-2.0) through their
Gerber reader. In the browser these import the page's crypto and clock through wasm-bindgen, so
marcam replaces them, again through `[patch.crates-io]`, with stand-ins (MIT OR Apache-2.0):

- `crates/getrandom-shim` (0.2) asks `crates/getrandom04-shim` (0.4): natively the operating
  system's source (through `getrandom` 0.3), in WebAssembly a stream seeded by the page from
  `crypto.getRandomValues` (`ms_seed`). That stream is not for keys or secrets; the module makes
  none.
- `crates/chrono-shim` re-exports chrono 0.4.46 (from its repository, at the commit of that
  release): natively as asked for, in WebAssembly without its clock (`wasmbind`), which nothing
  marcam calls uses.

## OpenSCAD parts: OpenSCAD

A `.scad` part is run by [OpenSCAD](https://openscad.org) itself, in its own official WebAssembly
build. OpenSCAD is GPL-2.0. It is a separate program: nothing of it is in this repository, marcam
does not link to it, and the web app works without it. `scripts/get-openscad.sh` fetches the pinned
build (its SHA-256 checked) into `web/pkg/openscad/`; the browser fetches it only when a `.scad` is
opened and runs it in a worker, a `.scad` and arguments in, an STL out. Whoever hosts those files
distributes OpenSCAD, under its licence (its source: https://github.com/openscad/openscad).

## Web app

three.js 0.160.0 (MIT, Copyright 2010-2023 three.js authors, https://threejs.org) is in this
repository, unchanged, under `web/vendor/three-0.160.0/`, with its `LICENSE`: the page loads it
from there and asks no other server for anything. Three files of the npm package `three@0.160.0`
(tarball SHA-512 `DLU8lc0zNIPkM7rH5/e1Ks1Z8tWCGRq6g8mPowdDJpw1CFBJMU7UoJjC6PefXW7z//SSl0b2+GCw14LB+uDhng==`,
as the npm registry gives it), 1.3 MB together:

| File | Bytes | SHA-256 |
| --- | --- | --- |
| `web/vendor/three-0.160.0/build/three.module.js` | 1,272,972 | `76dea8151bc9352aef3528b4262e249b2604f62543828328db978d060d61a495` |
| `web/vendor/three-0.160.0/examples/jsm/controls/OrbitControls.js` | 29,868 | `5a44a9e86a2a0fb11933eed69bc2cd33c76a496854c1aed6ed776efa87d7b064` |
| `web/vendor/three-0.160.0/examples/jsm/controls/TransformControls.js` | 40,573 | `487861c18e017a6c69cc302827c6f506993f05dafce220da0bad095d6fe5808d` |

To move to another version: unpack that version's npm tarball, copy the same three files and its
`LICENSE` to `web/vendor/three-<version>/`, and change the import map in `web/index.html`, the
`SHELL` list in `web/sw.js` and this table (`web/tests/pwa.test.mjs` checks the first two).

### The look: SolidCraft's theme tokens

The web app's colour palette and sizes (`web/style.css`, its custom properties) follow
SolidCraft's theme tokens, `crates/theme/src/palettes.rs` (`Tokens::light()`, `Tokens::dark()`),
as read at SolidCraft commit `5fb4448f42a32d1294c10e1b62907f148d00b746` (2026-12-10). That file is
under MIT OR Apache-2.0 (SolidCraft's `LICENSE-BRAND` names the theme's design tokens as not brand
material). Only colour values and sizes are used, under the MIT licence:

```text
MIT License

Copyright (c) 2026 SolidCraft contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### IBM Plex fonts

IBM Plex Sans (`web/fonts/IBMPlexSans-Variable.ttf`) and IBM Plex Mono
(`web/fonts/IBMPlexMono-Regular.ttf`) are shipped with the web app, copied from SolidCraft's
`crates/look/fonts`. Copyright © 2017 IBM Corp. with Reserved Font Name "Plex", under the SIL Open
Font License 1.1, whose text is in `web/fonts/OFL.txt`.
