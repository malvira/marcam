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
  `How::STEPS` in `exact.rs` for `crates/marcam-core/examples/exact_ab.rs`): the colour the same on every ray, `t`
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
- **The last rays finished on the CPU (`web/gpu/exacttail.js`; on by default, Mar 2026-12-24; off with `?cputail=0` in the page's address, or `globalThis.__marcam.exactCpuTail = false`; the flag may also be an object of its settings; by itself only where the pool has 4 workers or more, 8 threads, as measured: `true` forces it).**
  The settle after a turn is bound by the few dozen longest rays, one ray's thousands of work units on one GPU
  thread a round, and the rounds before them. From `after` (1) resume rounds on, at the first round with `max` (1,200)
  rays or fewer still stopped, their pixels are read back (the tiles with any), each ray is worked out as the shader does (the
  uniforms the job's last resume draw used: `exRayF/X/Y`, `exCam`, `exViewport`, t counted from `tb`) and cast to the end by the
  engine (`exact_cast` in `marcam-wasm`: `Scene::cast_through` over the packed pieces and the empty-cell grid, so the same f32
  pieces the GPU reads) in the mesh's workers (`mesh0` ...: `min(8, cores / 2)` of them, one pool and one budget for both; a worker
  answers one call at a time, so a cast waits behind a mesh chunk it meets; each holds the scene a second time, for casting).
  The workers are given the scene when the exact stock is ready, so the first turn does not pay the 2.9 s of building it. The
  answers are written into the picture's targets as stopped rays' kept marches (piece, colour piece, t, normal; walk done), a ray
  leaving the bar as nothing, and the next resume round finishes them in one step of no work: the material left's distance, the
  colour and the depth are the GPU's own, never the CPU's. **The picture never waits for the workers** (2026-12-25): the GPU's
  rounds go on while they cast, and the answers are written at the first round's start after they come, only for the rays
  still stopped then (one the GPU finished meanwhile is marked done and is left alone); the picture whole first, the cast is
  stopped and dropped. Before, the rounds stood still until the answers came or 3 s had passed: in the first orbit after a
  page's load the mesh's short jobs sat between the cast's chunks on every worker, the hold rule below did not see them (none
  out over 250 ms), and the picture waited the whole 3 s for nothing. Left to the GPU's rounds: the camera inside the stock, an orthographic
  view (its near plane is far behind the camera), a worker that fails, the whole cast taking over 3 s (`timeout`; the workers' first scene has 15 s, `warmTimeout`), or none of the workers has answered a first chunk in 400 ms (`early`; they are all busy with the mesh, as after a live orbit): the cast is then stopped, the late answers dropped. A chunk held by a worker the mesh is using is cast again by a free worker 150 ms (`hedge`) after it was sent, or after that worker's last answer if later; the first answer counts. No hand-off is made while a mesh job has held a worker for over 250 ms (`ExactMesh.heldMs`): tried again in the next round.
  **The rays go out 12 a chunk (`chunk`; fewer when there are too few to give every worker its chunks), two chunks to a worker (`ahead`)**, one being cast and the next queued in the worker (2026-12-25). With 6 rays and one
  chunk out, each answer waited about 21 ms for the page's main thread, busy with the GPU's rounds, before the next was sent (0.7 ms when the rounds stood still): the workers were idle half the cast, which took 0.89 to 1.09 s against 0.45 s; a ray's own time was the same, 3.5 ms. A queued chunk begins in a
  task of its own in the worker (`CastTurns`), after the messages that came while the one before ran: a call of the mesh's goes before it, and a cast stopped (timed out, the view moved on, the stock gone) or done has it dropped (`castStop`), so that at most the chunk being cast (40 ms, 0.1 s at most) is in the way of either. `web/tests/castqueue.test.mjs` checks the queue with no GPU, in the real `worker.js`.
  Off, nothing of it runs (the flag is read
  where a round begins) and the picture is the GPU's as before. Measured (Mar's impeller-13, 148k pieces, RTX 3080 Ti, a turn of 0.2
  rad, the llm-server idle): settle 6.1 s pure GPU, 4.0 s handing over about 1,200 stopped rays in 8 workers (4.25 s at 300 rays,
  4.3 s at 3,000; 4 workers 4.4 to 5.1 s); the picture's t within 0.16 um, the colour operation different on 33 of 618,240 pixels,
  normals over 1 degree on 16 (ties on edges). On the op test impeller (74,631 pieces) there is no gain: its GPU tail is short.
  After a live orbit the mesh holds the workers, so the hand-off is skipped and the settle is the pure GPU's (8.1 to 8.7 s on against 7.7 to 8.8 s off, the same). `web/tests/matleft_stragglers.mjs` measures and checks it (its pure-GPU turns set the flag false); `post_orbit_frames.mjs --flags '{"exactCpuTail":false}'` gives the orbit's settle with it off; `matleft-cpu-stragglers/results.md` and `matleft-combined/results.md` (chug) have the runs.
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
- **Resolution slider** (Mar, 2026-12-18). Material left's
  colour bar has Resolution, 20 to 100% (`view.leftFin`; `ExactStock.setRes`). `castSize` gives the
  size the picture is cast at: the drawing buffer's scaled by it. The rays come from the bound target's
  viewport, so a smaller target is the same view in fewer pixels; the quad shows it with `uScale` of the
  target against the drawing buffer (`real`), a pixel stretched. A change of the slider is a change of the
  cast size, handled as the view's own size changing. At 100% `castSize` returns the buffer's size
  object and nothing else changes; no draw is bigger than a tile, whatever the slider. It acts with
  Material left on in planning only. Measured (RTX 5080, 966x640, Mar's impeller,
  `web/tests/matleft_res.mjs`): a turn settles in 3.5 s at 100%, 2.9 s at 75%, 2.4 s at 50%, 1.3 s
  at 35% (time falls slower than the pixels: a fixed cost); the edges go blocky and a thin blade tip is
  partly lost at 35%. A second slider for the picture while the view moves (Preview) was tried and
  dropped: orbit frames are at the 16.7 ms vsync tick at every setting (the mesh is never shown with
  Material left on). Turning Material left off, or opening the playback, below 100% recasts the plain
  stock at full size (seconds on the impeller); the old blocky colours stay until it is cast.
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
  passed over). `crates/marcam-core/examples/exact_synth.rs` cuts a slot, a pocket, a diamond knurl and a 4-axis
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

## Evaluation: Material left and the scallop baked on the part's surface (branch `eval/matleft-surface-bake-v5`, not merged)

