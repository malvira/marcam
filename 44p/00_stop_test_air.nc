(44p Z1 check 00: do M0 and M600 stop a program on the Z1. In air, spindle OFF, no probing.)
(Before: jog the tool or probe to a spot at least 20 mm above anything. All moves are relative.)
G21 G94
G91
(MARKER 1: one hop up 3 mm and back down)
G1 Z3.000 F300
G1 Z-3.000 F300
(STOP A: M0 next. If the machine waits here, M0 works: press cycle start or resume)
M0
(MARKER 2: two hops)
G1 Z3.000 F300
G1 Z-3.000 F300
G1 Z3.000 F300
G1 Z-3.000 F300
(STOP B: M600 next. If the machine waits here, M600 works: do not jog, press resume)
M600
(MARKER 3: three hops, then the end)
G1 Z3.000 F300
G1 Z-3.000 F300
G1 Z3.000 F300
G1 Z-3.000 F300
G1 Z3.000 F300
G1 Z-3.000 F300
G90
M5
M30
