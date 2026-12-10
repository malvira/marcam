( marcam firmware timing test t1_a_only_r20: A alone, 5 turns, G94 F1800 )
( spindle off, nothing cut: run with no stock mounted, the tool well clear )
( Z0 on the A axis, Y0 over it: the tip runs 20 mm from the axis )
G21 G90 G94 G17
M5
G0 Z45
G0 Y0
G0 X0 A0
G0 Z20
G4 P1
G1 A1800 F1800
G4 P1
G94
G0 Z45
G0 A0
G0 X0
M30
