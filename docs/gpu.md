# GPU acceleration: findings and plan

**Question.** Mar asked whether marcam should use the GPU when one is available, natively with
wgpu (Vulkan/DX12/Metal) and in the browser with WebGPU. Any GPU path needs an automatic
CPU fallback, and the G-code must not depend on whether a GPU is present.

This note records:
- what takes time today;
- what cheaper CPU changes gained;
- where a GPU can help without risking G-code determinism.

Every number here comes from `cargo run --release -p marcam-core --example profile` on the
development PC.

## The machine

- CPU: Intel Core i9-13900K, 24 cores / 32 threads; 64 GB RAM.
- GPU: NVIDIA GeForce RTX 5080, plus the Intel UHD Graphics 770 in the CPU.
- Headless CI has no GPU, so every GPU path needs a CPU fallback, and the tests must pass
  without a GPU.

## Where the time goes (single thread, before any change)

| Example | Stage | ms | Size |
| --- | --- | ---: | --- |
| knob (Z1) | plan (turning, knurl, chamfer) | 3 | 36 914 moves |
| knob (Z1) | post / verify / time estimate | 37 / 18 / 57 | 36 933 lines |
| knob (Z1) | gouge check | 632 | 21 649 cut moves |
| knob (Z1) | simulate, Normal grid (0.1 mm x 1.5°) | 1 925 | 66 480 cells |
| knob (Z1) | simulate, Fine grid (0.05 mm x 0.5°) | **22 849** | 398 880 cells |
| knob (Z1) | playback to the end (Normal) | 4 194 | 36 898 segments |
| knob mesh finish (Z1) | plan (rotary rough + 2 finishes) | **14 450** | 51 032 moves |
| knob mesh finish (Z1) | gouge check | **13 149** | 50 918 cut moves |
| knob mesh finish (Z1) | simulate, Fine | 16 980 | 399 600 cells |
| plate (Carvera) | plan (incl. 3D raster over the dome) | **21 221** | 16 929 moves |
| plate (Carvera) | simulate 3-axis, Fine | 805 | 153 600 cells |
| plaque (Carvera) | plan (image relief rough + finish + engraving) | 4 965 | 95 894 moves |
| plaque (Carvera) | simulate 3-axis, Fine | 1 385 | 230 400 cells |
| ring (Z1) | simulate, Fine | 13 126 | 734 400 cells |
| ring (Z1) | playback to the end (Normal) | 2 270 | 22 650 segments |

Post, verify and the time estimate never take more than 0.2 s. The cost is in two places:
- **Drop-cutter queries**, used for planning and gouge checks.
- **Rotary stock simulation and playback**, which grow with grid resolution: Fine is about
  6 times Normal's cells and about 10 times its time.

## Cheaper CPU wins first (done, exact)

Three changes to the drop-cutters' spatial index return exactly the same answers, because a
maximum doesn't depend on the order it's taken in:
- **Sort each bin by the triangles' top**, and stop at the first triangle that can't beat
  the best contact found. Rotary bins sort by largest radius, 3-axis bins by top Z.
- **3-axis bins of half the tool radius**, plus a bounding-box test before the exact contact
  calculation.
- **Compute each surface point once per 3-D raster**, not once per step-down level.

| Stage | Before | After |
| --- | ---: | ---: |
| plate: plan | 21 221 ms | **1 467 ms** (14x) |
| plaque: plan | 4 965 ms | **1 825 ms** |
| knob mesh finish: plan | 14 450 ms | **7 396 ms** |
| knob mesh finish: gouge check | 13 149 ms | **6 723 ms** |

All 12 G-code files of the five examples are byte-identical before and after, and the Z1
goldens are unchanged.

## Planning speedups, phase 1 (done, exact)

Measured 2026-12-02 (`perf-assessment/phase1.md` beside the checkout): drop-cutter queries and index
building were 90-99 % of every plan with a mesh, and the impeller's 3-axis index was built 15 times
(twice per indexed-roughing angle, again per angle in the gouge check), about a second each. Four
exact changes:
- **Each index made once a plan** (`index_cache.rs`), and **made in about half the time**: the
  triangles put in their bins already highest first, no sort per bin.
- **The gouge and holder checks taken up where the last run left off** (`check_cache.rs`).
- **The setup before a carried stock planned with the plan cache.**

Native, `api::plan_and_post`, one thread for the checks:

| Job | Before | After |
| --- | ---: | ---: |
| impeller (355,710 triangles), cold | 32.3 s | **19.2 s** |
| impeller, last operation edited | 16.5 s | **8.5 s** |
| impeller: plan / gouge check, cold | 20.6 / 8.0 s | 12.6 / 2.9 s |
| knob4 vise setup, cold | 1.65 s | 0.76 s |
| knob4 4th-axis setup after an edit to the vise setup | 2.25 s | 0.86 s |
| knob (profile), any edit | 0.78 s | 0.18 s |
| plate (finish test), cold | 19.6 s | 17.2 s |

In the app (WASM, headless Chrome), the impeller: opened 44.5 → **24.0 s**, its last operation edited
20.2 → **8.2 s**, its first edited 44.4 → 22.4 s (the same machining time estimates). The G-code of every example and every
check's findings are byte-identical before and after.

## Planning speedups, phase 2: more cores (native and in the browser, exact)

Drop-cutter answers asked ahead on every core (`marcam::prefetch`, see
[architecture.md](architecture.md)); in the browser, the planner and three of the pool's workers in step.
Native (`perf_assess`, 32 threads), v1.1.0 → phase 2, the same G-code:

| Part | cold | last operation edited |
| --- | ---: | ---: |
| impeller | 39.8 → **26.8 s** (gouge check 5.7 → 1.1 s) | 18.2 → **13.2 s** |
| plate (finish test) | 38.3 → **20.7 s** | 20.0 → **7.8 s** |
| knob | 1.87 → **0.59 s** | 0.35 → 0.33 s |

