//! The gouge and collision checks' work kept between runs, so a run after an edit checks only
//! what the edit changed.
//!
//! Each check goes through the moves in order with a state (where the tool is, the stock as
//! cut so far, what has been found). Before each operation's first move, and at the end, a run
//! leaves a mark: that state, keyed by a hash of everything that led to it (what the check
//! starts from, every move before it, and for the gouge check each operation as it starts).
//! The next run looks for the latest mark of its own moves that the run before left, takes up
//! the state there and checks only from there on. An edit to the last operation reuses the
//! state before it; an edit that changes no move reuses the end; an edit to the first operation
//! (or to the tools, the stock, the part, ...) reuses nothing. A state taken up is the one the
//! check would have had there (the same inputs, every bit), so the reports are the same as a
//! check from the start. Only the last run's marks are kept, at most [`Marks::cap`] each kind.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// One check's marks: the last run's, and those of the run going on.
pub(crate) struct Marks<S> {
    old: Vec<(u64, S)>,
    new: Vec<(u64, S)>,
    /// Most marks kept (the latest).
    cap: usize,
    /// A run took up a mark / checked from the start, since the last [`CheckCache::take_counts`].
    pub(crate) resumed: usize,
    pub(crate) fresh: usize,
}

impl<S> Marks<S> {
    pub(crate) fn new(cap: usize) -> Marks<S> {
        Marks {
            old: Vec::new(),
            new: Vec::new(),
            cap,
            resumed: 0,
            fresh: 0,
        }
    }

    /// A run starts: the marks of the one before are what it may take up.
    pub(crate) fn begin(&mut self) {
        self.old = std::mem::take(&mut self.new);
    }

    /// A run ends: what it did not leave is let go.
    pub(crate) fn end(&mut self) {
        self.old = Vec::new();
    }

    pub(crate) fn find(&self, key: u64) -> Option<&S> {
        self.old.iter().rev().find(|m| m.0 == key).map(|m| &m.1)
    }

    /// The run before's marks `keys` kept again (a run that took up a later one passes them by).
    pub(crate) fn carry(&mut self, keys: impl Iterator<Item = u64>)
    where
        S: Clone,
    {
        for k in keys {
            if let Some(m) = self.find(k).cloned() {
                self.keep(k, m);
            }
        }
    }

    pub(crate) fn keep(&mut self, key: u64, s: S) {
        if self.new.len() >= self.cap {
            self.new.remove(0);
        }
        self.new.push((key, s));
    }

    fn len(&self) -> usize {
        self.new.len()
    }
}

/// A state for each mark of the gouge check (see [`crate::gouge_check_cached`]).
#[derive(Clone)]
pub(crate) struct GougeMark {
    pub(crate) at: usize,
    pub(crate) rep: crate::GougeReport,
    pub(crate) cur: Option<u32>,
    pub(crate) deepest: (f64, (f64, f64)),
    pub(crate) loaded: Option<u32>,
    pub(crate) on_purpose: bool,
    pub(crate) tool: Option<u32>,
    pub(crate) itool: Option<(u32, crate::dropcutter::Cutter)>,
    pub(crate) x: Option<f64>,
    pub(crate) r: Option<f64>,
    pub(crate) a: f64,
}

/// The confirmation in 3D's state (see `confirm_in_3d`).
#[derive(Clone)]
pub(crate) struct ConfirmMark {
    pub(crate) at: usize,
    /// (None at the end: nothing to take up from there but what was found)
    pub(crate) dx: Option<crate::dexel::Dexel>,
    pub(crate) done: usize,
    pub(crate) clear: std::collections::HashSet<(usize, usize)>,
}

/// A setup's rest material answer: its id, what it was for, and the warnings (program index, text).
pub(crate) type RestAnswer = (String, u64, Vec<(usize, String)>);

/// Checks' marks kept between runs (one per host session, as [`crate::PlanCache`]).
pub struct CheckCache {
    pub(crate) gouge: Marks<GougeMark>,
    /// The holder and shank passes (as they are, and a near miss fatter): on a bar, on a block.
    pub(crate) rotary: [Marks<crate::collision::RotaryMark>; 2],
    pub(crate) block: [Marks<crate::collision::BlockMark>; 2],
    pub(crate) confirm: [Marks<ConfirmMark>; 2],
    /// The rest material check's answers (see [`crate::rest_check`]): a setup's id, what it was for
    /// (its key) and the answer; the last few setups'.
    pub(crate) rest: Vec<RestAnswer>,
    /// The part's face regions (what the rest check's picks name) for a part's key (its mesh only).
    pub(crate) regions: Option<(u64, std::sync::Arc<crate::rest_check::Regions>)>,
}

impl Default for CheckCache {
    fn default() -> CheckCache {
        CheckCache::new()
    }
}

impl CheckCache {
    pub fn new() -> CheckCache {
        CheckCache {
            gouge: Marks::new(4096),
            rotary: [Marks::new(64), Marks::new(64)],
            block: [Marks::new(64), Marks::new(64)],
            // (a bar in 3D: megabytes each)
            confirm: [Marks::new(8), Marks::new(8)],
            rest: Vec::new(),
            regions: None,
        }
    }

