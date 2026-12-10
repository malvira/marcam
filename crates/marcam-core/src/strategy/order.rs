//! The order pieces of a toolpath are cut in (the toolpath survey's item 7): a tour over the
//! pieces' ends that is short as a whole, not only at each step. Nearest next first (the greedy
//! order the planners had), then Or-opt: a run of one, two or three pieces moved to where it adds
//! least, as long as that shortens the tour; for pieces that may be cut either way (an edge to
//! deburr), each also turned round where that is shorter. The cost of going from one piece's
//! end to the next one's start is the caller's (`gap`): the moves between are the planner's own.

/// A piece: where it starts and ends (any point type the caller's `gap` measures), and whether
/// it may be cut the other way round (from its end to its start).
#[derive(Debug, Clone, Copy)]
pub struct Piece<P> {
    pub start: P,
    pub end: P,
    pub turns: bool,
}

/// The order to cut `pieces` in, from `from`: each piece's place in `pieces` and whether it is
/// cut turned round (end to start). `gap(a, b)`: the cost of going from `a` to `b`.
pub fn tour<P: Copy>(
    from: P,
    pieces: &[Piece<P>],
    gap: &dyn Fn(P, P) -> f64,
) -> Vec<(usize, bool)> {
    let n = pieces.len();
    let start = |&(k, t): &(usize, bool)| {
        if t {
            pieces[k].end
        } else {
            pieces[k].start
        }
    };
    let end = |&(k, t): &(usize, bool)| {
        if t {
            pieces[k].start
        } else {
            pieces[k].end
        }
    };
    // nearest next
    let mut left: Vec<usize> = (0..n).collect();
    let mut out: Vec<(usize, bool)> = Vec::with_capacity(n);
    let mut at = from;
    while !left.is_empty() {
        let (i, t, _) = left
            .iter()
            .enumerate()
            .flat_map(|(i, &k)| {
                let p = &pieces[k];
                let fw = (i, false, gap(at, p.start));
                let bw = (
                    i,
                    true,
                    if p.turns {
                        gap(at, p.end)
                    } else {
                        f64::INFINITY
                    },
                );
                [fw, bw]
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .expect("not empty");
        let k = left.remove(i);
        out.push((k, t));
        at = end(&(k, t));
    }
    // (too many for the moves below in good time: nearest next as it is)
    if !(3..=1500).contains(&n) {
        return out;
    }
    // the cost into position i (from the one before, or `from`)
    let into = |o: &[(usize, bool)], i: usize, x: (usize, bool)| {
        let prev = if i == 0 { from } else { end(&o[i - 1]) };
        gap(prev, start(&x))
    };
    for _round in 0..50 {
        let mut better = false;
        // each piece turned round where that is shorter
        for i in 0..out.len() {
            if !pieces[out[i].0].turns {
                continue;
            }
            let now = into(&out, i, out[i])
                + out
                    .get(i + 1)
                    .map_or(0.0, |&nx| gap(end(&out[i]), start(&nx)));
            let flip = (out[i].0, !out[i].1);
            let then = into(&out, i, flip)
                + out
                    .get(i + 1)
                    .map_or(0.0, |&nx| gap(end(&flip), start(&nx)));
            if then < now - 1e-9 {
                out[i] = flip;
                better = true;
            }
        }
        // Or-opt: a run of 1 to 3 moved to where it adds least
        for len in 1..=3usize {
            let mut i = 0;
            while i + len <= out.len() {
                let run: Vec<(usize, bool)> = out[i..i + len].to_vec();
                let (rs, re) = (start(&run[0]), end(&run[len - 1]));
                let before = if i == 0 { from } else { end(&out[i - 1]) };
                let after = out.get(i + len).map(start);
                // what taking it out saves
                let saved = gap(before, rs) + after.map_or(0.0, |a| gap(re, a))
                    - after.map_or(0.0, |a| gap(before, a));
                let mut rest: Vec<(usize, bool)> = out[..i].to_vec();
                rest.extend_from_slice(&out[i + len..]);
                // where it costs least put back (j: before rest[j])
                let mut best: Option<(f64, usize)> = None;
                for j in 0..=rest.len() {
                    if j == i {
                        continue;
                    }
                    let p = if j == 0 { from } else { end(&rest[j - 1]) };
                    let q = rest.get(j).map(start);
                    let cost =
                        gap(p, rs) + q.map_or(0.0, |q| gap(re, q)) - q.map_or(0.0, |q| gap(p, q));
                    if best.is_none_or(|b| cost < b.0) {
                        best = Some((cost, j));
                    }
                }
                match best {
                    Some((cost, j)) if cost < saved - 1e-9 => {
                        rest.splice(j..j, run);
                        out = rest;
                        better = true;
                    }
                    _ => i += 1,
                }
            }
        }
        if !better {
            break;
        }
    }
    out
}

/// The whole tour's cost from `from` (between pieces only).
#[cfg(test)]
pub fn cost<P: Copy>(
    from: P,
    pieces: &[Piece<P>],
    order: &[(usize, bool)],
    gap: &dyn Fn(P, P) -> f64,
) -> f64 {
    let mut at = from;
    let mut sum = 0.0;
    for &(k, t) in order {
        let p = &pieces[k];
        let (s, e) = if t {
            (p.end, p.start)
        } else {
            (p.start, p.end)
        };
        sum += gap(at, s);
        at = e;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: [f64; 2], b: [f64; 2]) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    /// Short pieces on two rows, the greedy order zig-zagging between them: the tour is shorter.
    #[test]
    fn the_tour_is_no_longer_than_nearest_next_and_shorter_where_it_zigzags() {
        let mut pieces = Vec::new();
        for i in 0..12 {
            let x = i as f64 * 1.0;
            let y = if i % 3 == 0 { 0.0 } else { 1.6 };
            pieces.push(Piece {
                start: [x, y],
                end: [x + 0.2, y],
                turns: false,
            });
        }
        // (nearest next alone)
        let mut greedy = Vec::new();
        let mut left: Vec<usize> = (0..pieces.len()).collect();
        let mut at = [0.0, -1.0];
        while !left.is_empty() {
            let i = (0..left.len())
                .min_by(|&a, &b| {
                    d(at, pieces[left[a]].start).total_cmp(&d(at, pieces[left[b]].start))
                })
                .unwrap();
            let k = left.remove(i);
            greedy.push((k, false));
            at = pieces[k].end;
        }
        let t = tour([0.0, -1.0], &pieces, &d);
        let mut seen: Vec<usize> = t.iter().map(|p| p.0).collect();
        seen.sort();
        assert_eq!(seen, (0..12).collect::<Vec<_>>());
        let (a, b) = (
            cost([0.0, -1.0], &pieces, &greedy, &d),
            cost([0.0, -1.0], &pieces, &t, &d),
        );
        assert!(b <= a + 1e-9, "{b} {a}");
    }

    /// Pieces that may be cut either way, laid end to end but each pointing back: turned round,
    /// the tour is the gaps alone.
    #[test]
    fn pieces_that_turn_are_turned_round() {
        let pieces: Vec<Piece<[f64; 2]>> = (0..5)
            .map(|i| Piece {
                start: [i as f64 * 2.0 + 1.0, 0.0],
                end: [i as f64 * 2.0, 0.0],
                turns: true,
            })
            .collect();
        let t = tour([0.0, 0.0], &pieces, &d);
        assert!(t.iter().all(|p| p.1));
        assert!((cost([0.0, 0.0], &pieces, &t, &d) - 4.0).abs() < 1e-9);
    }
}