In the app, the impeller, one worker → in step (the same page, back to back): opened 46.4 → 48.1 s, last
operation edited 16.3 → **12.6 s**, first edited 43.2 → **33.6 s** (the PC was slower that day than in
phase 1's runs; the same machining time estimates). The browser engine in Node, 3 helpers: plate opened
42.4 → 29.5 s, its last operation edited 23.6 → 10.8 s. Each helper holds as much memory as the planner
(impeller ~785 MB, plate ~290 MB); six helpers were no faster than three. Not split yet: indexed
roughing, the holder check in 3D.

## Determinism: why the GPU must not write G-code

WebGPU's shading language (WGSL) has no 64-bit floats, and native `f64` on consumer GPUs is
optional and slow. A drop-cutter evaluated on the GPU in 32-bit floats differs from the CPU
in the last digits. After rounding to the post's 3 decimals that changes some coordinates,
so the G-code would depend on whether a GPU was present. Bit-exact `f32` emulation of the
`f64` code is not realistic.

**Rule: toolpaths and G-code are always computed on the CPU.** The GPU is only for:
- material-removal simulation and playback, compared with the CPU within a stated tolerance;
- display;
- maybe acceleration structures whose answers are re-checked exactly on the CPU.

## Options for what remains

1. **CPU threads, bit-identical** (`std::thread::scope` or rayon).
   - *Simulation:* split the grid into bands of rows, one per thread. Each thread replays
     every tool position in order but stamps only its own rows. Each cell sees its stamps
     in the same order as single-threaded, so heights, operation tags and counts are
     identical.
   - *Drop-cutter:* evaluate the sample points of a raster row or pass in parallel, then
     emit the moves in order.
   - *Reach:* CLI, Python and native hosts get up to the core count. In the browser, WASM
     threads need cross-origin isolation (COOP/COEP headers) and a threaded build, so the
     web app stays single-threaded unless it is served that way.
2. **GPU stamping of the stock heightmap** (wgpu natively, WebGPU in the browser).
   - *Method:* one compute pass per batch of tool positions. A thread per (position, cell
     under the tool) computes the cut height and keeps the lowest with `atomicMin` on a
     quantized height (1 µm), with the operation tag packed in the low bits.
   - *Fit:* the simulation is all independent minimum operations, so it suits a GPU,
     especially Fine/Ultra grids and the browser's playback.
   - *Differences from the CPU:* `f32` and the 1 µm quantization; on equal heights the tag
     is the lowest, not the last one written. These matter for preview and reports only.
   - *Costs:* wgpu is a large dependency. The browser needs a separate JS + WGSL path,
     because our WASM build uses raw exports with no wasm-bindgen; the WGSL can be shared.
     WebGPU ships in Chrome and Edge, with partial support elsewhere.
3. **GPU drop-cutter for previews only** (for example interactive range edits). Not
   recommended: planning is now fast enough, and the G-code must come from the CPU anyway.

## Recommended plan

- **A. Exact CPU index changes.** Done; numbers above.
- **B. Threaded simulation and drop-cutter, bit-identical, on by default natively.** Tested
  by comparing against the single-threaded results bit for bit. This removes most of the
  Fine-grid wait in the CLI and Python with no new dependency.
- **C. GPU simulation prototype in a separate crate** (`marcam-gpu`, wgpu), behind a
  feature flag, falling back to the CPU when no adapter is found. Tests compare the GPU
  heightmap with the CPU's within the quantization, and skip cleanly without a GPU. A
  benchmark runs on the knob and ring at Fine and Ultra.
- **D. If C pays off: WebGPU in the web app** for Simulate and machining playback at fine
  grids. The same WGSL is driven from JS, with the WASM simulation as fallback.
- **Never:** GPU for toolpaths, G-code, the verifier or the time estimates.

Results of B and C are added below as they land.

## B: threaded simulation (done)

`sim::apply_banded` splits the rotary grid into bands of rows, one per thread, using
`std::thread::scope` with no new dependency. Every band replays every tool position in order
and stamps only its own rows. The stock, the operation tags and the statistics are identical
to the single-threaded run; a test compares them bit for bit at 1, 3 and 7 threads on the
indexed knob.

`simulate` uses all cores natively (`MARCAM_THREADS` overrides) and one thread on wasm.
Playback runs long seeks the same way, between snapshots.

| Stage | One thread | Threads |
| --- | ---: | ---: |
| knob: simulate, Normal | 1 925 ms | 262 ms |
| knob: simulate, Fine | 22 849 ms | **1 355 ms** (17x) |
| knob: playback to the end | 4 194 ms | 331 ms |
| knob mesh finish: simulate, Fine | 16 980 ms | 2 324 ms |
| ring: simulate, Fine | 13 126 ms | 3 703 ms |

The ring gains less because its cutting is concentrated in a few X bands, so most threads
finish early. Interleaving rows across threads would even that out.

## C: GPU simulation prototype (done)

**The crate.** `crates/marcam-gpu` uses wgpu 25 and one WGSL compute shader. It is not in
the default build. The CLI uses it with `cargo build -p marcam-cli --features gpu`, which
adds `marcam simulate --gpu`. `simulate_or_cpu` falls back to the CPU simulation in two cases:
- when there is no hardware adapter (software adapters count as none);
- when a job has indexed 3+1 moves or more than 255 operations.

**How it works.**
- The CPU samples the moves exactly as `sim::apply_segment` does and gives each tool
  position its cell window, in f64.
- The shader evaluates the CPU's ray-entry iteration per (position, cell) in f32 and keeps
  the lowest with `atomicMin` on height (µm) << 8 | tag.

**Agreement with the CPU** (`cargo test -p marcam-gpu`, on the RTX 5080):

| Example | Tool positions | Largest height difference | Tags that differ |
| --- | ---: | ---: | ---: |
| knob (turning, knurl, chamfer) | 299 146 | 0.001 mm | 0.000 % |
| ring (wrapped grooves, text, V-carve) | 69 354 | 0.001 mm | 0.000 % |

The test also checks that an indexed job falls back and gives the plain CPU result.

**Bug found on the way.** The test caught a portability bug. On this machine's backend,
`%` of a negative `i32` behaved like the unsigned remainder, so cells just before angle 0
were written to the wrong column. The shader now keeps the index positive before wrapping.

**Speed** (`cargo run --release -p marcam-gpu --example bench`; whole job, GPU time
includes upload and readback):

| Example | Grid | Cells | CPU 1 thread | CPU 32 threads | RTX 5080 |
| --- | --- | ---: | ---: | ---: | ---: |
| knob | Normal | 66 480 | 1 980 ms | 240 ms | **22 ms** |
| knob | Fine | 398 880 | 23 402 ms | 2 565 ms | **44 ms** |
| knob | Ultra | 1 595 520 | - | 17 887 ms | **136 ms** |
| ring | Normal | 122 400 | 2 321 ms | 639 ms | **11 ms** |
| ring | Fine | 734 400 | 13 283 ms | 3 693 ms | **16 ms** |
| ring | Ultra | 2 937 600 | - | 27 940 ms | **51 ms** |

The GPU is 50 to 500 times faster than all CPU threads, and the gap widens with the grid.
The shader is the same one a WebGPU path in the browser would use (step D). The prototype
does not yet simulate on the GPU:
- indexed moves;
- 3-axis (block) grids;
- playback (one tool position at a time is a poor fit; it needs batched seeks);
- the report statistics, which still come from the CPU run.

## D: WebGPU in the web app (done)

**What changed.**
- **One shader, two hosts.** `web/gpu/stamp.wgsl` is used natively (`marcam-gpu`) and in
  the browser. It has two modes: rotary (radial stamp) and block (3-axis heightmap).
- **Inputs from the engine.** The tool positions come from `marcam::gpu_input`, which has
  no GPU dependency, so the WASM build provides them: `gpuOpen` returns the positions,
  per-segment and per-program ranges, rapid flags, starting keys and the part map.
- **Report numbers stay in the engine.** `gpuStats` turns a GPU stock into its report
  (material left, gouges, intended-feature cells) with the same rules as the CPU.
- **Rapids through stock, on the GPU too.** Each rapid segment gets a dispatch of its own,
  after the cuts before it (WebGPU keeps dispatches in order). The shader's `atomicMin`
  returns the old height, and a rapid that lowers a cell by more than 1 µm flags its
  segment. A native test checks the GPU flags the same move as the CPU.
- **Browser runner.** `web/gpu/gpusim.js` is used by Simulate and by machining playback.
  Playback keeps the stock on the GPU, reads back only the rows a seek touched, and keeps
  GPU-side snapshots so jumping back is a buffer copy.
- **Fallback.** It falls back to the WASM simulation, and says why next to the grid line
  ("last run: GPU (...)" / "CPU (...)"), in these cases:
  - no WebGPU in the browser;
  - no adapter;
  - "use the GPU" unticked;
  - jobs the engine keeps on the CPU: indexed 3+1 moves, more than 255 operations.

**Why indexed moves stay on the CPU.** Their stamp cuts a cell only when its surface point
is already inside the tool. That depends on the order cuts arrive in, which concurrent GPU
threads can't reproduce.

**Checks.** Native, against the CPU: knob, ring, plate and plaque all within 1 µm, with
identical tags and the same rapids through stock. Browser e2e (headless Chrome with
`--enable-unsafe-webgpu`; on this PC it gets the RTX 5080):

| Check | Result |
| --- | --- |
| Simulate, knob (rotary): GPU vs CPU | within 0.001 mm, identical report numbers |
| Simulate, plate (3-axis): GPU vs CPU | within 0.001 mm, identical report numbers |
| Playback to the end on the GPU vs the CPU's batch stock | within 0.001 mm, label "GPU" |
| Indexed knob with the GPU on | falls back: "CPU (indexed 3+1 moves are simulated on the CPU)" |

Where there is no WebGPU, as on CI, the same checks assert the labelled fallback.

**Speed in the browser.** Knob at Ultra (1.6M cells), machining playback on the GPU: to the
last of 36 898 moves in 0.26 s; back to the middle in 0.16 s.


## The playback's stock drawn exact (ray cast per pixel)

Mar: "there cant be visual artifacts as that defeats the point of the sim". Any mesh made from
the tri-dexel's 0.25 mm grid shows that grid at some zoom, however it is smoothed. So the
stock the playback shows, once the view rests, is not a mesh. Each pixel's ray meets the bar
minus the tool's swept volumes, worked out on the GPU (`web/gpu/exact.js`, WebGL2 inside
three.js's own material, so it is lit and depth-tested like the rest of the scene). The
reference for it, on the CPU, is `crates/marcam-core/src/exact.rs`.

- **Pieces.** Every cutting move becomes pieces. A straight move with A held is one piece,
  exact: the tool (flat, ball or V, as the tri-dexel takes it) swept along a segment is convex,
  so a ray meets it in one interval. Each tool part is one quadric and a few linear constraints
  in (t, s), and the interval's ends are found in closed form. A turning move (rotary, or a
  pose that turns) is cut into pieces of at most 2°, each seen in poses near enough that a ray
  meeting the tool between two of them comes within 0.5 µm of one. The tool's distance to a
  point changes no faster than the piece's speed (a Lipschitz bound), so a few poses prove a
  point out of it, or find the pose holding it (a golden search between poses).
