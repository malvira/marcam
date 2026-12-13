# UI overhaul merged: v6.3.0 (2026-12-13)

feature/ui-overhaul (head 0c60281) rebased onto main (v6.2.6, then v6.2.7 inside the lock hold), main = 3e90bd00, tagged v6.3.0, live on :8000.

Conflicts resolved: CHANGELOG (both sides), web/app.js colours import (main's `overcut` + segmented controls), web/tree.js number fields (main's pair defaults + scrub fields), web/style.css (main's material-left over-swatch on the new colour variables), docs/architecture.md (main's shading.js + stockgizmo.js).

| Check | Result |
| --- | --- |
| `sh scripts/check.sh --fast` | FAST CHECKS PASSED in 567 s (a first try failed once in the stall watch's grandchild-kill check, unrelated; it passed 4/4 alone and in the second gate) |
| usereye "scrub fields", "view modes", "stock live", branch, --light and --dark | all passed (6 runs) |
| the same on :8000, --light and --dark | all passed (6 runs) |

Screenshots: the core path on :8000 after the deploy (the sections themselves assert without screenshots), light and dark.
