# Independent check (tools/kit26a.py)

RS274 G18 reading (Z-X plane, G3 = counter-clockwise seen from +Y). Deviation: largest X-Z distance, at the same A, from a point on the arc program to the straight-move program's path. 'If reversed': the same, reading G2 as G3 and G3 as G2.

02 Z shift: +21.000 mm.

| file | lines | arcs | issues | lowest Z (any move) | lowest Z if arcs reversed | bar top | deviation vs lines | deviation if reversed |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 01_g18_sense_air.nc | 37 | 3 | 0 | 30.000 (line 9) | 20.000 | 12.5 | - | - |
| 02_arcfit_air.nc | 1818 | 240 | 0 | 27.000 (line 15) | 15.823 | 10.5 | 0.0043 mm | 15.14 mm |
| 02_lines_air.nc | 5537 | 0 | 0 | 27.000 (line 15) | 27.000 | 10.5 | - | - |
| 03a_rough_cut.nc | 2200 | 0 | 0 | 6.300 (line 1991) | 6.300 | 10.5 | - | - |
| 03b_arcfit_cut.nc | 945 | 124 | 0 | 6.000 (line 12) | -5.177 | 10.5 | 0.0043 mm | 15.14 mm |
| 03c_lines_cut.nc | 2868 | 0 | 0 | 6.000 (line 12) | 6.000 | 10.5 | - | - |

01 as read (RS274):
- line 16: G18 G3 radius 10.0, sweep +180 deg, Z from 30.00 to 40.00, Y from 0.00 to 0.00
- line 25: G18 G2 radius 10.0, sweep -180 deg, Z from 30.00 to 40.00, Y from 0.00 to 0.00
- line 31: G17 G2 radius 5.0, sweep -180 deg, Z from 30.00 to 30.00, Y from 0.00 to 10.00

01 if the firmware turned G18 arcs the wrong way:
- line 16: Z from 20.00 to 30.00
- line 25: Z from 20.00 to 30.00
- line 31: Z from 30.00 to 30.00

RESULT: all checks pass