- **A ray.** From where it enters the bar: while its point is inside a piece played before the
  playback's place, it moves on to where that piece's volume ends along it. Where it stops is the
  surface: the bar's own, or the exit of the piece that cut it there. That tool gives the normal
  and its operation gives the colour. A BVH over the tools' stretches (each node holding the
  first segment under it, so the playback's place is just a cutoff) finds the pieces a point is in.
- **The march (since phase 2 of the resumable rays).** One walk down the tree a pass: the point
  moves on at the first piece that holds it, by that piece's whole stretch of the ray, and the walk
  goes on from there; a pass that moves nothing is the last. The walk needs no stack: each node
  names the node after its subtree (`Node::skip`, packed in the GPU's node texture), children
  second first, so where a walk is, is one node and the leaf's pieces left (the CPU walks the same
  way). Whether a piece holds the point stops
  at the first pose that does (the poses tried from the middle out). A turning piece's stretch does
  not depend on where in it the ray is: the run of its poses that meet the ray, from the one that
  held the point, to the furthest end any of them gives, refined between poses by a golden search
  (16 looks). Of near-equal exits the furthest wins. Against the march before it (v2.0.0, kept as
  `How::STEPS` in `exact.rs` for `examples/exact_ab.rs`): the colour the same on every ray, `t`
  within 1e-6 mm (the few further off are nearer the true exit, by 20,001 poses), the slowest 1%
  of the impeller's rays 5 to 8 times faster on the CPU. Which piece is named, and so the normal,
  may differ where two pieces' surfaces coincide (a tie; Mar accepted it, 2026-12-07).
