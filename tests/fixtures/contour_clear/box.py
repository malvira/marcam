"""The part of contour_clear.marcam: a plain box, 40 x 25 x 8 mm, in a larger block (Clear width and
Clear the rest of a 2D contour). Writes box.stl beside this file."""

import struct
from pathlib import Path

LO, HI = (20.0, 17.5, -8.0), (60.0, 42.5, 0.0)


def corner(i):
    return tuple(HI[k] if i >> k & 1 else LO[k] for k in range(3))


QUADS = [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)]
tris = [t for a, b, c, d in QUADS for t in ((a, b, c), (a, c, d))]
out = bytearray(b"box".ljust(80, b"\0") + struct.pack("<I", len(tris)))
for t in tris:
    out += struct.pack("<3f", 0, 0, 0)
    for i in t:
        out += struct.pack("<3f", *corner(i))
    out += b"\0\0"
(Path(__file__).parent / "box.stl").write_bytes(out)
