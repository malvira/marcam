(26a Z1 check 01: which way a G18 arc turns. In air. Spindle stays OFF. Nothing is cut.)
(Zero: X0 front face of the bar, Y0 and Z0 on the rotation axis. A stays at 0.)
(Any bar up to 25 mm across, at least 45 mm out of the chuck.)
(Right: both arcs rise to Z40. Wrong firmware sense: they dip to Z20, still 7.5 mm over the bar.)
G21 G90 G94
G54
G17
T1 M6 (tool change + tool length measurement)
G0 Z30.000
G0 X-28.000 Y0.000 A0.000
(MARKER 1: one short hop up 3 mm and back, then a 2 s pause)
G1 Z33.000 F300
G1 Z30.000 F300
G4 P2
(TEST 1: G18 G3 left to right. Must RISE to Z40 over X-18 and come back down to Z30 at X-8)
G18 G3 X-8.000 Z30.000 I10.000 K0.000 F300
G4 P2
(MARKER 2: two short hops, then a 2 s pause)
G1 Z33.000 F300
G1 Z30.000 F300
G1 Z33.000 F300
G1 Z30.000 F300
G4 P2
(TEST 2: G2 right to left, still in G18. Must RISE to Z40 again and come back to Z30 at X-28)
G2 X-28.000 Z30.000 I-10.000 K0.000 F300
G4 P2
(TEST 3: back to G17. A half circle flat in X Y at Z30: the tool goes toward the back by 10 mm)
(round the left side, Z must NOT move. Then straight back to Y0 and a short straight X move)
G17
G1 X-18.000 F300
G2 X-18.000 Y10.000 I0.000 J5.000 F300
G1 Y0.000 F300
G1 X-8.000 F300
G4 P2
M5
G0 Z30.000
M30