- **When.** Always, for every setup (a bar of any section, a vise's block, a carried piece), at
  rest and while it plays, and while the view moves until its mesh (below) is there; a coarser
  picture is never scaled up. Each
  pixel's hit point, normal and colour are kept; as the view moves they are moved to where they
  now land and lit again, and only pixels no sample reaches are cast. The rays are cast in batches
  as large as the GPU bears by its own clock, one batch on the GPU at a time, straight through
  cells known to be empty; the picture steps rather than holding the page when a view is dear. Where
  such a moving frame takes half as long as the whole picture or more (Mar's impeller with Material
  left: 2.5 s against 1.3 s), the view come to rest (120 ms still) casts the whole picture at once:
  no moving frame for where it rests, and the rest of one under way dropped (`restWhole` in
  `step`); the picture shown stays meanwhile. The view's size changed (a line come in above it,
  as the simulation's numbers and warnings do when it ends, makes it shorter) is moved on to as a
  turn is, not dropped and cast whole again; until a picture of the new size is drawn, the one shown
  stays, stretched to it. A target of the size before is let go (`retire`) only once nothing shows
  or reads it: disposed at once, the view was empty for 1.6 to 2.2 s (the impeller, a turn the
  line came in during: 5.1 to 5.8 s to settle, now 2.6 to 2.9 s). A
  browser without a GPU (SwiftShader, llvmpipe) keeps the tri-dexel's tiles.
- **Each ray's work bounded.** A draw takes as long as its slowest rays, and a draw past the
  driver's 2 s resets the GPU (on Windows, a TDR; long draws bluescreened the PC). A ray counts its
  work (`exWork`: each pose of a tool tried in `exHolds`, each span worked out in `exStretch`, each
  node and piece of the tree looked at; added without a branch where it is done, looked at only in
  the walk, a node or a piece at a time, as each check is code the driver compiles at load) and
  stops at `WORK_MAX` (20,000, the uniform `exWorkMax`; 0: no end) wherever it is in its walk. Its
  pixel is marked (w 3 in its point, at the far plane) and its march kept where it stopped
  (`exStopped`): the normal and t in its normal target; the piece it is on, its step, and the
  walk's state (moved, seeded, or 4 + the piece coloured so far in the colour pass) in its colour
  target; the walk's next node and the leaf's pieces left in its point target. The march is
  memoryless but for those (and eps, from its start), so a ray resumed from them goes on exactly
  as one never stopped would. (Until phase 2 a ray stopped at the start of its step, and a resumed
  ray's first step ran whatever its work: one step of the new march could be a whole ray's, a 0.8 s
  draw.)
- **Stopped rays resumed.** In a picture at rest (`runJob`), once every tile is cast, the picture
  shown stays (the moved-on one of this view) until the stopped rays are in; with nothing shown yet
  (the first picture), it is shown at once, a stopped pixel as its nearest exact neighbour within 4
  pixels (shown so after every turn, a fifth of the impeller's rays stopped, most on the blades,
  made holes in them for about a second). Then
  rounds resume the stopped rays (`resumeStep`): the targets copied (a target is not read where it
  is drawn), every finished pixel marked nearer in the depth, an occlusion query a tile for what is
  left (read a tick later, never waited for), then the holes' program drawn over each tile that
  has any, a draw a tile (`exResume` 1: each ray started from its kept march; the depth test lets
  only those pixels run), each ray `WORK_MAX` of work at most in it. A resumed ray out of the bar
  writes nothing (w 0). A batch of resumed draws is sized to about 40 ms on the GPU's clock (`RESUME_MS`; it was 250 to 500
  ms, and after a turn the frames took 0.4 to 1.0 s at 2560x1440): as many tile draws as that is at
  what one took last (`resumeDrawMs`, half old, half new, 15 ms to begin with), at least one. A round
  of more live tiles than fit goes on over several batches, one pass a tile, the look for the next
  round after its last; with fewer, the batch makes passes over them (`resumePasses`, up to 32), the
  targets copied and the finished pixels marked again between passes. The last rays are few and each
  needs its passes in sequence, so they come in more, shorter batches. A resumed ray does `RESUME_WORK` (2,000) of work a draw at most, not `WORK_MAX`: a tile's draw of
  the rays still going took up to 100 ms at 2126 x 1180 on the knob at 20,000, whatever the batch; the
  march of a ray goes on over more passes, each from where the last stopped it (the same march and
  picture). A job's first batch alone is gentle (2 tiles, a quarter of the work at most, the shared
  scale left as it is): the scale and the tiles a tick from the last job's end made it 0.2 to 0.5 s as an orbit ended.
- **No draw bigger than a tile** (v5.0.x). Every draw of the sharp picture's programs covers a
  128 x 128 tile's pixels at most (`DRAW_PIXELS`), each ray in it `WORK_MAX` of work at most: no
  draw longer than the longest tile, at any size of the view. Until then the resumed rays of a round
  were one draw over all their tiles, at 4 to 16 times `WORK_MAX` each (`resumeMul`), and a moving
  frame's bands were the view's whole width, 16 rows: both grew with the view. Mar's PC reset twice
  (TDRs, 2026-12-11 and 12) as the impeller's picture was first drawn with Material left on, its
  longest draws 1.1 s (holes) and 0.8 s (a tile) on the RTX 5080. Measured in WARP (D3D11 on the
  CPU; `MARCAM_E2E_WARP=1`), the impeller, 966 x 496: the first resume round, 384 x 384 at 4 times
  the budget, took as long as the longest tile (4.2 s against 5.7 s; 6.3 s against 3.1 s with more
  rays stopped); on a 4K view (3406 x 1756) 1152 x 1024 pixels, 72 tiles' worth, 4.3 times the
  longest tile (49 s against 11.6 s). Now a resumed pass is a draw a tile, and a band is cut into
  stretches of 1,024 pixels (16 rows of them): in WARP the longest draw is the longest tile, at the
  impeller's view and at 4K (no draw over 16,384 pixels). The resumed rays' draws take longer in
  all in WARP (21 s against 12 s at 966 x 496), more and smaller. On the RTX 5080 (usereye's impeller turned on and
  turned, 540 draws): the longest 418 ms, a band of 966 x 16 mostly on the blades; the longest tile
  207 ms; none over a tile's pixels (before: tiles 0.65 to 0.82 s, holes 1.1 to 1.2 s). Material left's
  walks over the part (`exLeftAt`, `exOverPart`) are not counted as work: measured, they cost
  nothing worth counting (the impeller's whole picture cast in 16.7 s in WARP with them and without;
  per pixel 410 nodes and 205 triangles on average, 1,469 and 802 at most). The job is `complete` (and the view settled) only when
  a look finds none left; the picture is then shown again, every pixel exact.
- **The last rays finished on the CPU (off by default: `globalThis.__marcam.exactCpuTail = true`; `web/gpu/exacttail.js`).**
  The settle after a turn is bound by the few dozen longest rays, one ray's thousands of work units on one GPU
  thread a round, and the rounds before them. With the flag, from `after` (1) resume rounds on, at the first round with `max` (1,200)
  rays or fewer still stopped, their pixels are read back (the tiles with any), each ray is worked out as the shader does (the
  uniforms the job's last resume draw used: `exRayF/X/Y`, `exCam`, `exViewport`, t counted from `tb`) and cast to the end by the
  engine (`exact_cast` in `marcam-wasm`: `Scene::cast_through` over the packed pieces and the empty-cell grid, so the same f32
  pieces the GPU reads) in the mesh's workers (`mesh0` ...: `min(8, cores / 2)` of them, one pool and one budget for both; a worker
  answers one call at a time, so a cast waits behind a mesh chunk it meets; each holds the scene a second time, for casting).
  The workers are given the scene when the exact stock is ready, so the first turn does not pay the 2.9 s of building it. The
  answers are written into the picture's targets as stopped rays' kept marches (piece, colour piece, t, normal; walk done), a ray
  leaving the bar as nothing, and the next resume round finishes them in one step of no work: the material left's distance, the
  colour and the depth are the GPU's own, never the CPU's. Left to the GPU's rounds: the camera inside the stock, an orthographic
  view (its near plane is far behind the camera), a worker that fails or takes over 15 s. Off, nothing of it runs (the flag is read
  where a round begins) and the picture is the GPU's as before. Measured (Mar's impeller-13, 148k pieces, RTX 3080 Ti, a turn of 0.2
  rad, the llm-server idle): settle 6.1 s pure GPU, 4.0 s handing over about 1,200 stopped rays in 8 workers (4.25 s at 300 rays,
  4.3 s at 3,000; 4 workers 4.4 to 5.1 s); the picture's t within 0.16 um, the colour operation different on 33 of 618,240 pixels,
  normals over 1 degree on 16 (ties on edges). On the op test impeller (74,631 pieces) there is no gain: its GPU tail is short.
  `web/tests/matleft_stragglers.mjs` measures and checks it; `matleft-cpu-stragglers/results.md` (chug) has the runs.
