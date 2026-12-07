# repro: CLI simulate counts bar in front of X0 (a shank "collision" run calls clear)

The bushing example with the finish run past the bar's front (`x_range = [-24.0, 1.0]`) and
`min_radius = 6.0` (the committed example uses 6.6). Bar: radius 12.5, length 60, front at X0
(`marcam work-zero` says bar front X0, bar back X-60). Tool T2 ball-metal-2x6 (flute 6, shank
3.175 after a 3.5 mm taper), so at r 6.0 its shank starts below r 12.5.

    marcam-step run bushing_front.marcam.toml --out nc        # exit 0
      nc\bushing_1_rough_finish.nc: 16821 lines, 0 issue(s)
        holder/shank check: clear
    marcam-step simulate bushing_front.marcam.toml --out sim  # exit 1
      bushing_1_rough_finish: ...
        HOLDER/SHANK COLLISION: 90 move(s), deepest 0.477 mm (first at move 4706)

Move 4706 of program 1's toolpath (`marcam-step toolpath`): cut at x 0.999, r 6.03, a 0, the
ball past the bar's front. The simulated stock image shows bar at r 12.5 beyond X0 (right of the
part's front). Likely cause (not confirmed): the radial map is filled at the bar's radius over
the whole grid (`RadialMap::of_stock` -> `filled`), the grid reaching x > 0, not only
X -length..0. Engine: docs/marcam-skill 695a9aa (origin/main 66ee56b + docs only).
For contrast, the handle with min_radius 0 and x_range to 1.0 makes `run` itself flag a 4.2 mm
collision: that one is real (the shank on the part); this one is not.