Asked for by Mar's review (2026-12-24, group D): what Material left and Surface finish show is a
property of the surface, so measure it once per toolpath change and draw it as colour while the view
moves, instead of casting a ray a pixel again for every view. **The picture at rest is unchanged: a
ray a pixel, every ray to its end, no pixel filled from a neighbour, no mesh in its place.** The bake
is drawn only while the view moves, and after it stops until the exact picture of that view is whole.
`__marcam.surfaceBake = false` turns it off (main's behaviour); `__marcam.surfaceBakeHold = true`
keeps the moving view's picture on screen at rest (tests only).

**Second version (2026-12-24, after Mar tried the first): the colours are carried by the stock's own
mesh, not drawn on the part's surface.** The first version is described under "The first version, and
what Mar saw" below; its two faults were of one kind, a moving picture that was not the stock's.

**How it is made** (`web/gpu/bake.js`, `web/gpu/exactmesh.js`):

- **The shape drawn is the stock's**: the exact stock's mesh (`exactmesh.js`, main's own mesh for
  the moving view in the operations' colours, 0.4, 0.2, then 0.1 mm grids), so a knurl's grooves, an
  engraving, stock left standing and steps are there as in the exact picture. It is shown under main's
  own rule (`fits`: under a pixel and a half off the exact surface in this view); zoomed in past that,
  or before the mesh or its values are there, the moving view is main's (rays, reprojected).
- **Material left**: each vertex of that mesh has its distance to the part measured, as the cast
  measures it at a pixel's hit point (`EX_BAKE_POINT`: a point a texel of a sheet of 1024 x 512, the
  part's triangles' tree walked on the GPU; half a million vertices take 30 to 90 ms). Kept as vertex
  attributes (`aLeft`, and `aLK`: overcut, by the cast's own rule, never where a knurl or an engraving
  cut by intent; past the part's ends, the uncut stock's colour). A finer mesh level is measured when
  it arrives; the mesh is not drawn in these colours until every chunk of it has its values.
- **The scallop** (Surface finish on): sites on the part's surface 0.2 mm apart (`subdivide`,
  `cluster`), at each `surface_finish.rs`'s four lines of 101 rays 0.02 mm apart (404 rays a site,
  `RayBaker`: the cast's own program built as `EX_BAKE`) and its `prominence` ported to JavaScript
  line for line, so the sites' numbers are the CLI's. **One spacing, the finest; nothing of it drawn
  before a first part of its sites is whole** (fourth version, below: one site in each 0.3 mm first,
  then the rest; until the first part is whole the moving view is main's). Each vertex of the stock's mesh then
  takes the sites round it (`paint`): those within 0.3 mm along the site's face and 0.75 mm above or
  under it whose face is turned as the stock is there (within about 72 degrees: never the other side
  of a thin blade), weighted by how near they are: the cut sites' weighted mean; uncut where every
  measured site round it is, and where both kinds are round it only when half that weight or more is
  uncut and the vertex itself stands more than 0.1 mm from the part (third version, below); stock
  0.45 mm or more from the part is uncut; a vertex with no measured site round it keeps material
  left's colour, as the exact picture leaves what is not on the part. No vertex takes one site's
  value whole.
- **Drawn** by the mesh's own `MeshStandardMaterial` (uniform `exBaked`: 0 the operations, 1 material
  left, 2 the scallop; the legend's ramp and bins in the fragment shader, the ramp's ends live).
  A chunk's new buffers are put on the GPU by a draw into a 1 x 1 target before it is next shown.
- **Its batches go through the view's own fence** (`ex.gpuDone` / `ex.fenced(..., "bake")`), about
  30 ms of GPU each (about 100 ms while the view rests with its picture whole: fourth version). **The picture first** (third version): while the view's picture is not whole the
  bake puts a batch on only when the picture's step has left the GPU free three frames running (as
  while its last rays are on the CPU); all of the GPU once the picture is whole.
- **Cached by toolpath**: one bake an exact stock, dropped with it (`dropExact`) and made again after a
  replan. View changes never start it again.
- **At rest after the mesh was shown** the exact picture is cast whole (`ex.noReuse`), not reprojected
  from the last one; begun 60 ms after the view last moved (main: 120 ms, its moving frames going on
  meanwhile), and shown in the frame it is whole.

**Measured, second version** (chug, RTX 5080 through ANGLE/Vulkan, headless Chrome, view 966 x 640,
`web/tests/surface_bake.mjs`, 2026-12-24 19:2x-19:3x UTC; one run each, the GPU shared with the
llm-server). Material left was turned on as soon as the plan was done, while the stock's mesh was
still being made; the first version's figures in brackets.

| | knob (example) | Mar's impeller (355,710 triangles) |
| --- | --- | --- |
| Material left on: first picture | 20 ms (the exact picture, already there) | 19 ms (the same) |
| Mesh in material left's colours: first (0.4 mm grid) | 1.6 s [0.4 s] | 9.6 s [2.9 s] |
| ... its 0.2 / 0.1 mm grids | 3.1 s / 10.5 s [0.9 / 2.1 s] | 18.4 s / 46.1 s [6.0 / 12.4 s] |
| ... of which measuring the vertices | 0.3 s for 2.4 M vertices (the three grids) | 0.2 s for 1.0 M vertices |
| Orbit, 120 frames: p50 / p95 / worst | 16.7 / 18.2 / 20.8 ms, 120 of 120 frames the mesh [16.7 / 17.1 / 30.6] | 16.6 / 17.7 / 18.9 ms, 120 of 120 [16.7 / 16.9 / 24.0; main 16.8 / 37.2 / 141] |
| Second orbit | 16.7 / 17.8 / 19.4 ms | 16.7 / 17.2 / 18.0 ms |
| Back to the exact picture after the orbit | 1.1 s, 0.5 s | 5.3 s, 2.9 s |
| Moving picture against the exact picture, same view, pixel by pixel (mm): p50 / p95 / p99 / worst | 0 / 0.0002 / 0.0017 / 0.047 over 10,010 pixels [0 / 0.0068 / 0.060 / 0.30] | 0.0003 / 0.0025 / 0.0065 / 0.127 over 16,858 [0.0004 / 0.0155 / 0.063 / 0.219] |
| ... pixels over 0.02 mm apart | 3 (0.03%) [2.1%] | 80 (0.5%) [4.1%] |
| ... the two surfaces over 0.1 mm apart (the shape) | 10 of 80,184 pixels [17,307 of 80,041: the knurl] | not measured |
| Scallop: sites measured and the mesh coloured | 27.9 s, 16.1 M rays, colouring 2.0 M vertices 0.5 s [39 s, first blocks at 3.9 s] | 133 s, 13.3 M rays, colouring 0.9 M vertices 1.1 s [215 to 240 s, first blocks at 37 s] |
| Orbit with Surface finish: p50 / p95 / worst | 16.7 / 18.0 / 19.5 ms [16.7 / 17.8 / 61.7] | 16.7 / 19.2 / 23.1 ms [16.6 / 17.9 / 34.5] |
| Scallop against the finish picture, same view: same bin | 925 of 947 pixels | 352 of 659 pixels (569 within one bin) [354 of 613, 553] |
| The same from the screen (the legend's colour by hue, the part's pixels) | 99.4% the same colour | 74% the same, 89% within one bin, 10.6% two or more apart [43 to 51% the same, 38 to 47% two or more apart] |