- **A moving frame's rays bounded too, and resumed before it is shown.** Its rays each do
  `MOVE_WORK` (5,000) of work a draw at most; once its rows are cast, its stopped rays are resumed
  (`moveRound`: the same copy, mark and look as at rest, then a draw a tile), a round a tick,
  and the frame is shown only when none is left. The moving picture is as sharp and exact as at
  rest, never a stopped pixel filled from a neighbour; while a frame is finished the one before
  stays shown (Mar, 2026-12-11: sharp, the slow pixels carried over, rather than a coarser
  picture). Before (phase 3's measure, Mar's impeller, a slow turn with Material left on: frames
  18 ms at the median but 248 ms at the 95th percentile, worst 390 ms, a quarter of them over
  100 ms) one draw of rows held the page as long as its slowest ray, up to 20,000 of work. A band
  is drawn in stretches of 512 pixels (`BAND_WIDE`, half a tile's: 1,024 took 0.42 s across the
  impeller's blades against its longest tile's 0.21 s). Every draw's work is scaled down besides
  (`workScale`, 1/64 to 1, from half) while a batch takes over 120 ms on the GPU's clock, back up
  under 40 ms: its stopped rays resumed as any. On the RTX 5080 (v6.2.0, usereye's impeller turned
  on and turned, 4,891 draws): the longest 320 ms (a resumed tile), tiles 166 ms, bands under that;
  frames while Material left is turned on and off and the playhead moves: none over 20 ms (was a
  quarter over 100 ms); whole again 2.5 and 1.8 s after a turn. The resume code is in the holes' program only:
  in the cast's, FXC took 0.7 s longer to compile it. Mar's impeller (148,000 pieces, RTX 5080,
  45 mm view): uncapped, one 128-pixel tile took 1.6 s and an 8-pixel one 1.56 s (v2.0.0), so
  smaller draws do not help. Phase 1 (v2.0.0's march, budget 80,000): the longest draw 0.44 s, 2 to
  3% of the rays stopped, resumed in 9 to 14 rounds, exact after about 4 s. Phase 2 (this march,
  20,000): the longest tile 0.17 to 0.2 s, about a fifth of the rays stop, all resumed in 3 to 7
  rounds (the longest 0.35 s), exact 2.0 to 2.8 s after a turn.
  The CPU's cast (`exact.rs`) has no budget: it is the reference.
- **The mesh, while the view moves.** Once the exact picture of the whole job, or of a paused
  playback, stands, the engine meshes the same pieces (`crates/marcam-core/src/exact_mesh.rs`) in
  up to 8 workers of its own (`web/gpu/exactmesh.js`): dual contouring on a grid of 0.4, then 0.2,
  then 0.1 mm, each shown as it is done, in chunks that stand alone. Which grid points are stock,
  where the grid's lines cross the surface and its normal there come from the exact scene (a
  turning piece by its poses); a foil thinner than the grid is found along the lines in the air,
  both its sides, out to its rim, and in the last grid on one twice as fine. The view orbits and
  zooms with the mesh where 99% of it is within 1.5 pixels of the exact surface (closer in: rays
  as before), and comes to rest on the exact picture. Coloured by material left: rays.
  The playback's kept mesh (`take`) is made a few chunks at a time, 8 ms of work between draws, each chunk put on the GPU
  as it is made (drawn once into a 1 x 1 target, `warmUp` in `machining.js`): made whole it was a 60 to 80 ms task
  at the playback's start (the knob's 272 chunks, 12.6 MB; the plate's 783, 35 MB), the first frame's upload included.
  `window.__marcam.noExactMesh = true` turns it off.
