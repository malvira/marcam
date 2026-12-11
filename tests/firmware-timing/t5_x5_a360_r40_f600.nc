( marcam firmware timing test t5_x5_a360_r40_f600: X 5 with one turn of A, G94 F600 (the turn the longer move) )
( spindle off, nothing cut: run with no stock mounted, the tool well clear )
( Z0 on the A axis, Y0 over it: the tip runs 40 mm from the axis )
G21 G90 G94 G17
M5
G0 Z45
G0 Y0
G0 X0 A0
G0 Z40
G4 P1
G1 X5 A360 F600
G4 P1
G94
G0 Z45
G0 A0
G0 X0
M30