Against `marcam surface-finish` on the impeller (its 1,005 sites 1 mm apart, `--sites`, measured again
by the page's baker at the same points and normals): 738 sites measured by both, the same legend bin
at 728 (98.6%), within one bin at 735; uncut by both 267, by one alone 0.

**What it shows.**

- While the view moves the frames are the display's on both parts, the colours current and the shape
  the stock's. The mesh takes longer to be there than the first version's first level did (it is made
  by the engine's workers after the plan: 10 s on the knob and 46 s on the impeller for the 0.1 mm
  grid); until then the moving view is main's.
- Material left on the mesh is nearer the exact picture than it was on the part's surface (p99 0.002
  to 0.007 mm against 0.06): it is measured where the stock's surface is, as the picture's rays measure
  it, not along the part's normal.
- The scallop on the mesh is not the exact finish picture and must not stand in for it: three pixels
  in four have the same colour on the impeller, nine in ten within one bin. The two measure along
  different lines (the picture's neighbours on screen, the sites' four lines on the part) and the mesh
  blends sites 0.2 mm apart, so its bands are wider than the picture's. The CLI is the reference, and
  the sites agree with it.
- The scallop takes over two minutes on the impeller (404 rays a site); the moving view is main's
  meanwhile.
- Coming back to the exact picture after an orbit: measured against main in one page under "Third
  version" below (level with main on the first orbit, sooner on the next).
- On the RTX 3080 Ti with 632 MiB free the WebGL context was lost in 3 of 6 runs, twice with the bake
  off: GPU memory there blocks the sharp view itself, bake or no bake. All figures are from the RTX
  5080 (0.7 to 1.2 GiB free).

### The first version, and what Mar saw (2026-12-24)

The first version (commits ed6e10eb, fbf3445c) cut the PART's triangles up into samples 0.4, 0.2 and
0.1 mm apart, cast a ray a sample along the part's normal, and drew the part's surface coloured by
them, lit by the part's own normals; the scallop the same at 0.8, 0.4 and 0.2 mm, each level shown as
it was done; of the stock's mesh only what stood 0.45 mm or more from the part was drawn over it.
Mar, on :8024:

