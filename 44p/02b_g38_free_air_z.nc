(44p Z1 check 02b: run only if 02a moved 5 mm. Free air descents: G38.3 then G38.2, no touch.)
(Before: the 3D probe in, spindle OFF, jogged to a spot with at least 15 mm free below it.)
G21 G94
(G38.3 Z-5: down 5 mm, no touch, NO alarm expected, a PRB line ending :0)
G38.3 Z-5.000 F100
G4 P3
G91
G0 Z5.000
G90
G4 P3
(G38.2 Z-5: down 5 mm, no touch: ALARM Probe fail expected here, the program halts. Clear the alarm after.)
G38.2 Z-5.000 F100
(if you read this line run, G38.2 did NOT alarm: report it)
G91
G0 Z5.000
G90
M5
M30
