# Keep every op inside picked surfaces: before and after (2026-12-18)

Shipped as v9.11.2 (flowline), v9.11.3 (rotary wall), v9.11.4 (rotary parallel).

`*_before.png` / `*_after.png`: `marcam run` toolpath plots (R and A against X) of each fixture in
`tests/fixtures/picks_strict/`, from a build before the fixes and from v9.11.4.
`app_8000_*.png`: the usereye sections on :8000 after each deploy.

| Fixture | Before (off-pick poses, reach) | After |
| --- | --- | --- |
| impeller_hub (flowline, hub picked) | 101 of 6916, 3.0 mm; feeds to X -9.9999 | 0; feeds stop at X -9.98 |
| impeller_wall_hub (rotary wall upright, hub picked) | 1640 of 9039 (all on the blade walls), 3.05 mm | 0: nothing cut, warning |
| sculpt_parallel (rotary parallel, band picked) | 16 of 9190, 2.65 mm; 414 feeds at X -10 | 0; 64 at X -10, 157 held just short |

Gouge into unpicked faces: 0 everywhere (`marcam check-picks`).