- **Overcut in fuchsia** (Mar, 2026-12-09: "any places where it over cuts is a solid new color like
  fuscia"). In Material left, a stock point more than 0.02 mm inside the part (the simulation's tolerance,
  `sim::DEVIATION_TOL`, the same as the summary's deepest gouge; the engine's `version` gives it as
  `sim_tolerance`, `web/colors.js` `overcut.mm`, the shader's `exOvercut`) is drawn
  `#FF00FF`, lit as the rest, whatever the colour bar's extents; not where the operation that cut it
  last cuts into the part on purpose (a knurl, an engraving: `intended_tags`, as the simulation's
  gouges leave them out; `exact_job`'s `intended`, the w of their colour in `exOps`). The operation that cut a place last decides: an
  overcut a knurl later cuts over is drawn as the knurl's, not fuchsia (the summary's deepest gouge,
  counted as each move cuts, still says it). `exLeftAt` keeps the sign (negative
  inside the part, by the same nearest-point test as the ramp); the point's w keeps it as the
  distance 14.25 (`EX_OVERCUT_TAG`), so a moved sample, the mesh while the view moves, the playback
  and a vise's block show it alike. Deeper than the part is looked for (`exLeftR`, 2 to 10 mm) a
  point is not known to be inside. The tri-dexel's stock (no GPU) shows an overcut deeper than its
  rays' spacing (`left3d::stock_surface` keeps the sign too); the radial and block heightmaps, whose
  cells straddle walls, do not (the simulation's "deepest gouge" says it). The colour bar has an
  "Overcut" swatch under its ramp.
- **The surface finish** (Mar, 2026-12-17: "a surface roughness estimate similar to material left").
  The Surface finish toggle casts as Material left does (`exLeftMode` 1: the same rays, the same
  pictures, the mesh not used) and works the finish out in a pass of its own (`finishStep`; see
  below), not in the quad: each pixel's material left (its point's w) goes from
  about 0 in a pass's valley to the cusp between passes, so the scallop is a cusp's prominence: on
  each of four lines through the pixel 45 degrees apart on the screen, over the samples within
  `FINISH_WINDOW` (1 mm) of its point on its own surface (normals within 60 degrees; another
  face's are skipped; neighbours more than 0.5 mm left are stock beside it, kept as a 0.5 mm plateau,
  never a valley), the scallop is the prominence of the hill the pixel stands on: from its sample the walk goes outward
  each way over the hill's flank to its top and down to the first valley (a rise of more than 0.2 um after the
  descent is the next hill's foot: above the material-left value's resolution, about 0.06 um in its float, and
  under any scallop worth colouring; where the window ends first, the valley is the last sample if the walk was
  still climbing, which is why a step to rest material reads 0, or the lowest seen if it was coming down),
  and the hill's top less the higher of its two valleys is the pixel's scallop, the greatest on the lines (up
  to 97 samples a line). A pixel anywhere on one cusp's hill reads that cusp's height. A pixel in a valley
  (neither walk goes down first: its local lowest, or a flat floor) has a hill on each side and reads the
  smaller, so a flat floor or a valley beside a narrow rib of rest material (a 0.25 mm rib on Mar's
  impeller blade) does not read the rib's height; the rib is read on itself and down its flanks to the
  valley beside it, not on every pixel within 1 mm of it (it used to: the greatest prominence of any sample
  in the window). A cusp that rises straight into a rib with no valley between is one hill with it. A flat run of five samples met while climbing and followed by a rise ends the hill on that side (the rise is another hill): a flat shelf at the top of a step down, or a floor between two ribs, reads its own flatness, not the rib across it, and a cusp's top (a sample or two) never counts as one.
  A step to rest material the tool could not reach (a root fillet, the end of the op's range, roughing's
  leave) is monotone: it has no prominence, so it is not a scallop. Uncut: the valley under the pixel
  (the higher of the lowest values either side of it, least over the lines) has more than 0.1 mm left;
  a cut pixel beside rest material is measured. The lines run at least `uFinN` (12) samples a side, one every 4 pixels up
  to 48, out to 1 mm however close the view (the window's projection at the point, 512 pixels at most). Binned in `FINISH_BINS` and coloured `FINISH_COLORS`,
  lit as the cast lit the material-left colour there (the ratio of the two luminances); more than
  `FINISH_UNCUT` (0.1 mm) left under the pixel: uncut, dark grey; overcut and off-the-part pixels keep their
  colours. Each pixel's walk is at most 4 x 96 + 1 samples (two texel reads each); the
  loops' bound is a uniform, so FXC does not unroll them. No new cast, no change to the cast's program.
  **The finish pass** (Mar, 2026-12-19: "pretty buggy and freezes"; it was one full-screen draw of that walk
  in the quad's program on every redraw: about 60 a second for 1.5 s after any input, every frame of a
  playback, every 500 ms at rest, with no time budget, its code costing every user's quad). Now:
  - **Its own program** (`FINISH_WALK_GLSL`), built in idle time once the stock's own programs are
    (`prepareFinish`, called at the end of `compile`, after `warmDraw`'s draws, one program at a time, and not waited
    for: the exact view does not wait on it). It is compiled with a float target set (the program's key has the
    target's colour space: compiled for the screen, the first tile would build it again with the page waiting) and drawn
    once on one pixel. Until then, and for good if it did not link (`finishFailed`: the legend says "finish view
    unavailable"), the quad shows Material left's colours and the legend waits. Finish is off in the playback
    (`m.expanded`): no pass runs there.
  - **Another face ends a line** (12-19): a sample whose nearest part normal is 60 degrees or more off the pixel's
    ends the line on its side of the pixel (those before it dropped, those beyond not taken), as on the CPU: rest
    material beside a thin wall read as a cusp otherwise. The cast keeps that normal, `exPartN` from `exLeftAt`,
    octahedral at 5 bits an axis, in the w of the normal texture above the operation (`exPackN`: w = op + 16384 x
    code; the operation is w mod 16384, `exSampleColor`, the reuse's same-surface test). A valley pixel
    beside a line's end reads the hill of its other side. Differs from the CPU: where the pixel's nearest part is another face than its stock's (normals 60 degrees or more apart: beside a wall, a riser cut by a flat tool), the finish pass builds no line round it (it would have an invented peak): Uncut where d0 is 0.1 mm or more, else not measured (-1, its Material left colour kept). Beside a wall the view's reference face is the wall, where the CLI's is the site's own face, so the two do not agree within about 0.1 mm of it. The normal is quantised (up to about 7 degrees against the 60 degree rule); code 0 is 'no part normal' (nothing within reach), its samples skipped as the CPU's; the operation tag is under 16384 (a warning in the console where it is not).
  - **Run only when the exact engine is idle**: the picture whole (`complete`, `prevExact`), the view still, no
    job and no moving frame; never on a reprojected or a coarse frame. It is made for the picture shown
    (`shownGen`, counted by `show`) and its cut: another shown meanwhile ends it and it begins again.
  - **A float target of the picture's size** (RGBA32F): a pixel's world point and its scallop in mm (-1 off the
    part, its own colour kept; 1e3 uncut). Two exist only while a picture is made: the one shown, and the one being
    drawn, which replaces it whole (and is then the only one held).
  - **In 128 x 128 tiles** (as the cast's), as many a tick as fits 25 ms. By the GPU's timer where there is one
    (the count scaled by 25 over the last batch's ms, 32 at most); else by the fence (seen done a frame late, so
    by the cast's own thresholds, 36 and 60 ms, 16 at most). Up by half at most a batch, down to half: an empty
    stretch of the screen costs next to nothing and a dense one may follow it. Never a whole screen in one
    draw. Every batch is timed, the last of a picture too (`ex.fin.longestMs`).
  - **The quad keeps only the colouring** (`FINISH_PAINT_GLSL`): the legend's colour of the finish picture's
    number, lit as the cast lit the material-left colour there. By `finishUse`: mode 1, the finish picture
    made for exactly this view and size, read pixel for pixel (it stays while a new one is made behind it for
    a changed colour range, then is swapped in whole: no flicker); mode 2, while the view moves or is
    another size, the last finish picture of the same cut carried over: each sample's world point is projected
    into it, and takes the colour stored there if the point stored there is within three of this view's pixels
    (the nearer of the two neighbours on the part, so an edge's far side does not widen it) and one and a half of that
    picture's own, so a zoom in still finds it. Colours never flip to Material left's as the view turns; stock
    newly shown, where nothing matches, keeps the cast's colours. Mode 0, where there is no finish picture of
    this cut, or the view has left what it covers (under 5% of the bar's screen box): the cast's colours. A
    replan makes a new exact stock with no finish picture at all, and one of another cut is never shown.
  - **The legend** says "waiting for the sharp view" while the sharp view is not shown, while there is no
    finish picture to show (mode 0), and at rest until the finish for this picture is the one shown
    (`finishCurrent`); not while the view moves and the last picture is carried over.
  - Tests: `ex.fin` (`draws`, `measured`, `longestMs`, `builtMs`), usereye's "the surface finish view" and
    `web/tests/finish_perf.mjs`.

  The engine's `surface_finish.rs` measures the
  same on the CPU's exact scene (the reference: sites on the part, rays along the normal).
 for the camera as it is. With Material left
  on they are not drawn at all (Mar, 2026-12-05; `syncFrame` in `web/machining.js`): they hid the 0
  to 0.3 mm colours, and while the view moved they stood over a picture still of where the view had
  been, the stock looking see-through.
- **The mesh, while it plays.** For a playback two such meshes are kept, of 0.1 and 0.2 mm grids
  (`crates/marcam-core/src/exact_patch.rs`), a share of their chunks in each worker: each chunk's
  grid points that are stock and its crossings. As the playhead moves on, the chunks the new moves'
  boxes meet have those sweeps alone cut out of them (the points they hold, the crossings they
  reach, each walked on from where it was through the exact pieces), and only the chunks that
  changed are sent to the page. Back: on from the nearest snapshot before (6 and 24 of them,
  their unchanged chunks shared). The finest is shown while it can be at the playhead within about 90 ms,
  else the other one, the finest catching up when there is time. Stopped, the exact picture as
  before; the chunks with a foil, or with a groove too narrow for the grid (one triangle in a hundred
  over 0.01 mm off), are made again on a grid of 0.05 mm, one at a time. They are begun when the
  playback opens or plays, whichever is first (their snapshots once it is paused). Zoomed in too close
  for the mesh, or before it is there: rays while they are within 0.3 s of the playhead, else
  whichever of the two is nearer it. On the knob at x100 the stock shown is a frame or two behind the playhead (by rays it was
  seconds), at x1000 about 0.1 s.
- **The GPU compiler.** On Windows, WebGL goes through ANGLE to D3D11's FXC, which inlines every
  call. The shader is therefore written with one call site for each costly function (loops
  over the work instead of calls in many places), which took the first build from 87 s to about
  3 s. It is built off the page (KHR_parallel_shader_compile, ahead of the first playback), and
  the browser keeps it after that (about 10 ms). Built is not ready: the cast writes three targets,
  and ANGLE builds a program ahead for one, so its first draw has FXC compile it again, on the GPU's
  own thread (seconds; Mar's impeller: the page stopped 7.5 s, twice, as Material left was turned on).
  So `ExactStock.compile` also draws each of the three programs once, one pixel, one at a time, each
  waited for by a fence polled from a timer (`warmDraw`): asked about a program while the GPU still
  compiled the one before (three's checks at a program's first use), the page stopped until it was
  done. The quad that shows the picture is built there too. The browser keeps that compile as well:
  on a later visit none of it takes time. That compile holds the GPU (the 3D view not drawn) for as
  long as FXC takes, so the rule holds still: the swept-volume test (`exHolds`), the tool's profile
  (`exSdTool`, one polygon or box measured), its straight piece's parts (`exHoldsStraight`, a loop over
  them), the part's normal and outline (`exLeftAt`, `exLeftHere`) each called in one place, and a loop
  with a call in it bounded by `exLoop` (a uniform, 1) so that FXC does not unroll it: the cast's
  program from 7.7 s to about 4.5 s (timed off the page: ANGLE's HLSL, from WEBGL_debug_shaders, put
  through d3dcompiler_47). The cast's program steps, walks and stretches in three loops (the
  stretch out of the walk: one loop made its longest tile 0.4 s against 0.17 s); the holes' does all
  three in one loop, a step begun where the walk before it ends, the same march step for step (about
  a second less to compile, its draws no slower). Side by side, the least of five, with the PC busy:
  the cast's 6.56 s against phase 1's 6.38 s (the stretch's run of poses and its search about 0.5 s
  of it); quiet: the holes' 3.43 s against phase 1's 4.11 s and three loops' 4.37 s. No array indexed by a variable
  (v6.3.0): FXC keeps one in indexable memory and takes far longer over the code round it, so the
  extent's quadric and lines are vectors (`qa`, `qb`, `L0` to `L3`, the lines tested one by one,
  `exLineOk`), the tool's profile six corners (`exSdEdge` an edge), the part's walks follow skip
  links (`exPartSkip`, the node after a subtree: the same nodes in the same order as the stack they
  had). The same sums in the same order: the same picture (exact_same's every pixel as v6.2.0's).
  Interleaved, the best of three: the cast's 5.98 s to 5.29 s, the holes' 4.93 s to 4.26 s; on the
  RTX 5080 Mar's impeller's hold as a fresh browser opens it 6.4 s to 5.7 to 6.0 s, its draws no
  slower (whole again after a turn 1.5 to 2.0 s, as before). (Sixteen distances as four vectors,
  written element by element, took FXC longer: `exHolds` keeps its array. A span's three parts and
  their extents in one loop took FXC 0.1 s less and the hold to 5.5 s, but its draws about 0.2 s
  longer to come whole after a turn: not taken.)
- **Checks.** `cargo test -p marcam-core exact` compares straight sweeps with brute force, and
  turning moves with the tool's poses every 0.01° (no miss, no invented material, no material
  passed over). `examples/exact_synth.rs` cuts a slot, a pocket, a diamond knurl and a 4-axis
  helix into a bar and works out each pixel by brute force from the tool's poses. The CPU cast
  matches it exactly, and `web/tests/exact_probe.mjs` holds the GPU's within 1 px at operation
  boundaries at four views, extreme zoom included, every ray to its end (`exWorkMax` 0); with
  `--cap <budget>` it casts again with that budget and counts the pixels that differ (none may) and
  those stopped. `exact_same` wants no stopped pixel left in a picture at rest, and casts the view
  again with a budget of 3,000 (`--resume-budget`, or several: `--resume-budgets 200,500,3000`; on the
  knob an eighth of its rays stop, resumed in 4 rounds) against no budget (`--resume-ref`, 0), the work
  scale held at 1 meanwhile (`__marcam.exactWorkScale`: the governor's scale, set by the GPU's timing,
  stopped other rays at other places run after run, and a red came and went; `--resume-rest <n>` the
  resumed draws' budget apart, `--resume-only` nothing after). A resumed ray whose last stretch took it
  both past its budget and out of the bar is done, the background (v7.3.1): kept as stopped, it was
  resumed from beyond the bar, where nothing holds its point, and drawn as the stock there (a pixel or
  a few on the knob's silhouette at budgets 200 to 2,500 on the RTX 5080, none since): the same, but for the GPU's two answers tile by
  tile (Mar, 2026-12-10: "allow whole tiles"): the knob's cast, with no budget too and on the shader
  before this one, takes one of two answers a 128 px tile at a time, a ten-thousandth of a millimetre
  apart, so the pixels that differ are not counted; none the stock in one only, none another
  operation's, the colour within the allowance and every point within 0.002 mm (Mar, 2026-12-13:
  "allow 0.002mm"; the RTX 5080's two answers reach 0.00118 mm on 11 whole tiles of the knob at budgets
  of 1,000 and more, the same with no fix and no budget, and held it red at 0.001 mm). Mar's impeller: 2,000
  (5,600 rays stopped, 4 rounds) against 80,000, as uncapped it nears the driver's reset. It starts once the plan and its simulation's line are in (the line comes in above the view and makes it shorter). `web/tests/exact_mesh.mjs` holds the mesh to the
  exact picture pixel by pixel (mm, pixels, what only one of them has) and times both;
  with `--play` the playback's too, at playheads played and scrubbed to. `web/tests/exact_play.mjs`
  measures a playback: new pictures a second, and how far the stock in them is behind the playhead.

The tri-dexel stays for everything else: the reports (material left, gouges, rapids through the
stock), collisions, rest material and snapshots.

## Evaluation: Material left and the scallop baked on the part's surface (branch `eval/matleft-surface-bake`, not merged)

Asked for by Mar's review (2026-12-24, group D): what Material left and Surface finish show is a
property of the part's surface, so measure it there once per toolpath change and draw it as colour
on the part while the view moves, instead of casting a ray a pixel again for every view. **The
picture at rest is unchanged: a ray a pixel, every ray to its end, no pixel filled from a neighbour,
no mesh in its place.** The bake is drawn only while the view moves, and after it stops until the
exact picture of that view is whole. `__marcam.surfaceBake = false` turns it off (main's behaviour);
`__marcam.surfaceBakeHold = true` keeps it on screen at rest (tests only).

**How it is made** (`web/gpu/bake.js`):

- **Samples.** The part's triangles are cut up (`subdivide`: rows along the longest edge, stitched)
  until no edge is over the level's spacing; samples in one cell of half the spacing whose faces'
  normals are within about 25 degrees share one site (`cluster`), so a part of far smaller triangles
  than the spacing costs by its area, not its triangle count. Levels 0.4, 0.2, 0.1 mm, each shown
  in place of the one before; then 0.05 mm on the 0.1 mm level's triangles whose corners disagree
  (over 0.03 mm apart, or of different kinds: stock, none, overcut), the tolerance doubled until at
  most 1.5 million samples are asked for, and left out when even that is too many (the knob's knurl).
- **Rays.** One a site, from 0.5 mm above the part along its normal, 1.5 mm long, into the swept
  tool volumes, as `surface_finish.rs` casts them. `RayBaker` draws sheets of 1024 x 512 rays in
  128 x 128 tiles with the cast's own program built as `EX_BAKE` (the ray's origin and direction
  read from two float textures in place of the camera's; `EX_HOLES` as the view's first pass), a
  ray stopped by its work budget resumed until none is left (counted by a one-pixel-a-tile shader
  read back), the result read back with `readPixels`. Its batches take turns with the view's own
  through the same fence (`ex.gpuDone` / `ex.fenced(..., "bake")`), about 30 ms of GPU each, and
  never two in a row while the view's picture is still being made.
- **The scallop** (Surface finish on): sites 0.8, 0.4, 0.2 mm apart, at each `surface_finish.rs`'s
  four lines of 101 rays 0.02 mm apart (404 rays a site) and its `prominence` ported to JavaScript
  line for line (the hill walk, the other-face rule, uncut over 0.1 mm), so the bake's numbers are
  the CLI's.
- **Stock that stands away from the part** is not on the part's surface, so the bake cannot show
  it: it is drawn from the stock's mesh (`exactmesh.js`), each of whose vertices has its distance to
  the part measured by the same baker (`EX_BAKE_POINT`), and only fragments 0.45 mm or more from
  the part are kept, in the legend's colours. Nearer than that the bake's own colour on the part is
  what shows.
- **Drawn** as two `MeshStandardMaterial` meshes (left, finish) with the measurements as vertex
  attributes (24 to 32 bytes a vertex) and the legend's ramp and bins in the fragment shader (the
  ramp's ends live, `exLeftLo`/`exLeftHi`); lit by the part's own faces. Each level's buffers are
  put on the GPU by a draw into a 1 x 1 target before it is first shown (`bakeWarm`): the frame it
  first appeared in took a third of a second otherwise.
- **Cached by toolpath**: one bake a cut (`ExactStock`'s scene), dropped with it (`dropExact`) and
  made again after a replan. View changes never start it again.
- **At rest after the bake was shown** the exact picture is cast whole (`ex.noReuse`), not
  reprojected from the last one: the bake covers the wait, and nothing is carried over from a view
  the picture was not made for.

**Measured** (chug, RTX 5080 through ANGLE/Vulkan, headless Chrome, view 966 x 640,
`web/tests/surface_bake.mjs`, 2026-12-24; one run each, the GPU shared with the llm-server):

| | knob (example) | Mar's impeller (355,710 triangles) |
| --- | --- | --- |
| Material left on: first picture | 36 ms (the exact picture, already there) | 34 ms (the same) |
| Bake: first level (0.4 mm) shown | 0.41 s | 2.9 s |
| Bake: 0.2 mm / 0.1 mm shown | 0.9 s / 2.1 s | 6.0 s / 12.4 s |
| Bake of Material left whole | 2.3 s (0.05 mm level left out: too many disagree) | 16.9 s (with 0.05 mm: 107,127 more sites) |
| Sites at 0.1 mm | 209,313 | 269,766 |
| Orbit, 120 frames, the bake drawn: p50 / p95 / worst | 16.7 / 17.1 / 30.6 ms (120 of 120 frames) | 16.7 / 16.9 / 24.0 ms (120 of 120) |
| Second orbit | 16.7 / 17.1 / 20.1 ms | 16.7 / 16.8 / 20.2 ms |
| Back to the exact picture after the orbit | 1.0 s, 0.5 s | 5.3 s, 2.9 s |
| Bake against the exact picture, same view, pixel by pixel (mm): p50 / p95 / p99 / worst | 0 / 0.0068 / 0.060 / 0.30 over 9,412 pixels | 0.0004 / 0.0155 / 0.063 / 0.219 over 15,926 pixels |
| ... pixels over 0.02 mm apart | 197 (2.1%) | 648 (4.1%) |
| Scallop bake: first level / whole | 3.9 s / 39 s (16.1 M rays) | 37 s / 215 s (18.5 M rays) |
| Orbit with Surface finish, the bake drawn: p50 / p95 / worst | 16.7 / 17.8 / 61.7 ms | 16.6 / 17.9 / 34.5 ms |
| Scallop bake against the finish picture, same view: same bin | 961 of 966 pixels | 354 of 613 pixels (553 within one bin) |

Against `marcam surface-finish` on the impeller (its 1,005 sites 1 mm apart, `--sites`, measured
again by the page's baker at the same points and normals): 738 sites measured by both, the same
legend bin at 728 (98.6%), within one bin at 735; the scallop's difference p50 0, p90 0.0003, p95
0.0009, p99 0.0048 mm, worst 0.185 mm (two sites the CLI reads as flat and the bake as 0.12 and
0.19 mm); the CLI's bins 514/102/42/36/28/16, the bake's 514/104/41/37/28/21. The CLI took 22.3 s
of measuring on the CPU for those sites, the page 7.7 s. In that run 218 sites the CLI calls uncut
were not measured by the bake at all (stock too far off the part for the cast to measure counted as
nothing seen); such rays now count as a plateau, as the CLI's do.

**What it shows.**

- While the view moves the frames are the display's (16.7 ms) on both parts with the colours on the
  part current, where main reprojects the last picture's rays and resumes the stopped ones.
- The bake is not the exact picture and must not stand in for it: one pixel in 25 on the impeller
  is over 0.02 mm off at this zoom (edges of cusps between 0.1 mm samples, the rim where stock meets
  the part), and the finish picture at rest and the scallop bake agree on the legend's bin in only
  six pixels of ten on the impeller, the two measuring along different lines (the picture's
  neighbours on screen, the bake's four lines on the part). The CLI is the reference there, and the
  bake agrees with it.
- The scallop bake is slow on the impeller (over three minutes for 0.2 mm), 404 rays a site.
- Coming back to the exact picture after an orbit takes longer with the bake than main's
  reprojection does, since it is cast whole.
- On the RTX 3080 Ti with 632 MiB free the WebGL context was lost in 3 of 6 runs, twice with the
  bake off (during the exact stock's first picture): GPU memory there blocks the sharp view itself,
  bake or no bake. All figures above are from the RTX 5080 (about 1.1 GiB free).
