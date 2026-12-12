# Survey results: every item

One folder per survey item on this branch, each with `results.md` (commentary, metrics table, caveats), `metrics.json`, plots and, where the app shows the feature, real-app shots in `app/`. Built from a clean `git archive` of each branch's commit; app shots from each branch's own server under the PC lock.

| item | what | app shots |
| --- | --- | --- |
| [2](2/results.md) | rotary finishing, picked faces by contact (`on_faces_by = "contact"`) | yes |
| [3](3/results.md) | smooth lean along whole passes (`lean: smooth`) | yes |
| [3-45](3-45/results.md) | smooth lean and descents fed by the stock, on the blades' walls | yes |
| [4](4/results.md) | a Y for each stretch of X on rotary flowline's blade sides (`side_y: per_x`) | no |
| [5](5/results.md) | flowline passes laid on the picked faces (`passes: morph | geodesic`) | yes |
| [7](7/results.md) | pieces cut in a short tour (`order: tour`) | yes |
| [8](8/results.md) | the fillet pencil pass as a rolling ball (`fillet_find: rolling_ball`) | yes |
| [9](9/results.md) | rotary deburr along the edge's bisector (`tool_axis: bisector`) | yes |
| [10](10/results.md) | the gouge check between turned poses (`pose_check: between`) | no |
| [11](11/results.md) | material left face by face, and the auto rest picks | no |
| [12](12/results.md) | firmware timing programs (how the Z1 reads F when A moves) | no |
| [13](13/results.md) | the planner queue in the time estimate (`--lookahead`, `lookahead_blocks`) | no |
| [14](14/results.md) | the A axis's top rate in the post (`post.max_a_rate`) | no |
| [15](15/results.md) | feed from engagement (`mrr_cap`) | yes |
| [16](16/results.md) | short links in 3D roughing (`short_links`) | yes |
| [17](17/results.md) | rotary pocket seam on the part (`seam = "part"`), at 2309201 (2 mm and 5 mm ribs) | yes |
| [18](18/results.md) | adaptive clearing with trochoidal slots (`slots = "trochoidal"`) | yes |
| [19](19/results.md) | cylindrical CL map (measured, parked) | no |
| [20](20/results.md) | one drop-cutter index for all angles (measurement only) | no |
| [21](21/results.md) | steep/shallow split (raster up to a slope, waterline from it) | yes |
| [22](22/results.md) | material left by point-vector clipping (`marcam left3d --vectors`) | no |
| [23](23/results.md) | 3D stock for rest machining after 3+1 (already done, parked) | no |
| [24](24/results.md) | holder check by tool profile (measured, parked) | no |
| [25](25/results.md) | blade symmetry (plan one sector, replay it) | no |
| [26](26/results.md) | arcs at one A in rotary finishing (`arc_fit`) | yes |
| [26c](26c/results.md) | a contour's corners as arcs (`corners = "round"`) | yes |
| [26f](26f/results.md) | flank cutting of ruled walls (rotary wall, advanced "Flank cut") | queued |
| [26s](26s/results.md) | rest levels in adaptive 3D roughing (`rest_step`) | yes |
| [26t](26t/results.md) | choosing the roughing tools, the tool-sequence wizard | yes |
| [27](27/results.md) | links that stay down (`link: stay_down`, 3-axis vise) | yes |
| [28](28/results.md) | contour walls (ramps, passes, finishing pass, ramped tabs, open paths) | yes |
| [29](29/results.md) | flat areas in 3D roughing and waterline (`flat_levels`, `flat_finish`) | yes |
| [30](30/results.md) | waterline levels from a scallop | yes |
| [31](31/results.md) | workholding check and automatic tabs | yes |
| [32](32/results.md) | V-carve in offset loops, and male inlay plugs | yes |
| [33](33/results.md) | corner rest finishing | yes |
| [34](34/results.md) | hole order and chip breaking | yes |
| [35](35/results.md) | stock and setup suggestions (`marcam suggest`) | no |
| [36](36/results.md) | the flip wizard | yes |
| [37](37/results.md) | spiral, radial and morphed-spiral finishing | yes |
| [38](38/results.md) | automatic raster angle | yes |
| [39](39/results.md) | micro-tool feed guard (`edge_radius`, `runout`) | yes |
| [40](40/results.md) | roughness readout and Ra target (`ra`) | yes |
| [41](41/results.md) | bull-nose cutters (`corner_radius`) | yes |
| [42](42/results.md) | 3D chamfer on a vise (`edges = "part"`) | yes |
| [43](43/results.md) | 2D rest machining (`rest_tool`) | yes |
| [44c](44c/results.md) | a job's tools fitted into the Carvera's 6-slot changer (`changer_slots`) | yes |
| [44e](44e/results.md) | engraving projected onto the part (`project = true`) | yes |
| [44f](44f/results.md) | text in a TrueType font (`marcam text-paths`) | yes |
| [44m](44m/results.md) | more mesh features for picking (`features = "more"`) | yes |
| [44p](44p/results.md) | probing the work zero for a part's second side (`post.probe`) | yes |
| [44s](44s/results.md) | machining features (STEP-NC-style feature layer) | none needed (engine and CLI only) |
| [44t](44t/results.md) | thin walls, a contour's regions a level at a time (`order = "level"`) | yes |
| [45](45/results.md) | descents fed by the stock (`descents = "stock"`), v2 | yes |
| [47](47/results.md) | coastline links in 3D parallel finishing (`links = "coast"`) | yes |
| [48](48/results.md) | slot feed on full-width passes, contour ramps (`slot_feed`, `ramp`) | yes |
| [49](49/results.md) | dogbones and T-bones in sharp inside corners (`corner_relief`) | yes |
| [50](50/results.md) | a G-code operation (verbatim lines between operations) | yes |
| [51](51/results.md) | rotary pocket, a pass along every wall (`walls = "pass"`) | yes |
