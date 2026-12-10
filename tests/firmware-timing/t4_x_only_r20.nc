( marcam firmware timing test t4_x_only_r20: X 120 alone, G94 F600 (the acceleration's share) )
( spindle off, nothing cut: run with no stock mounted, the tool well clear )
( Z0 on the A axis, Y0 over it: the tip runs 20 mm from the axis )
G21 G90 G94 G17
M5
G0 Z45
G0 Y0
G0 X0 A0
G0 Z20
G4 P1
G1 X120 F600
G4 P1
G94
G0 Z45
G0 A0
G0 X0
M30
