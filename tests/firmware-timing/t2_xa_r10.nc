( marcam firmware timing test t2_xa_r10: X 60 with half a turn of A, G94 F600 )
( spindle off, nothing cut: run with no stock mounted, the tool well clear )
( Z0 on the A axis, Y0 over it: the tip runs 10 mm from the axis )
G21 G90 G94 G17
M5
G0 Z45
G0 Y0
G0 X0 A0
G0 Z10
G4 P1
G1 X60 A180 F600
G4 P1
G94
G0 Z45
G0 A0
G0 X0
M30
