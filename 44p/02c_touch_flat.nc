(44p Z1 check 02c: one deliberate touch on a flat, twice, slowly. Run only after 02a and 02b.)
(Before: the 3D probe in, spindle OFF, jogged to about 3 mm above the middle of the block's top.)
G21 G94
(touch 1: searches up to 6 mm down at 60 mm per minute. Expect a stop on the top and a PRB line ending :1)
G38.2 Z-6.000 F60
G4 P2
G91
G0 Z3.000
G90
G4 P2
(touch 2: the same, slower, for repeatability. The two PRB Z values should agree within 0.01 mm)
G38.2 Z-6.000 F30
G4 P2
G91
G0 Z3.000
G90
M5
M30
