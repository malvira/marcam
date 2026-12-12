(44p Z1 check 02a: G38.3 in free air, sideways. Does the firmware read G38 words as a target or as a distance.)
(Before: the 3D probe in, its length measured, spindle OFF. Jog it to a spot with at least 15 mm free on +X and below.)
(This spot becomes G55 X-5 Y0. G55 Z is not touched, so the tool length reference is not touched.)
G21 G90 G94
G55
G10 L20 P2 X-5.000 Y0.000
G4 P2
(G38.3 X5: as a DISTANCE it moves 5 mm and stops at G55 X0. As a TARGET it moves 10 mm to G55 X5.)
(No touch expected and no alarm. Read the DRO and the PRB line: PRB is in machine coordinates.)
G38.3 X5.000 F100
G4 P5
(back 5 mm, relative)
G91
G0 X-5.000
G90
M5
M30
