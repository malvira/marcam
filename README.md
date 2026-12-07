# media-marcam-skill

Evidence for the `docs/marcam-skill` branch (skills/marcam/SKILL.md), run 2026-12-07 on the PC:

- `nc-files.txt`: the .nc files the three trial parts made (`rot` handle, `vise` plate, `sc`
  SolidCraft bushing) and `tight`, the plate with the draft's block numbers (cuts into the jaws).
- `logs/`: `marcam run`, `simulate` and `left3d` output per part; the web checks
  (`check.mjs`, against :8000, read-only, under the PC test lock): pass 1 badges and results,
  pass 2 with the jaw test, pass 3 with the stock simulated.
- `screenshots/web-pass3`: each bundle in the web app, each program's tab, stock simulated.
- `screenshots/web-jaw-test`: the draft's 64 x 44 x 12 block: "contour (#5) cuts into the vise jaws".
- `sim/`: the CLI's per-program previews and simulated-stock images.
