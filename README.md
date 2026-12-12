# Z1 machine checks (media branch)

G-code and notes for running survey items 26a (G18 arcs at one A) and 44p (probing the work
zero) on a Makera Z1, in air: nothing is cut. Not code: nothing here is merged anywhere.

- `CHECKLIST.md`: what to run, in order, what to watch, when to stop, what to report.
- `findings.md`: what the firmware source says, and the bugs found on the two branches.
- `26a/`, `44p/`: the programs; `gen/` the branch's own output they come from; `proj/` the
  44p project (copy the STL from the branch's `tests/fixtures/...`); `tools/` the script that writes
  the programs and checks them (`python -I tools/kit26a.py` from the folder); `check_report.md`
  its last output.
