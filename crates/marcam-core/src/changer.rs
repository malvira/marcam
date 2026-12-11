//! (survey item 44) A program's tools fitted into a tool changer of `slots` slots: which slot
//! each tool change takes, and where a tool must be swapped into it by hand. Tools are loaded
//! before the program into free slots (a tool's own number when it is a free slot); when one is
//! wanted with the changer full, the tool whose next use is furthest away (or never) gives up
//! its slot: "keep tool needed soonest" (Tang and Denardo 1988), the fewest swaps for a fixed
//! order of tool changes. The toolpath keeps the tools' own numbers (the simulation and the
//! checks find the tools by them); the post writes the slots, and a stop before each swap.

/// Where a program's tool changes go.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    /// Each tool change's slot, in order.
    pub slot: Vec<u32>,
    /// The tools loaded before the program: (slot, tool).
    pub loaded: Vec<(u32, u32)>,
    /// The swaps by hand, before tool change `i`: (i, slot, the tool taken out, the tool put in).
    pub swaps: Vec<(usize, u32, u32, u32)>,
}

/// The slots for the tool changes `seq` (tool numbers, in order) in a changer of `slots`;
/// None when they fit as they are (every tool's number a slot): nothing to change.
pub fn fit(seq: &[u32], slots: u32) -> Option<Fit> {
    let k = slots.max(1) as usize;
    if seq.iter().all(|&t| t >= 1 && t as usize <= k) {
        return None;
    }
    let mut distinct: Vec<u32> = Vec::new();
    for &t in seq {
        if !distinct.contains(&t) {
            distinct.push(t);
        }
    }
    // (loaded before the program: the first `k` tools wanted, each in its own number's slot
    // when that is free, the rest in the free ones in turn)
    let mut mag: Vec<Option<u32>> = vec![None; k];
    let first: Vec<u32> = distinct.iter().copied().take(k).collect();
    for &t in &first {
        if t >= 1 && (t as usize) <= k && mag[t as usize - 1].is_none() {
            mag[t as usize - 1] = Some(t);
        }
    }
    for &t in &first {
        if !mag.contains(&Some(t)) {
            let s = mag.iter().position(Option::is_none).expect("a free slot");
            mag[s] = Some(t);
        }
    }
    let loaded = mag
        .iter()
        .enumerate()
        .filter_map(|(s, t)| t.map(|t| (s as u32 + 1, t)))
        .collect();
    let mut slot = Vec::with_capacity(seq.len());
    let mut swaps = Vec::new();
    for (i, &t) in seq.iter().enumerate() {
        let s = match mag.iter().position(|&m| m == Some(t)) {
            Some(s) => s,
            None => {
                // the one wanted furthest ahead (or never again) makes room; never the one in
                // the spindle (the change puts it back in its slot: the slot must be its own)
                let held = slot.last().map(|&s: &u32| s as usize - 1);
                let next = |u: u32| {
                    seq[i + 1..]
                        .iter()
                        .position(|&v| v == u)
                        .unwrap_or(usize::MAX)
                };
                let s = (0..k)
                    .filter(|&s| k == 1 || Some(s) != held)
                    .max_by_key(|&s| (next(mag[s].unwrap_or(0)), std::cmp::Reverse(s)))
                    .expect("a slot");
                swaps.push((i, s as u32 + 1, mag[s].unwrap_or(0), t));
                mag[s] = Some(t);
                s
            }
        };
        slot.push(s as u32 + 1);
    }
    Some(Fit {
        slot,
        loaded,
        swaps,
    })
}

/// A program's tool changes, in order (tool numbers).
pub fn changes(moves: &[crate::Move]) -> Vec<u32> {
    moves
        .iter()
        .filter_map(|m| match m {
            crate::Move::ToolChange { tool, .. } => Some(*tool),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_as_they_are() {
        assert_eq!(fit(&[1, 2, 6, 1], 6), None);
    }

    #[test]
    fn numbers_past_the_slots_take_free_ones() {
        let f = fit(&[1, 7, 2], 6).unwrap();
        assert_eq!(f.slot, vec![1, 3, 2]);
        assert!(f.swaps.is_empty());
    }

    #[test]
    fn never_the_slot_of_the_tool_in_the_spindle() {
        // 1..6 loaded, 6 in the spindle when 7 is wanted: 1..5 and 6 are never wanted again,
        // and 6's slot is not the one given up
        let f = fit(&[6, 5, 4, 3, 2, 1, 7], 6).unwrap();
        assert_eq!(f.swaps.len(), 1);
        assert_ne!(f.swaps[0].1, 1, "{f:?}");
    }

    #[test]
    fn the_one_wanted_furthest_ahead_makes_room() {
        // 1..6 loaded, 6 in the spindle; 7 wanted: 3..6 are never wanted again, 1 and 2 are
        // (last), so the first of 3..5 gives up its slot
        let f = fit(&[1, 2, 3, 4, 5, 6, 7, 2, 1], 6).unwrap();
        assert_eq!(f.swaps, vec![(6, 3, 3, 7)]);
        assert_eq!(f.slot, vec![1, 2, 3, 4, 5, 6, 3, 2, 1]);
    }
}