1. **"material left is faster but the knob lost it's knurls"** (the Knob example, Material left on,
   the view turned). Reproduced (`surface_bake.mjs --knurl`, `fable-review/d-out/knurl-fix/before2`):
   at rest the exact picture shows the knurl; while the view turned, and until the exact picture of
   the new view was whole (about a second here), the knob was a smooth blue cone. **Cause: the shape
   drawn was the part's.** The knurl is cut INTO the part by intent (its operation is in the cast's
   `intended` set, so the stock inside the part there is not an overcut and its material left is 0):
   the bake's colour was right, blue, and it was painted on the part's smooth cone. The moving
   picture's surface was over 0.1 mm from the exact picture's on 17,307 of 80,041 pixels of that view
   (p90 0.79 mm); with the stock's mesh, on 10 of 80,184 (p99 0.006 mm). The same hid the stock left
   standing under 0.45 mm on the impeller (its roughing's fins were drawn as the blue part), and the
   stock's mesh's own colours were the operations' (the shader's colour was set before the
   operation's, which then replaced it: the knob's shoulder, 0.5 mm of stock, came out blue, not red),
   and chunks of a finer mesh level never measured were not drawn at all (the uncut bar gone from
   Mar's picture).
2. **The moire** (fine dotted rings at the cone's end and on the shoulder, rainbow rings on the neck).
   Not two surfaces in one place: with every other object in the scene hidden and the bake's one mesh
   drawn alone the dots are still there (`knob-on-knurl-diag-bake-alone.png`), the scene held one bake
   mesh and nothing else within 0.45 mm of it, and the depth buffer (24 bits, near 0.1, far 2000)
   tells surfaces 0.006 mm apart at that distance. **It was the samples**: single samples differing
   from their neighbours, drawn about a pixel each, beat against the pixel grid. At the knob's end
   7,240 of the 61,200 samples in that millimetre of X found no stock within the ray's reach (the
   chamfer and the grooves had cut it away along the ray) and were left as holes between samples
   that did; on the neck the samples' material left had a deviation of 0.07 mm with one edge in 20 to 40
   joining samples over 0.1 mm apart (the roughing's ridges, finer than the samples), which is the
   rainbow. The rainbow on the neck was not reproduced in the test's own views; the dots were.
   Gone with the part's surface no longer drawn: the stock's mesh is one closed surface whose
   vertices' values vary as the stock does.
3. **"surface finish view is messed up w/ impeller"**: a patchwork of flat blocks a millimetre or so
   across, bins apart side by side, and blocky grey. Reproduced (`--patchwork`, pictures 5 s, 40 s,
   120 s after Surface finish is turned on and when the bake is done): Mar's picture is most likely the
   0.8 mm level (shown from about 40 s after Surface finish was turned on until the 0.4 mm level was
   done, a minute later; the 0.2 mm level at 240 s), drawn while the view turned or before the finish
   picture of the new view was whole. **Cause: one site's scallop was given whole to
   every sample of its cell** (`cluster`: the samples of a cell take "the first of them met"), no
   blending, on a surface whose scallop changes every 0.2 mm: of the 1,770 cells of 0.8 mm that the
   0.2 mm level's values fall in, 1,005 hold values of two or more bins and 687 values two or more bins
   apart. The sites themselves were right (against the CLI's 1,005 sites: 738 measured by both, the
   same bin at 728; uncut by both 267 of 267); what was shown at the CLI's sites was not: the same bin
   at 493 of 708 with the 0.8 mm level, 553 of 715 with 0.4 mm, 599 of 722 with 0.2 mm, and grey where
   the CLI is not uncut at 30, 23 and 16 sites. Against the exact finish picture of the same view,
   from the screen: the same colour on 43 to 51% of the part, two or more bins apart on 38 to 47%
   (after: 74% and 10.6%, and nothing baked is drawn before the sites are whole).
   Also found: turned on after Material left's bake was whole, the scallop was never baked (the bake
   was only stepped while it had something to make, and only its step noted that the scallop was
   wanted).

**The check** (`web/tests/surface_bake.mjs`, with the GPU, through the test lock): `--knurl --assert`
on the knob and `--patchwork --assert` on the impeller (a local fixture, so not in usereye, whose
"the surface bake" section stays for the knob's orbit). Both look at the page's own screenshots, as a
person would: one view three ways, a shot while it turns, the exact picture where it rests, and the
moving view's picture held in that same view.

- The knob, Material left, the same from near, and Surface finish: the knurl's grooves are fine detail
  of the picture (each pixel's brightness less the mean of the 5 x 5 round it, over the stock's pixels
  inside its outline). At rest that detail must be there (rms 1.5 of 255 or more: 5 to 7 measured);
  while turning, at least half of it; held, alike the exact picture's (correlation 0.5 or more: the
  same grooves in the same places; 0.07 to 0.23 on the first version, 0.73 to 0.84 now), and the
  colours no more than 48 of 255 apart on 90% of the stock (15 to 21% apart on the first version in
  Material left, under 0.1% now).
- The impeller, Surface finish, 5 s, 40 s and 120 s in and when the bake is done: the part's pixels'
  colours named by hue as the legend's bins (grey: uncut), the moving view's picture against the exact
  one: the same colour on 60% or more, two or more bins apart on 20% or less, grey where the exact
  picture is not on 5% or less. 60 and 20 because the exact finish picture and the sites measure along
  different lines and agree on about three pixels in four at best (above), while the patchwork was at
  43 to 51% and 38 to 47%: the limits sit between. Before the sites are whole the moving view is rays,
  and agrees with itself.
- A bound on fine detail the exact picture does not have (a moire: under 2% of the stock's pixels) is
  kept, but it did not tell the first version's dots from none at these zooms (0.3 to 0.6% both), so
  the moire's absence rests on the part's surface no longer being drawn, not on that number.

### On v12.4.0 (branch `eval/matleft-surface-bake-v2`, 2026-12-24)

The same change put on main at 89f80ad0 (v12.4.0) as one commit (the published
`eval/matleft-surface-bake` is left as it was). Main's three releases since meet the bake in the exact
view only: the Resolution slider and the CPU hand-off of the last rays change how the picture at rest
is made, not the stock's mesh or its colours. Run again there (RTX 5080, view 966x640):

| | knob | impeller-13 |
|---|---|---|
| orbit, Material left: p50 / p95 / worst | 16.7 / 17.7 / 21.4 ms | 16.7 / 17.5 / 18.8 ms |
| orbit, Surface finish | 16.7 / 18.3 / 20.0 ms | 16.7 / 17.6 / 18.3 ms |
| the mesh's colours whole after | 11.4 s | 44 s |
| the finish's sites and paint after | 28 s | 125 s |

`--knurl` and `--patchwork` pass with the hand-off on (the default) and with `--cputail 0`, with the
same numbers on the knob (alike 0.842, 0.826, 0.732). With `--res 0.5` the picture at rest is the
coarser of the two (a quarter of the rays, enlarged), so the mesh's grooves agree with it less: alike
0.546, 0.544 and 0.474 on the knob, the moving picture's own detail unchanged (5.81, 4.35, 4.86 of
255). The check's limit under the slider is 0.4 for that reason (the first version gave 0.07 to
0.23); the impeller's finish colours agree on 72% of the part at 50% (74% at 100%).

Where the CLI's 1,005 sites are looked up on the mesh as drawn (778 found): the same bin on 586 of
729, within one bin on 698, two or more apart on 31; uncut in both 17, grey shown where the CLI has a
value 9, a colour shown where the CLI says uncut 8. The sites themselves agree with the CLI (728 of
738 the same bin, uncut the same 267 of 267); the rest is the blend between sites 0.2 mm apart.

### Third version (branch `eval/matleft-surface-bake-v3`, 2026-12-24): the settle, and the uncut's border

Two things Mar's second look left open: the view took longer to come to rest (8.4 s read on the
impeller, against 5.3 s for main), and grey smeared over the border where the cut meets uncut stock.

