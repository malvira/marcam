(44p Z1 check 01: dry run of the probing macro. Nothing is probed, no offset is written.)
(Before: probe or tool in the spindle, spindle OFF. Jog the tip to 25 mm above the block's low X low Y corner.)
(Every move is relative to that spot: the same path as the macro, 20 mm higher. Hand on the stop.)
G21 G94
(--- probing the work zero: MACHINE CHECK NEEDED, written by marcam and not yet run on a machine: step through it with a hand on the stop ---)
(the probe's tool length offset must be the active one [measured as a tool]: Z 0 is set from its tip, the tools after it are measured against the same reference)
(fit the probe, jog its tip to 5 mm above the block's low X, low Y corner, no higher [it becomes X0.000 Y0.000 Z5.000; the Z touch searches 10 mm down from there and every G38.2 that touches nothing alarms], then cycle start)
M600
(dry run: here the macro writes G10 L20 P2 X0.000 Y0.000 Z5.000, left out)
G91 G0 X5.000 Y5.000
(dry run: the macro's G38.2 Z-5.000 F100 as a plain move)
G91 G1 Z-10.000 F100
(dry run: here the macro writes G10 L20 P2 Z0.000, left out)
G91 G0 Z10.000
G91 G0 X-10.000 Y0.000
(dry run: the macro's G38.3 Z-3.000 F100 as a plain move)
G91 G1 Z-8.000 F100
(check: the probe went down to Z-3.000 without touching; if it stopped short, something is under it: stop the program here)
M600
(dry run: the macro's G38.2 X3.000 F100 as a plain move)
G91 G1 X8.000 F100
(dry run: here the macro writes G10 L20 P2 X-0.985, left out)
G91 G1 X-8.000 F100
G91 G0 Z8.000
G91 G0 X10.000 Y-10.000
(dry run: the macro's G38.3 Z-3.000 F100 as a plain move)
G91 G1 Z-8.000 F100
(check: the probe went down to Z-3.000 without touching; if it stopped short, something is under it: stop the program here)
M600
(dry run: the macro's G38.2 Y3.000 F100 as a plain move)
G91 G1 Y8.000 F100
(dry run: here the macro writes G10 L20 P2 Y-0.985, left out)
G91 G1 Y-8.000 F100
G91 G0 Z8.000
(take the probe out, then cycle start)
M600
(back to the jogged spot)
G91 G0 X-5.000 Y5.000
G90
M5
M30
