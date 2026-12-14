# A .scad with Windows line ends

`UltraLightGridfinityBins.scad`: "Parametric Gridfinity Ultra Light Bins" by HuMa_Meng
(https://makerworld.com/en/@huma_meng), CC BY-NC-SA 4.0 (its header, kept as it is). Mar's file,
with its CRLF line ends (`.gitattributes` keeps them): the WebAssembly OpenSCAD listed its
Customizer variables wrong (captions and groups off by a line or more, 14 of its 22 variables;
Mar, 2026-12-14). `web/tests/scad.test.mjs` and `scad_eye.mjs`'s "a CRLF .scad" check it and an
LF copy give the same list, the one the desktop OpenSCAD gives.
