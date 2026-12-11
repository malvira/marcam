( marcam firmware timing test t5_x5_a360_r20_f300: X 5 with one turn of A, G94 F300 (the turn the longer move) )
( spindle off, nothing cut: run with no stock mounted, the tool well clear )
( Z0 on the A axis, Y0 over it: the tip runs 20 mm from the axis )
G21 G90 G94 G17
M5
G0 Z45
G0 Y0
G0 X0 A0
G0 Z20
G4 P1
G1 X5 A360 F300
G4 P1
G94
G0 Z45
G0 A0
G0 X0
M30