**The settle.** `surface_bake.mjs --settle` measures it in ONE page from ONE view: the bake on and off
(`__marcam.surfaceBake = false`: main's behaviour), the CPU hand-off of the last rays on and off, which
of the two goes first turned about each time, and what the picture's job was at frame by frame. The two
figures above were not of one base: 5.3 s was main at 5ce64c69, before the CPU hand-off; on 89f80ad0,
bake off, the same orbit takes 7 to 8.5 s. Where the time goes on the impeller (966 x 640, the bake
off or on alike): about 4 s casting the tiles and in resume rounds until 1,200 rays or fewer are
left, 3.0 s on the CPU, which times out there (`exacttail.js`, `timeout`; 1,150 to 1,200 rays left
after 43 to 46 rounds), then about 1.3 s more rounds on the GPU. That is main's own, and worth a look there:
the hand-off costs this view 3 s it does not get back.

What the bake itself cost, and what was done:

- **While the scallop's sites were measured** (two minutes on the impeller) the bake took a GPU batch in
  turn with the picture's: 22 to 41 s to come to rest on the impeller and 2.3 to 3.3 s on the knob
  (view 532 x 308), against 8.6 to 18.4 s and 0.9 to 1.6 s with the picture first (above), turn and
  turn about in one page; 8.2 to 16.6 s on the impeller at 966 x 640.
- **The whole cast began 120 ms after the last move with nothing made meanwhile** (main's moving
  frames of the same view go on in that time and are kept): now 60 ms.
- **The picture was shown a frame after it was whole** (the mesh hidden the frame after): the same frame.
- **The mesh was drawn every frame while it stood at rest**, hundreds of chunks, the same picture each
  time; while the last rays were on the CPU that kept the page's thread from the workers' answers (the
  hand-off 0.3 to 0.5 s on the knob with it not drawn, 0.5 to 0.75 s drawn; two runs, one each way).
  Not drawn then (ten times a second at most). Only then: with the picture's batches on the GPU an undrawn page made the rounds a third
  longer (measured: `--redraw always` against none drawn at rest), so there every frame is drawn.

Measured after (chug, RTX 5080, view 966 x 640, 2026-12-24 23:0x UTC, a full test suite running on the
machine meanwhile, load 15 to 28: the spread is the machine's; `fable-review/d-shots/v3`), seconds to
the exact picture whole after a 120-frame orbit, each figure one orbit, the pairs from the same view:

| | bake on | bake off (main's behaviour) |
| --- | --- | --- |
| knob, first orbit | 1.68, 1.54, 1.96, 1.77 | 1.67, 1.77, 1.60, 1.71 |
| knob, the next orbit | 0.77, 0.66, 1.01, 0.79 | 1.04, 1.16, 0.90, 1.08 |
| knob, CPU hand-off off, first / next | 0.92, 0.92, 0.95, 0.94 / 0.48, 0.53, 0.46, 0.50 | 0.99, 1.35, 1.32, 0.99 / 0.53, 0.58, 0.55, 0.51 |
| impeller, first orbit | 8.55, 8.44 | 8.09, 8.45 |
| impeller, the next orbit | 1.30, 1.32 | 2.07, 3.77 |
| impeller, CPU hand-off off, first / next | 5.08, 6.00 / 2.87, 3.22 | 9.62, 9.48 / 2.86, 2.77 |

With the hand-off on (the default) the first orbit is level with main on both parts (the knob 2% over
by the medians, the impeller 3% by the means, both inside the spread) and the next one sooner; with it
off the bake is sooner on the first and level on the next (main spends 4.5 s there on a moving frame of
the view at rest before it casts it whole). On the same harness with only the first and third of
these changes in, impeller at 532 x 308: 4.35 against 4.35 s and 9.99 against 8.03 s.

**The uncut's border.** In the second version a vertex was uncut where the greater weight of the sites
round it was, and an uncut vertex's scallop was 0. Two faults at a border: the grey reached over stock
that is cut (the weight of uncut sites up to 0.3 mm off deciding for a vertex lying on the cut surface),
and a triangle crossing the border ran its scallop down to 0 at its uncut corner, a rim of the
smoothest bins along the grey. Now (`BORDER` in `bake.js`): at a border a vertex is uncut only if it
stands more than 0.1 mm from the part itself (its own distance, measured for Material left: stock no
higher than `FINISH_UNCUT` is cut by `surface_finish.rs`'s own rule) and half the weight round it is
uncut; and every vertex with a cut site round it carries the cut sites' scallop, the uncut ones too,
so no triangle interpolates from a scallop to nothing. The uncut flag is still thresholded in the
fragment shader, so the edge is a line inside a triangle (0.1 mm), not a blend.

Compared in one page and one view on the impeller (`--patchwork --borders ...`: the mesh coloured again
from the same sites under each rule, held, against the exact finish picture already on the screen;
`fable-review/d-shots/v3/imp-borders2.log`):

| rule | same colour as the exact picture | two or more bins apart | grey in the mesh alone | grey in the exact picture alone | at the CLI's sites: uncut in both / mesh alone / CLI alone |
| --- | --- | --- | --- | --- | --- |
| second version | 74.0% | 10.6% | 1.1% | 2.4% | 17 / 9 / 8 |
| **third: half the weight and over 0.1 mm** | 74.1% | 10.5% | 0.7% | 2.4% | 17 / 8 / 8 |
| ... and the vertex's height for its scallop there | 73.3% | 11.6% | 0.7% | 2.4% | 17 / 8 / 8 |
| by the vertex's height alone, over 0.15 mm | 72.8% | 12.1% | 1.0% | 2.6% | 16 / 14 / 9 |
| ... over 0.2 mm | 72.4% | 12.6% | 0.5% | 3.7% | 5 / 3 / 20 |
| what the nearest site is (and over 0.1 mm) | 73.4% | 11.5% | 0.8% | 2.3% | 15 / 9 / 10 |
| three quarters of the weight | 72.7% | 12.4% | 0.3% | 3.7% | 5 / 0 / 20 |

The grey over cut stock is down by a third (1.1% to 0.7% of the part's pixels) and its edge is a line;
the smoothness is kept (74% the same bin, 89.5% within one). **What is left is not the blend**: the
exact finish picture is grey on 2.4% of the part where the mesh has a colour, under every rule tried,
and of the CLI's 25 uncut sites found on the mesh 8 are coloured there, with 8 more grey where the CLI
has a value, whichever way a vertex takes its sites. In the blades' root fillets the sites 0.2 mm
apart are uncut and cut by turns along the fillet (most likely rest material about `FINISH_UNCUT`
thick, the sites' lines ended by the blade's wall: not looked into further), where the exact picture,
whose lines run on the screen, has a thin red line and one grey wedge. Sites finer than 0.2 mm or the
uncut decided from the mesh's own distances would be the next thing to try. Pictures: the fillet
under the second version, the third, and the exact picture, `fable-review/d-shots/smear-compare-v2_v3_exact.png`.

**The knurl and the smoothness, again** (final code): the knob's alike 0.842, 0.826 and 0.732 as before;
with `--res 0.5`, 0.546, 0.544 and 0.474, so the limit of 0.4 under the slider still stands where it
should (the first version: 0.07 to 0.23; nothing in this version changes the mesh or the picture at
rest); the impeller's finish 74.1% the same bin.

### Fourth version (branch `eval/matleft-surface-bake-v4`, 2026-12-25): the wait before the colours, and the grey at uncut borders

Mar kept the third version as a test build, with two things to reduce: the wait until the baked
colours are there (on his impeller about 50 s for Material left and 2 to 2.5 min for Surface finish),
and the grey left at the borders of uncut stock.

**Where the wait goes** (`surface_bake.mjs --complete`, the third version on :8025, chug, RTX 5080,
view 966 x 640, machine load about 20):

| | knob | impeller |
| --- | --- | --- |
| Material left: the mesh in its colours, first / finest grid | 3.5 s / 15.2 s | 15.7 s / 61.0 s |
| ... of which the stock's mesh being made, 0.4 / 0.2 / 0.1 mm grid | 4.5 / 2.3 / 9.1 s | 16.7 / 10.9 / 34.3 s |
| ... of which measuring the vertices | 0.3 s | 0.3 s |
| Surface finish: all sites measured and the mesh coloured | 28.6 s | 162.9 s |
| ... rays, sheets of 524,288, resumed rounds | 16.1 M, 31, 458 | 13.3 M, 26, 3,634 |

- **Material left's wait is the stock's mesh**, made by the engine's workers (`exact_mesh.rs`), not
  the bake: measuring a million vertices is a third of a second. The first grid is mostly each worker
  making its scene of the pieces (about 2 s on the knob, 3 s and more on the impeller), and the first
  worker's was waited for before the others began theirs.
- **Surface finish's wait is the GPU casting the sites' rays**: 404 a site, each about as dear as a
  pixel of the exact picture (1.1 us a ray on the knob, 9 to 12 us on the impeller, whose turning
  pieces' boxes overlap far more: the work is in the last walk of the pieces' tree, at the ray's end,
  which finds that nothing holds the point).

**What was changed.**

- **The scallop's first level** (`FINISH_FIRST`, 0.3 mm in this version; off since the fifth): the sites are still those of the finest
  spacing, 0.2 mm, each measured once, but one in each cell of 0.3 mm is measured first (`firstOf`:
  43% of the impeller's sites, 47% of the knob's), and the mesh is coloured from those alone, blended
  over their own spacing (`BLEND` of 0.3 mm), while the rest are measured; then it is coloured again
  from all of them. A chunk coloured from the first level beside one already coloured from all is
  drawn (each is a whole colouring). `?bakefirst=0` in the address (or `__marcam.surfaceBake =
  { finishFirst: 0 }`) turns it off: nothing drawn before all sites are measured, as in the third
  version; `?bakefirst=0.4` takes one site in each 0.4 mm (29% of the impeller's sites).
- **Why 0.3 and not 0.4**, on the impeller, the mesh coloured again in one page and one view from the
  same sites (`--patchwork --rounds done --borders first:0.4,first:0.3,first:0`, the finest mesh,
  `d-shots/v4/imp-q3.log`; with the wall's-foot rule below still in, which moves these by 0.2),
  against the exact finish picture and against the CLI's 1,005 sites:

  | coloured from | same colour as the exact picture | two or more bins apart | grey in the exact picture alone | at the CLI's sites: same bin / two or more apart / uncut in both, mesh alone, CLI alone |
  | --- | --- | --- | --- | --- |
  | all sites (0.2 mm) | 73.8% | 11.2% | 3.3% | 587 of 730 / 31 / 17, 8, 8 |
  | one in each 0.3 mm | 70.7% | 13.1% | 3.5% | 554 of 728 / 57 / 15, 10, 10 |
  | one in each 0.4 mm | 67.4% | 15.8% | 3.9% | 531 of 733 / 86 / 6, 5, 19 |

  **The first level is a coarser picture than the last, and is on the screen until the last is
  whole**: three points fewer pixels of the exact picture's colour and two more two bins apart at
  0.3 mm; at 0.4 mm twice that, and the uncut at the CLI's sites mostly lost. It is not the patchwork
  of the first version (43 to 51% the same, 38 to 47% two or more bins apart: one site's value over
  a whole cell, unblended). Whether a level three points coarser is worth having the colours sooner
  is Mar's to say: `?bakefirst=0` is the third version's behaviour.
  **Mar's answer (2026-12-25): off.** "id rather see nothing but have an indication that something
  was generating in the background. like a progress wheel": `FINISH_FIRST` is 0 since the fifth
  version (below), and `?bakefirst=0.3` or `0.4` turns a first level on for comparing.
- **The bake's other work no longer waits for the last site** (`between`): a finer grid of the mesh
  arriving while the sites are measured has its vertices measured and coloured between two sheets of
  rays (it waited up to two minutes on the impeller, the moving view main's rays meanwhile).
- **The operation that cut at a ray's end is looked for only where it is wanted** (`exBakeLate`, in
  the cast's `EX_BAKE` variant alone; the exact picture's program is not touched): the bake reads a
  ray's material left, and the operation only decides whether a cut into the part was intended. The
  look is a second walk of the tree as long as the first; a ray that ends more than the tolerance
  inside the part is kept as stopped and its look made by the next resumed draw. Every 5th site of
  the knob (7,948) and every 20th of the impeller (1,652) measured again the old way
  (`--complete --verify`): no site's scallop, uncut or least and most material left differs.
- **Batches paced by what the rays cost**: a short first cast (500 of work a ray; it was 4,000, a
  whole sheet's tiles in one batch of 0.3 to 0.6 s, the rays done in it waiting on the longest), then
  resumed batches of as many stopped rays and passes as the batch's time allows at what one has
  cost lately (it was one pass a frame: 140 rounds a sheet on the impeller). While the view rests
  with its picture whole and the mesh's workers have nothing out, a batch is about 100 ms and the
  page's own slices (the sites' making, the mesh's colouring) 20 ms: the page then draws about ten
  frames a second (third version: sixty, with a stall of 0.3 to 0.6 s at each sheet's cast). As soon
  as the view moves the batches are 30 ms again, the picture first.
- **The mesh's workers are all asked at once** for a grid's first answer (`exactmesh.js`, `level`),
  each making its scene meanwhile.

**Tried and dropped.**

- Rays started 0.1 mm above the part, not 0.5: no change (the work is at the ray's end).
- The lines' middles first (0.3 mm each way) and a line whole only where the short one does not
  settle it: provably the same numbers, but 98% of the knob's lines needed the whole line (a walk
  along the passes never ends short of the window), so more rays, not fewer.
- At a wall's foot (the part's nearest normal 60 degrees or more off the stock's) the exact finish
  pass measures no scallop and calls a pixel uncut at 0.1 mm left; the mesh doing the same changed
  0.2% of the part's pixels. Not kept.

**Time to the colours** (`--complete`; v3 and v4 one after the other, 02:52 UTC, load 7 to 12; the
impeller from separate runs at loads of 20 to 80, other work on the machine and its GPU: its pair
could not be run on a quiet machine, the plan itself passing the harness's 5 minutes twice):

| | third version | fourth |
| --- | --- | --- |
| knob, Material left: first / finest grid | 3.5, 3.0 s / 14.5, 12.6 s | 2.9, 2.8 s / 12.9, 14.2 s |
| knob, Surface finish: first colours / all sites | 29.2, 28.2 s / the same | 12.4, 12.8 s / 27.0, 37.1 s (with 60 ms batches at rest; 24.4 s with 100 ms, load 22) |
| impeller, Material left: first / finest grid | 15.7 s / 61.0 s | 11.0, 13.4 s / 62.2, 55.6 s |
| impeller, Surface finish: first colours / all sites | 162.9, 168.3 s / the same | 44 to 50 s (0.4 mm; 0.3 mm not timed there: 43% of the sites against 29%) / 158.7, 132 s |

- **The colours are there sooner; they are not complete sooner.** Surface finish's first colours
  come at under half the wait (the knob 12.5 s against 28.7 s). The time to all sites is the GPU's
  and is within the runs' spread of the third version's (the knob's GPU time 19 to 23 s of its
  27 to 37 s). Material left's first grid is 0.5 to 5 s sooner; its finest grid is the engine's meshing,
  unchanged.
- What would shorten the whole: fewer rays a site (the sites' lines share none: 10,000 rays a mm2
  where a field of one ray every 0.02 mm would be 2,500, at the cost of numbers no longer the
  CLI's to the last digit), a tighter tree for turning pieces in `exact.rs` (the exact picture's
  gain as well), the scene's tree handed to the mesh's workers instead of made again in each, and
  the bake kept across a replan for the sites no changed piece comes near. None is in this version.

**The grey at uncut borders: what it is.** On the impeller the exact finish picture is grey on 3.3%
of the part's pixels of this view where the mesh has a colour (2.4% in the third version's view).
Read pixel by pixel (`--patchwork --why`, `greyWhy`): of 1,256 such pixels, 1,194 (95%) have
0.1 to 0.3 mm left in the mesh and in the exact picture alike, so the stock's height is not in
question; 723 are coloured by sites that are measured and cut, 533 lie where no site round them is
measured (material left's colour). Lowering the share of uncut sites a vertex needs, or deciding by
the vertex's own height, turns grey-in-the-picture-alone into grey-in-the-mesh-alone one for one
(the sum 4.7 to 4.9% of the part under seven rules, `imp-q1.log`). **The two measure a different
thing there**: a rib of rest material in a blade's root fillet is a hill between two valleys to a
site, whose lines run 1 mm each way over the part and reach both flanks (cut, with a high scallop:
`surface_finish.rs` says the same), and uncut to the exact picture when one flank is hidden or
turned away in that view, its line ending there with nothing under 0.1 mm on that side. The
picture's answer changes with the view; the mesh's cannot. Finer sites would not change it. Not
tried for lack of a quiet machine: the 533 pixels no site speaks for called uncut where 0.1 mm or
more is left (`bare` in the border's options, off).

**Kept as they were**: the knob's knurl alike 0.842, 0.826 and 0.732 (third version: the same), with
`--res 0.5` 0.546, 0.544 and 0.474 (limit 0.4); the impeller's finish 73.6% the same colour as the
exact picture and 88.7% within one bin, from all sites (the third version's rule and code for it;
74.1% in that version's own view); the border's rule; the knob's moving picture against the exact
one (3 of 9,995 pixels over 0.02 mm apart, both versions). **The knob's orbit and settle, the two
versions one after the other on a machine at load 75 to 120** (03:30 UTC; one run each, so the
figures are the machine's as much as the code's): orbit p50 / p95 / worst 17.0 / 22.5 / 77 ms, again
16.9 / 22.4 / 28, with Surface finish 16.8 / 24.9 / 37 in the fourth; 25.6 / 34.2 / 106, 17.5 / 25.1 /
34 and 22.4 / 40.0 / 66 in the third; back to the exact picture 2.14 and 0.96 s against 1.98 and
0.86 s. **Not measured again**: the third version's quiet-machine figures (p95 17.5 ms; the settle
table), and anything of the orbit or the settle on the impeller, whose plan alone passed the
harness's five minutes under that load. Nothing in this version changes what is drawn while the view
moves or how the picture is cast at rest, but a batch of 100 ms put on just before the view moves
delays its first moving frame by that much (third version: up to 0.6 s).

### Fifth version (branch `eval/matleft-surface-bake-v5`, 2026-12-25): nothing until all of it is made, and a progress ring

Mar, of the fourth version's first colours: "id rather see nothing but have an indication that
something was generating in the background. like a progress wheel". Asked for in words, for this
evaluation build.

- **Nothing of the bake is drawn before all of it is made**, for both views. Material left: the
  stock's mesh is drawn in the bake's colours only once it has its last grid (`ExactMesh.done`) and
  every vertex of it is measured (`SurfaceBake.ready`); the coarser grids before it are still
  measured as they come (a third of a second each) but not drawn. Surface finish: no first level
  (`FINISH_FIRST` 0), the mesh coloured once, from all sites. Until then the view is main's: the
  exact picture at rest, its own moving frames. The exact picture is as before.
- **For comparing**, in the page's address: `?bakeearly=1` draws the mesh in Material left's colours
  from its first grid on (the third and fourth versions' way; `__marcam.surfaceBake = { early: true }`),
  `?bakefirst=0.3` (or `0.4`) colours the scallop from a first level of the sites.
- **The progress ring** (`bakeWheel`, machining.js; `#bakeRing`): the simulation's ring (`.sim-ring`:
  the same size, colours and fill), beside the colour bar of the view that is on (Material left's
  bar or the finish's legend), at its foot on the left. It is the bar's child placed outside it, so
  neither the bar nor anything else moves for it, and it goes with the bar (the view turned off, the
  playback). It fills with `SurfaceBake.progress(finish)`: the mesh's grids as the workers answer
  (a quarter, a quarter and a half for the three grids), and for the finish the sites' rays as well
  (four fifths of the whole); it turns, a quarter filled, while there is nothing to tell yet (the
  mesh not begun). It never goes back for one bake of one view, is shown only once the bake has
  taken 0.4 s, and is never shown for a bake already made (the view turned on again). Its percent is
  in its tooltip and `aria-label` (`role="progressbar"`). It is not a button: nothing is cancelled
  by it. Gone when all is made or the bake failed: told after each of the view's steps (gone in the
  frame the bake is made) and every quarter second while it is shown (the view is not drawn while
  the bake waits on the mesh's workers).
- A grid of the mesh that fails is now the end of the ladder (the grid before it is the last; none
  before it: `ExactMesh.failed`), where the build was left unfinished: the ring would have waited
  for ever.
- **The check**: `surface_bake.mjs --complete --assert` (the ring in the view while each bake is
  made, a percent told, never back, gone once made; the mesh in the bake's colours in no frame
  before; no first level), and the user-eye section "the surface bake" (the same on the knob, the
  bar not moved, the ring gone when Surface finish is turned off mid-bake and back when it is on
  again, and no ring for a bake already made).
- **Rebased** with the four versions before it on main 2010bb62 (v13.0.2: Material left's CPU hand-off
  keeps its workers busy). The one conflict, in `exact.js`, keeps both: the hand-off's rays stopped
  when the job is dropped, and the job dropped as well when the bake's mesh is what moves (`noReuse`).
- **Measured** (chug, RTX 5080, under the other threads' load): the knob's Material left made in 19 s,
  its finish in 22 s; the impeller's in 69 s and 112 s (view 1280 x 800 at twice the pixels). The ring
  was in the view from 0.4 s on, told its percent rising to 99 and was gone in the frame each bake was
  made; the mesh in the bake's colours in no frame before. The knob's bake was made in time in three
  runs of the user-eye section of five (the last two passed whole); in the other two the knob's Material left bake stood still on its last sheet of the
  finest grid's vertices (the ring at 99%, nothing failed): once for the whole 4-minute wait, once
  for 240 s before it was made. Explained below ("The stall"): both runs were frozen from outside.

#### The stall, and the bake that fails (fifth version, second round)

- **Reproduced in a loop**: `web/tests/surface_bake_loop.mjs` makes the knob's Material left bake again
  and again as the user-eye section does (the knob from the examples, the toggles clicked, Material left
  clicked 2.5 s after the plan looks at rest, while the exact picture and the stock's mesh are still
  being made; a fresh browser each load, the user-eye check's browser flags), with the bake's state
  every half second. On the fifth version as committed (c198c77c, served apart): 12 loads clean, then 6
  runs of the user-eye section clean, then 11 loads clean with the impeller's `surface_bake.mjs` on the
  GPU beside them. The 12th of those stalled exactly as reported (the ring at 98 to 99%, the bake's last
  task begun and not done, nothing failed, 676 s) and was made at once afterwards: its run had been
  frozen (`cpujob.sh` stops the whole job with SIGSTOP while another thread holds the test lock), the
  page with it, the test's own clock running on.
- **The cause**: the two user-eye runs that failed were frozen the same way. Their frame counts say so:
  1,547 and 1,358 frames in the 240 s waits (60 a second in every clean run: 1,206 in 20 s), that is
  about 25 s of the page running; each ran while, by the coordinator's status notes, another thread's gate held the test lock
  (B4's, about 17:52 to 18:05, the first taking 27 minutes in all for a 3-minute section; C1 v6's, from 19:58). Run 2: the bake was made the moment the run was let go, and the test, whose wait had
  run out while frozen, read it made just after failing it. Run 1: frozen about 13 minutes, the
  browser's GPU process gone when it was let go: the WebGL context lost (in its checks after: nothing
  coloured in the view, the exact picture never whole again, the Surface finish never begun, frames at
  60 a second drawing nothing). No lost worker message and no clash with v13.0.2's CPU hand-off: the
  bake's sheets of the mesh's vertices use no worker (one GPU batch of about 40 ms each), and every
  trace showed the bake stepped each frame until the freeze. Such runs are invalid (the CPU rule);
  `surface_bake_loop.mjs` and the user-eye trace now say the longest gap between two of their
  ticks, so that a frozen run shows itself (5 s or more: not counted by the loop).
- **What was wrong in the bake all the same**: a lost WebGL context left it waiting for ever (its step
  returned without failing it), the ring standing at its last percent. Now (bake.js):
  - the context lost: the bake failed ("the WebGL context was lost"), its ring gone;
  - **a watch**: a bake that makes nothing for a minute while it is wanted (no batch on the GPU, no
    sheet read, no task done, the stock's mesh not grown, and the exact picture, which goes first, not
    moved on either) is failed, whatever it waits on: its ring goes and the view is main's.
    `__marcam.surfaceBake = { stallMs }` for the tests;
  - a failed bake is no longer counted as busy (the view was drawn each frame for it).
  The view without the bake is main's: the exact picture at rest and its own moving frames.
- **The check of a failure**: `__marcam.surfaceBake = { failAt: "cast" | "timeout", failAfter, stallMs }`
  makes the bake fail (thrown, as a GPU error is) or stand still (its watch then fails it) `failAfter`
  ms after it began. The user-eye section does both on the knob (standing still with Material left,
  failing with the Surface finish): the ring seen, then gone with the bake failed, the stock not left
  plain, and the exact picture whole at rest and again after an orbit. `surface_bake_loop.mjs --fail
  cast|timeout|lost` the same in a loop (`lost`: the context lost by `forceContextLoss` 3 s in: the
  bake failed and its ring gone; the view itself is not drawn again without a reload). On the fifth
  version as it was, the ring stood after the context was lost.

#### Plain until the colours are there (fifth version, second round)

Mar, of the Surface finish while its bake is made (the flat dark-blue stock and "waiting for the sharp
view…"): see nothing until the colours are ready.

- While the bake of the view that is on is made (not failed), the stock is drawn **plain**, in the uncut
  stock's grey, lit as before, where nothing else has its colours: with the Surface finish, the exact
  picture until the finish's own picture of it is there (the quad's `uPlain`: the material-left colour the
  cast drew there, which stood in for the finish, replaced by the grey at the same lighting, the ratio of
  their luminances as the finish's own colours are lit); and main's mesh while the view moves (the stock's
  mesh's mode 3, not the operations' colours). The finish's picture at rest, once made, is shown as
  before (it is the finish's own colours), and the bake's mesh once the bake is made.
- The legend's "waiting for the sharp view…" line is not shown meanwhile: the ring beside it says it.
- Material left has no stand-in colour at rest (its exact picture is its own colours from the first
  frame); only main's mesh while the view moves is plain until its bake is made.
- Nothing else changes: the ring, the bar, the legend, the views once made. With the bake off
  (`__marcam.surfaceBake = false`) or failed, the view is main's (the stand-in colours and the line).
- **Measured after** (chug, RTX 5080, the fixed build on :8027): `surface_bake_loop.mjs` 20 loads of 20
  clean in a row (the knob's Material left made in 21 to 31 s, no page frozen); `--fail lost` (2), `--fail
  timeout` (2) and `--fail cast --finish` (2): each bake failed, its ring gone, and but for `lost` the exact
  picture whole at rest and after an orbit (on the fifth version as it was, `--fail lost` left the ring
  standing and the bake not failed). `surface_bake.mjs --complete --assert`: the knob's Material left made
  in 21 s, its finish in 29 s; the impeller's (1280 x 800 at twice the pixels) in 75 s and 124 s; `--knurl
  --assert` on the knob passed; the user-eye section twice, all passed (the finish plain before its
  picture: no coloured pixel of the view). The impeller's Surface finish 0.7 s into its bake: the stock
  plain and the ring (the finish's exact picture there from about 6 s on, in its own colours, while the
  bake goes on to 124 s).