    /// (checks that took up a mark, checks run from the start) since the last call: each
    /// program's gouge check and each collision pass counts once.
    pub fn take_counts(&mut self) -> (usize, usize) {
        let mut out = (0, 0);
        let mut add = |r: &mut usize, f: &mut usize| {
            out.0 += std::mem::take(r);
            out.1 += std::mem::take(f);
        };
        add(&mut self.gouge.resumed, &mut self.gouge.fresh);
        for m in &mut self.rotary {
            add(&mut m.resumed, &mut m.fresh);
        }
        for m in &mut self.block {
            add(&mut m.resumed, &mut m.fresh);
        }
        for m in &mut self.confirm {
            add(&mut m.resumed, &mut m.fresh);
        }
        out
    }

    /// Marks kept.
    pub fn len(&self) -> usize {
        self.gouge.len()
            + self.rotary.iter().map(Marks::len).sum::<usize>()
            + self.block.iter().map(Marks::len).sum::<usize>()
            + self.confirm.iter().map(Marks::len).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What every check of a job starts from but its moves: the job without its programs (stock,
/// fixture, tools, part, ...) and the stock carried in.
pub(crate) fn job_base(job: &crate::Job) -> DefaultHasher {
    let mut bare = job.clone();
    bare.programs = Vec::new();
    let mut h = DefaultHasher::new();
    serde_json::to_string(&bare)
        .unwrap_or_default()
        .hash(&mut h);
    job.carried.as_ref().map(|c| c.key()).hash(&mut h);
    format!("{:?}", job.stock_x).hash(&mut h);
    h
}

/// A move, every bit of it (for the keys).
pub(crate) fn hash_move(h: &mut DefaultHasher, m: &crate::Move) {
    struct W<'a>(&'a mut DefaultHasher);
    impl std::io::Write for W<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    // (serde_json writes an f64 so that it reads back the same bits)
    let _ = serde_json::to_writer(W(h), m);
    h.write_u8(0xff);
}

/// A simulation segment, every bit of it.
pub(crate) fn hash_segment(h: &mut DefaultHasher, s: &crate::sim::Segment) {
    let o3 = |v: Option<[f64; 3]>| v.map(|p| p.map(f64::to_bits));
    (
        o3(s.from),
        s.to.map(f64::to_bits),
        s.rapid,
        s.tool,
        s.op,
        s.program,
        s.move_index,
        s.index_a.map(f64::to_bits),
        s.a_from.map(f64::to_bits),
    )
        .hash(h);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::{Collision, CollisionReport, Contact, ToolBody};

    /// The knob's mesh finish planned, and the same with its last operation's moves changed.
    fn knob() -> (crate::Job, Vec<crate::Toolpath>, Vec<crate::Toolpath>) {
        let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/knob/knob_finish.marcam.toml");
        let d = f.parent().unwrap();
        let libs = crate::profiles::builtin_libraries();
        let text = std::fs::read_to_string(&f).unwrap();
        let (_, job) = crate::project::jobs_from_any_with(&text, &libs, &|s| s.load(d).ok())
            .unwrap()
            .remove(0);
        let mesh = crate::load_mesh(&job, d).unwrap();
        let tps = crate::plan_with_mesh(&job, mesh.as_ref()).unwrap();
        let mut ed = tps.clone();
        let tp = ed.last_mut().unwrap();
        let at = tp
            .moves
            .iter()
            .rposition(|m| matches!(m, crate::Move::Operation { .. }))
            .unwrap();
        let mut k = 0;
        tp.moves.retain(|m| {
            k += 1;
            k <= at + 1 || k % 3 != 0 || !matches!(m, crate::Move::Cut { .. })
        });
        (job, tps, ed)
    }

    /// Contacts said of every 5th cutting move (a holder's) and every 13th (above the
    /// flutes): many the 3D bar finds clear, in every operation.
    fn said(tps: &[crate::Toolpath]) -> Vec<CollisionReport> {
        said_every(tps, 5, Some(13))
    }

    /// Contacts said of every `holder`th cutting move (a holder's) and every `flutes`th
    /// (above the flutes).
    fn said_every(
        tps: &[crate::Toolpath],
        holder: usize,
        flutes: Option<usize>,
    ) -> Vec<CollisionReport> {
        let mut reps: Vec<CollisionReport> = tps
            .iter()
            .map(|t| CollisionReport {
                program: t.name.clone(),
                ..Default::default()
            })
            .collect();
        for (k, s) in crate::sim::segments(tps).iter().enumerate() {
            let (Some(tool), false) = (s.tool, s.rapid) else {
                continue;
            };
            let contact = match k {
                k if flutes.is_some_and(|f| k % f == 0) => Contact::AboveFlutes,
                k if k % holder == 0 => Contact::Holder,
                _ => continue,
            };
            let c = Collision {
                move_index: s.move_index,
                line: None,
                tool,
                contact,
                depth: 0.1,
                tip: s.to,
                a: 0.0,
                rapid: false,
                op: s.op.checked_sub(1).map(u32::from),
            };
            let r = &mut reps[s.program as usize];
            r.count += 1;
            r.collisions.push(c.clone());
            r.all.push(c);
        }
        reps
    }

    #[test]
    fn the_3d_confirmation_taken_up_is_the_same_as_from_the_start() {
        let (job, tps, ed) = knob();
        // (in short holders: some contacts real)
        let bodies = |t: u32| {
            job.tool(t).map(|d| {
                let mut b = ToolBody::of(d);
                b.flute_length = b.flute_length.min(1.0);
                b.stickout = b.flute_length + 0.5;
                b.holder_radius = 15.0;
                b
            })
        };
        let run = |tps: &[crate::Toolpath], marks: Option<&mut Marks<ConfirmMark>>| {
            let mut reps = said(tps);
            let before = reps.iter().map(|r| r.count).sum::<usize>();
            crate::confirm_in_3d_one(
                &job,
                tps,
                &mut reps,
                &bodies,
                marks.map(|m| (m, DefaultHasher::new())),
            );
            let after = reps.iter().map(|r| r.count).sum::<usize>();
            // (some found clear, some not)
            assert!(after > 0 && after < before, "{before} -> {after}");
            format!("{reps:?}")
        };
        let mut marks = Marks::new(8);
        marks.begin();
        assert_eq!(run(&tps, Some(&mut marks)), run(&tps, None));
        marks.begin();
        assert_eq!(run(&ed, Some(&mut marks)), run(&ed, None));
        assert_eq!((marks.resumed, marks.fresh), (1, 1));
        marks.begin();
        assert_eq!(run(&ed, Some(&mut marks)), run(&ed, None));
        assert_eq!((marks.resumed, marks.fresh), (2, 1));
    }

    /// (Mar's impeller: the stock cut twice, 20 s each) the bodies as they are and a near
    /// miss fatter confirmed on one stock cut for both: the same reports as each on a stock of
    /// its own, from the start and taken up after an edit; and so with cuts above the flutes
    /// (each on its own then).
    #[test]
    fn the_two_passes_on_one_stock_are_as_each_on_its_own() {
        let (job, tps, ed) = knob();
        let short = |t: u32| {
            job.tool(t).map(|d| {
                let mut b = ToolBody::of(d);
                b.flute_length = b.flute_length.min(1.0);
                b.stickout = b.flute_length + 0.5;
                b.holder_radius = 15.0;
                b
            })
        };
        let fat = |t: u32| {
            short(t).map(|mut b| {
                b.shank_radius += crate::collision::NEAR_MISS;
                b.holder_radius += crate::collision::NEAR_MISS;
                b.stickout -= crate::collision::NEAR_MISS;
                b
            })
        };
        for flutes in [None, Some(13)] {
            let says =
                |tps: &[crate::Toolpath]| (said_every(tps, 5, flutes), said_every(tps, 3, flutes));
            let alone = |tps: &[crate::Toolpath]| {
                let (mut a, mut b) = says(tps);
                crate::confirm_in_3d_one(&job, tps, &mut a, &short, None);
                crate::confirm_in_3d_one(&job, tps, &mut b, &fat, None);
                format!("{a:?} {b:?}")
            };
            let both = |tps: &[crate::Toolpath], marks: Option<(&mut Marks<ConfirmMark>, &mut Marks<ConfirmMark>)>| {
                let (mut a, mut b) = says(tps);
                let before = a.iter().chain(&b).map(|r| r.count).sum::<usize>();
                let (m0, m1) = match marks {
                    Some((m0, m1)) => (Some((m0, DefaultHasher::new())), Some((m1, DefaultHasher::new()))),
                    None => (None, None),
                };
                crate::confirm_in_3d(&job, tps, [(&mut a, &short, m0), (&mut b, &fat, m1)]);
                let after = a.iter().chain(&b).map(|r| r.count).sum::<usize>();
                // (some found clear, some not)
                assert!(after > 0 && after < before, "{flutes:?}: {before} -> {after}");
                format!("{a:?} {b:?}")
            };
            assert_eq!(both(&tps, None), alone(&tps), "{flutes:?}: from the start");
            let (mut m0, mut m1) = (Marks::new(8), Marks::new(8));
            // (taken up: the passes on one stock; with cuts each on its own, as the test above)
            if flutes.is_some() {
                continue;
            }
            for (tps, resumed) in [(&tps, 0), (&ed, 1), (&ed, 2)] {
                m0.begin();
                m1.begin();
                assert_eq!(
                    both(tps, Some((&mut m0, &mut m1))),
                    alone(tps),
                    "{flutes:?}: marked"
                );
                assert_eq!((m0.resumed, m1.resumed), (resumed, resumed), "{flutes:?}");
            }
        }
    }
}
