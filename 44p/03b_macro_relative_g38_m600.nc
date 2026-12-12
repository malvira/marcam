(44p Z1 check 03b: the macro with its G38 words as DISTANCES, hand-corrected for the Carvera firmware)
(Before: block turned over in the vise, at least 6 mm of it above the jaws. The 3D probe in, its length measured.)
G21 G90 G94
G17
G55
(--- probing the work zero: MACHINE CHECK NEEDED, written by marcam and not yet run on a machine: step through it with a hand on the stop ---)
(the probe's tool length offset must be the active one [measured as a tool]: Z 0 is set from its tip, the tools after it are measured against the same reference)
(fit the probe, jog its tip to 5 mm above the block's low X, low Y corner, no higher [it becomes X0.000 Y0.000 Z5.000; the Z touch searches 10 mm down from there and every G38.2 that touches nothing alarms], then cycle start)
M600
G90
G10 L20 P2 X0.000 Y0.000 Z5.000
G0 X5.000 Y5.000
G38.2 Z-10.000 F100  (marcam wrote Z-5.000 F100)
(STOP before the offset is written: note the last PRB line and the DRO, then resume)
M600
G10 L20 P2 Z0.000
G0 Z5.000
G0 X-5.000 Y5.000
G38.3 Z-8.000 F100  (marcam wrote Z-3.000 F100)
(check: the probe went down to Z-3.000 without touching; if it stopped short, something is under it: stop the program here)
M600
G38.2 X8.000 F100  (marcam wrote X3.000 F100)
(STOP before the offset is written: note the last PRB line and the DRO, then resume)
M600
G10 L20 P2 X-0.985
G1 X-5.000 F100
G0 Z5.000
G0 X5.000 Y-5.000
G38.3 Z-8.000 F100  (marcam wrote Z-3.000 F100)
(check: the probe went down to Z-3.000 without touching; if it stopped short, something is under it: stop the program here)
M600
G38.2 Y8.000 F100  (marcam wrote Y3.000 F100)
(STOP before the offset is written: note the last PRB line and the DRO, then resume)
M600
G10 L20 P2 Y-0.985
G1 Y-5.000 F100
G0 Z5.000
(probing done. Now a slow move to 1 mm over the new corner G55 X0 Y0: the ball should sit just over the corner)
G0 Z5.000
G0 X0.000 Y0.000
G1 Z1.000 F100
(STOP: look at the ball over the corner, photo, then resume)
M600
G0 Z10.000
M5
M30
