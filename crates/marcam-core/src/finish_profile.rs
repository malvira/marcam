//! Finish calibration: the finish test's layout and the grades read off it, the finish profile
//! they give a tool in a material, and what that profile says at each place of the finish
//! slider. A profile lives with its tool in the tool library, one for each material.
//!
//! The test is a block of half domes and of dishes ([`crate::finish_test`]): a column for each
//! scallop, a row for each feed, the same in both, every one cut by plain one-way parallel passes
//! along X. Each is graded by eye, 5 (no lines visible) to 1 (chatter, tearing or gouges), in
//! five zones. The domes' grades are what hollows do not go by: those go by the dishes'. (Tests
//! made before had domes only: their hollows go by the domes' grades.)
//!
//! What is derived is kept monotone (a coarser scallop or a faster feed is never better) and
//! never goes past what was tested; what the grades don't say stays at the defaults.

use crate::det::Det;
use crate::job::{Operation, Tool, ToolShape};
use crate::strategy::adaptive_finish as af;
use serde::{Deserialize, Serialize};

/// The scale the zones are graded on, best first.
pub const SCALE: [(u8, &str); 5] = [
    (5, "no lines visible"),
    (4, "lines only at a glancing light"),
    (3, "lines visible, not felt with a fingernail"),
    (2, "lines felt with a fingernail"),
    (1, "chatter, tearing or gouges"),
];

/// The zones of a dome (of a dish: [`DISH_ZONES`]): its name, and where.
pub const ZONES: [(&str, &str); 6] = [
    ("top", "Top"),
    ("uphill", "Uphill flank"),
    ("downhill", "Downhill flank"),
    ("sides", "Side flanks"),
    ("fillet", "Foot fillet"),
    ("floor", "Floor beside it"),
];

/// The zones of a dish, by the same names.
pub const DISH_ZONES: [(&str, &str); 5] = [
    ("floor", "Rim"),
    ("uphill", "Uphill side"),
    ("downhill", "Downhill side"),
    ("sides", "Front and back"),
    ("top", "Bottom"),
];

/// One dome's grades (None: not graded yet).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct DomeGrades {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uphill: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downhill: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<u8>,
    /// A dome's foot, where the ball touches all along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fillet: Option<u8>,
    /// A scallop measured on it (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<f64>,
}

impl DomeGrades {
    /// Every zone the same grade.
    pub fn all(g: u8) -> DomeGrades {
        DomeGrades {
            top: Some(g),
            uphill: Some(g),
            downhill: Some(g),
            sides: Some(g),
            floor: Some(g),
            fillet: Some(g),
            measured: None,
        }
    }
    fn flank(&self) -> Option<f64> {
        match (self.uphill, self.downhill) {
            (Some(a), Some(b)) => Some(a.min(b) as f64),
            (a, b) => a.or(b).map(f64::from),
        }
    }
    /// Where the ball cuts with its tip: a dome's top and the floor beside it, a dish's bottom
    /// (its rim is a flat, cut finer than the dish).
    fn tip(&self, dish: bool) -> Option<f64> {
        match (self.top, self.floor) {
            (a, _) if dish => a.map(f64::from),
            (Some(a), Some(b)) => Some(a.min(b) as f64),
            (a, b) => a.or(b).map(f64::from),
        }
    }
}

/// A finish test: its settings (a column of domes for each scallop, a row for each feed) and
/// the grades read off it, row by row (the first row first, its columns in order), the domes'
/// then the dishes' (a dish's bottom in `top`, its rim in `floor`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FinishTest {
    /// The tool tested, by its number in the project.
    pub tool: u32,
    /// The ball's radius (mm).
    pub radius: f64,
    /// The domes' radius (mm).
    pub dome_radius: f64,
    pub material: String,
    pub rpm: f64,
    /// The feed that is 100% (mm/min).
    pub feed: f64,
    /// The scallops (mm, of the passes on a flat), a column each.
    pub scallops: Vec<f64>,
    /// The feeds as fractions of `feed`, a row each.
    pub feeds: Vec<f64>,
    /// Cut by adaptive finishing itself, each dome at its scallop (the real one it aims for) and
    /// feed: graded top, sides, fillet and floor. (The tests before: by plain parallel passes,
    /// the scallops those of a flat by theory.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adaptive: bool,
    /// As many dishes after the domes (the tests before had none).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dishes: bool,
    /// On a bar on the 4th axis ([`crate::finish_bar`]), by rotary adaptive finishing: the domes
    /// and dishes in the same order, one after another round the bar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bar: bool,
    #[serde(default)]
    pub grades: Vec<DomeGrades>,
}

impl FinishTest {
    pub fn validate(&self) -> Result<(), String> {
        let e = |m: &str| Err(format!("finish test: {m}"));
        let up = |v: &[f64]| {
            v.iter().all(|x| x.is_finite() && *x > 0.0) && v.windows(2).all(|w| w[1] > w[0])
        };
        if self.scallops.len() < 2 || !up(&self.scallops) {
            return e("two or more scallops, each larger than the one before");
        }
        if self.feeds.len() < 2 || !up(&self.feeds) {
            return e("two or more feeds, each faster than the one before");
        }
        if !(self.radius > 0.0 && self.dome_radius > 0.0 && self.feed > 0.0 && self.rpm >= 0.0) {
            return e("the tool's radius, the domes' and the feed must be over 0");
        }
        if self.grades.len() > self.count() {
            return e("more domes graded than it has");
        }
        if self.adaptive
            && self
                .scallops
                .iter()
                .any(|s| !(af::BEST_SCALLOP - 1e-9..=af::FASTEST_SCALLOP + 1e-9).contains(s))
        {
            return e("scallops between 0.002 and 0.02 mm");
        }
        if self.dishes && self.radius >= self.dome_radius {
            return e("the ball must be smaller than the dishes");
        }
        for d in &self.grades {
            let all = [d.top, d.uphill, d.downhill, d.sides, d.floor, d.fillet];
            if all.into_iter().flatten().any(|g| !(1..=5).contains(&g)) {
                return e("grades are 1 to 5");
            }
            if d.measured.is_some_and(|m| !(m > 0.0 && m < 1.0)) {
                return e("a measured scallop is between 0 and 1 mm");
            }
        }
        Ok(())
    }

    /// How many domes have any grade.
    pub fn graded(&self) -> usize {
        self.grades
            .iter()
            .filter(|d| self.flank(d).is_some() || d.tip(false).is_some())
            .count()
    }

    /// The grade of a dome's flanks: where the passes lie along or across them, the worse.
    fn flank(&self, d: &DomeGrades) -> Option<f64> {
        if self.adaptive {
            d.sides.map(f64::from)
        } else {
            d.flank()
        }
    }

    /// How many domes and dishes it has.
    pub fn count(&self) -> usize {
        self.scallops.len() * self.feeds.len() * if self.dishes { 2 } else { 1 }
    }

    fn dome(&self, dish: bool, col: usize, row: usize) -> DomeGrades {
        let first = if dish {
            self.scallops.len() * self.feeds.len()
        } else {
            0
        };
        self.grades
            .get(first + row * self.scallops.len() + col)
            .copied()
            .unwrap_or_default()
    }

    /// The cusps on the flanks, by theory, of each column: the flat's less the dome's
    /// curvature, or more by the dish's.
    fn cusps(&self, dish: bool) -> Vec<f64> {
        // (adaptive finishing corrects for it itself)
        if self.adaptive {
            return self
                .scallops
                .iter()
                .map(|s| s / af::SCALLOP_FACTOR)
                .collect();
        }
        let (p, r) = (self.dome_radius, self.radius);
        let curve = if dish { p / (p - r) } else { p / (p + r) };
        self.scallops.iter().map(|s| s * curve).collect()
    }

    /// The grades of `of`, a row of the test each, made monotone: never better with a coarser
    /// scallop or a faster feed. A dome not graded takes the default profile's, between what
    /// the domes graded allow.
    fn monotone(&self, dish: bool, of: &dyn Fn(&DomeGrades) -> Option<f64>) -> Vec<Vec<f64>> {
        let (nc, nr) = (self.scallops.len(), self.feeds.len());
        let known = |c: usize, r: usize| of(&self.dome(dish, c, r));
        let bound = |c: usize, r: usize, worse: bool| {
            let mut v: Option<f64> = None;
            for rr in 0..nr {
                for cc in 0..nc {
                    let there = if worse {
                        cc >= c && rr >= r
                    } else {
                        cc <= c && rr <= r
                    };
                    if let (true, Some(g)) = (there, known(cc, rr)) {
                        v = Some(match v {
                            None => g,
                            Some(x) if worse => x.max(g),
                            Some(x) => x.min(g),
                        });
                    }
                }
            }
            v
        };
        (0..nr)
            .map(|r| {
                (0..nc)
                    .map(|c| {
                        // (at least as good as the best of the harder ones, at most as good as
                        // the worst of the easier ones: halfway where they disagree)
                        let (lo, hi) = (bound(c, r, true), bound(c, r, false));
                        let guess = default_grade(self.scallops[c] * af::SCALLOP_FACTOR);
                        match (known(c, r), lo, hi) {
                            (Some(_), Some(a), Some(b)) => 0.5 * (a + b),
                            (_, Some(a), Some(b)) => guess.max(a.min(b)).min(a.max(b)),
                            (_, Some(a), None) => guess.max(a),
                            (_, None, Some(b)) => guess.min(b),
                            (_, None, None) => guess,
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// A grade between the domes: straight between the feeds, and between the cusps by ratio.
    fn at(&self, m: &[Vec<f64>], cusps: &[f64], cusp: f64, feed: f64) -> f64 {
        let place = |v: &[f64], x: f64, log: bool| -> (usize, f64) {
            let x = x.clamp(v[0], v[v.len() - 1]);
            let k = (1..v.len() - 1).rfind(|&k| v[k] <= x).unwrap_or(0);
            let t = if log {
                (x / v[k]).dlog10() / (v[k + 1] / v[k]).dlog10()
            } else {
                (x - v[k]) / (v[k + 1] - v[k])
            };
            (k, t.clamp(0.0, 1.0))
        };
        let (c, tc) = place(cusps, cusp, true);
        let (r, tr) = place(&self.feeds, feed, false);
        let row = |r: usize| m[r][c] + (m[r][c + 1] - m[r][c]) * tc;
        row(r) + (row(r + 1) - row(r)) * tr
    }

    /// The quickest cusp and feed for each grade, from the domes or from the dishes.
    fn limits(&self, dish: bool) -> Vec<GradeLimit> {
        let flank = self.monotone(dish, &|d| self.flank(d).or(d.tip(dish)));
        let tip = self.monotone(dish, &|d| d.tip(dish).or(self.flank(d)));
        let cusps = self.cusps(dish);
        let (s0, s1) = (cusps[0], cusps[cusps.len() - 1]);
        let (f0, f1) = (self.feeds[0], self.feeds[self.feeds.len() - 1]);
        const STEPS: usize = 120;
        // (the ones tested, and between them)
        let between = |v: &[f64], n: &dyn Fn(f64) -> f64| {
            let mut all: Vec<f64> = (0..=STEPS)
                .map(|k| n(k as f64 / STEPS as f64))
                .chain(v.iter().copied())
                .collect();
            all.sort_by(f64::total_cmp);
            all
        };
        let scallops = between(&cusps, &|t| s0 * (s1 / s0).dpowf(t));
        let feeds = between(&self.feeds, &|t| f0 + (f1 - f0) * t);
        let mut grades: Vec<GradeLimit> = Vec::new();
        let mut last: Option<(f64, f64)> = None;
        for g in [5u32, 4, 3] {
            let (ms, mf) = last.unwrap_or((s0, f0));
            // the quickest scallop and feed (the stepover is the scallop's root) that still
            // give the grade, no finer and no slower than a better grade's
            let mut best: Option<(f64, f64, f64)> = None;
            for &s in &scallops {
                if s < ms * (1.0 - 1e-9) {
                    continue;
                }
                for &f in &feeds {
                    if f < mf - 1e-9 || self.at(&flank, &cusps, s, f) < g as f64 - 1e-6 {
                        continue;
                    }
                    let quick = s.sqrt() * f;
                    if best.is_none_or(|b| quick > b.0 + 1e-12) {
                        best = Some((quick, s, f));
                    }
                }
            }
            // (none quicker: the better grade's own)
            let Some((s, f)) = best.map(|b| (b.1, b.2)).or(last) else {
                continue;
            };
            last = Some((s, f));
            // how much finer the tip's own zone must be for the same grade
            let fine = (0..=STEPS)
                .map(|i| s * (s0 / s).dpowf(i as f64 / STEPS as f64))
                .find(|&t| self.at(&tip, &cusps, t, f) >= g as f64 - 1e-6);
            grades.push(GradeLimit {
                grade: g,
                scallop: down(s, 1e7),
                feed: down(f, 1e3),
                tip: down(fine.map_or(0.3, |t| (t / s).clamp(0.3, 1.0)), 1e3),
            });
        }
        grades
    }

    /// The finish profile these grades give.
    pub fn derive(&self) -> Result<FinishProfile, String> {
        self.validate()?;
        if self.graded() == 0 {
            return Err("finish test: no dome graded yet".into());
        }
        let grades = self.limits(false);
        let any_dish = self.dishes
            && self
                .grades
                .iter()
                .skip(self.count() / 2)
                .any(|d| self.flank(d).is_some() || d.tip(true).is_some());
        let hollow = any_dish.then(|| self.limits(true));
        let mean = |v: Vec<f64>| (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
        let avg = |d: &DomeGrades| match (d.uphill, d.downhill) {
            _ if self.adaptive => d.sides.map(f64::from),
            (Some(a), Some(b)) => Some(0.5 * (a as f64 + b as f64)),
            (a, b) => a.or(b).map(f64::from),
        };
        let domes = self.scallops.len() * self.feeds.len();
        // the tip's zone: as wide as it is worse
        let worse = mean(
            self.grades
                .iter()
                .enumerate()
                .filter_map(|(k, d)| Some(avg(d)? - d.tip(k >= domes)?))
                .collect(),
        );
        let tip_slope = match worse {
            None => DEFAULT_TIP_SLOPE,
            Some(w) if w < 0.25 => 0.0,
            Some(w) => (DEFAULT_TIP_SLOPE * w).clamp(4.0, 20.0),
        };
        // where levels take over from rows: sooner the worse the flanks beside the passes are
        let side = mean(
            self.grades
                .iter()
                .filter(|_| !self.adaptive)
                .filter_map(|d| Some(avg(d)? - d.sides? as f64))
                .collect(),
        );
        let steep_split = side.map_or(DEFAULT_SPLIT, |d| (65.0 - 10.0 * d).clamp(45.0, 65.0));
        // along corners the ball touches on both sides: slower the worse the domes' feet are
        let feet = mean(
            self.grades
                .iter()
                .take(domes)
                .filter_map(|d| Some(avg(d)? - d.fillet? as f64))
                .collect(),
        );
        let corner_feed = feet.map_or(1.0, |d| (1.0 - 0.25 * d).clamp(0.4, 1.0));
        // measured scallops against the ones asked for (the middle one)
        let nc = self.scallops.len();
        let mut ratios: Vec<f64> = self
            .grades
            .iter()
            .enumerate()
            .filter_map(|(k, d)| {
                // (against the theory's: a scallop aimed for has the factor in it already)
                let theory = if self.adaptive {
                    self.scallops[k % nc] / af::SCALLOP_FACTOR
                } else {
                    self.scallops[k % nc]
                };
                Some(d.measured? / theory)
            })
            .collect();
        ratios.sort_by(f64::total_cmp);
        let scallop_factor = if ratios.is_empty() {
            af::SCALLOP_FACTOR
        } else {
            (0.5 * (ratios[(ratios.len() - 1) / 2] + ratios[ratios.len() / 2])).clamp(0.8, 5.0)
        };
        Ok(FinishProfile {
            material: self.material.clone(),
            rpm: self.rpm,
            feed: self.feed,
            scallop_factor: down(scallop_factor, 1e4),
            // (finer than the finest tested is no worse: the slider starts as fine as without
            // a profile)
            best: down(
                self.cusps(false)[0].min(af::BEST_SCALLOP / af::SCALLOP_FACTOR),
                1e7,
            ),
            grades,
            hollow,
            tip_slope: down(tip_slope, 10.0),
            steep_split: down(steep_split, 10.0),
            corner_feed: down(corner_feed, 1e3),
            test: self.clone(),
        })
    }
}

/// Round numbers, the same written and read again; never past what they stand for.
fn down(v: f64, n: f64) -> f64 {
    (v * n + 1e-6).floor() / n
}

/// Below this slope the ball cuts with its tip, without a calibration (degrees).
pub const DEFAULT_TIP_SLOPE: f64 = 8.0;
/// Where levels take over from rows, without a calibration (degrees).
pub const DEFAULT_SPLIT: f64 = 55.0;
const DEFAULT_SHALLOW: f64 = 35.0;

/// The default profile's grade for a real scallop (mm).
fn default_grade(scallop: f64) -> f64 {
    af::GRADES
        .iter()
        .find(|g| scallop <= g.1 + 1e-12)
        .map_or(2.0, |g| g.0 as f64)
}

/// The quickest that still gives a grade.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct GradeLimit {
    pub grade: u32,
    /// The cusp on the surface, by theory (mm).
    pub scallop: f64,
    /// The feed, as a fraction of the profile's.
    pub feed: f64,
    /// Where the ball cuts with its tip: the cusp's share that gives the same grade there.
    pub tip: f64,
}

/// What a tool's finish is in a material, from a finish test.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FinishProfile {
    pub material: String,
    pub rpm: f64,
    /// 100% (mm/min).
    pub feed: f64,
    /// Real scallops against the theory's.
    pub scallop_factor: f64,
    /// The cusp at the slider's best end (mm, on the surface): the finest tested, or finer.
    pub best: f64,
    /// The grades it reaches, the best first (none: not even the lowest, 3).
    pub grades: Vec<GradeLimit>,
    /// The same in hollows, from the test's dishes (None: as everywhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hollow: Option<Vec<GradeLimit>>,
    /// Below this slope the tip's share applies (degrees; 0: nowhere).
    pub tip_slope: f64,
    /// Levels from this slope on (degrees).
    pub steep_split: f64,
    /// The feed's share along corners (the ball touching on both sides).
    #[serde(default = "whole", skip_serializing_if = "is_whole")]
    pub corner_feed: f64,
    /// The test it came from (to be graded again).
    pub test: FinishTest,
}

fn whole() -> f64 {
    1.0
}
fn is_whole(v: &f64) -> bool {
    *v == 1.0
}

/// What the slider gives at one place.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct SliderPoint {
    pub at: f64,
    /// The grade predicted (0: below 3).
    pub grade: u32,
    /// The cusp planned (mm, by theory), and what it is expected to be.
    pub cusp: f64,
    pub scallop: f64,
    /// The spacing on a flat (mm).
    pub stepover: f64,
    /// The feed as a fraction of the profile's (1 without one).
    pub feed: f64,
    /// Where the ball cuts with its tip: the cusp's share.
    pub tip: f64,
    /// In hollows: the cusp's share, and the grade predicted there.
    pub hollow: f64,
    pub hollow_grade: u32,
}

/// The slider without a profile.
pub fn default_point(finish: f64, radius: f64) -> SliderPoint {
    let scallop = af::target_scallop(finish);
    let cusp = scallop / af::SCALLOP_FACTOR;
    SliderPoint {
        at: finish.clamp(0.0, 1.0),
        grade: default_grade(scallop) as u32,
        cusp,
        scallop,
        stepover: af::spacing(cusp, radius),
        feed: 1.0,
        tip: 1.0,
        hollow: 1.0,
        hollow_grade: default_grade(scallop) as u32,
    }
}

impl FinishProfile {
    pub fn validate(&self) -> Result<(), String> {
        self.test.validate()?;
        let in_order = |v: &[GradeLimit]| {
            v.iter()
                .all(|g| g.scallop > 0.0 && g.feed > 0.0 && g.tip > 0.0 && g.tip <= 1.0)
                && v.windows(2)
                    .all(|w| w[1].grade < w[0].grade && w[1].scallop >= w[0].scallop - 1e-12)
        };
        let ok = self.scallop_factor > 0.0
            && self.feed > 0.0
            && self.best > 0.0
            && (0.0..=45.0).contains(&self.tip_slope)
            && (0.0..=90.0).contains(&self.steep_split)
            && self.corner_feed > 0.0
            && self.corner_feed <= 1.0
            && in_order(&self.grades)
            && self.hollow.as_deref().is_none_or(in_order);
        if ok {
            Ok(())
        } else {
            Err("finish profile: its values are out of range or not in order".into())
        }
    }

    /// The cusp at the slider's fastest end: the lowest grade's (3 at the lowest).
    pub fn fastest(&self) -> f64 {
        // (a slider has a width, whatever the grades)
        self.grades
            .last()
            .map_or(self.best, |g| g.scallop)
            .max(1.25 * self.best)
    }

    fn place(&self, cusp: f64) -> f64 {
        ((cusp / self.best).dlog10() / (self.fastest() / self.best).dlog10()).clamp(0.0, 1.0)
    }

    /// What the slider gives at `finish` for a ball of `radius`.
    pub fn point(&self, finish: f64, radius: f64) -> SliderPoint {
        let at = finish.clamp(0.0, 1.0);
        let cusp = self.best * (self.fastest() / self.best).dpowf(at);
        let g = self
            .grades
            .iter()
            .find(|g| cusp <= g.scallop * (1.0 + 1e-9));
        // (past them all: as the last, or as slow as was tested)
        let row = g.or(self.grades.last());
        let mut feed = row.map_or(self.test.feeds[0], |g| g.feed);
        let grade = g.map_or(0, |g| g.grade);
        // in hollows: the cusp in the same proportion to what the grade allows there, the feed
        // no faster than it allows
        let (mut hollow, mut hollow_grade) = (1.0, grade);
        if let Some(h) = &self.hollow {
            // (the grade itself, else the best the dishes reached)
            let same = h.iter().find(|x| x.grade <= grade.max(3));
            match (same.or(h.last()), row) {
                (Some(x), Some(row)) => {
                    let to = if x.grade == grade {
                        x.scallop / row.scallop
                    } else {
                        x.scallop / cusp
                    };
                    hollow = to.clamp(0.2, 2.0);
                    hollow_grade = x.grade.min(grade);
                    feed = feed.min(x.feed);
                }
                // (no grade there at all, or none on the domes: as fine and as slow as tested)
                _ => {
                    hollow = (self.test.cusps(true)[0] / cusp).clamp(0.2, 1.0);
                    hollow_grade = 0;
                    feed = feed.min(self.test.feeds[0]);
                }
            }
        }
        SliderPoint {
            at,
            grade,
            cusp,
            scallop: cusp * self.scallop_factor,
            stepover: af::spacing(cusp, radius),
            feed,
            tip: row.map_or(0.3, |g| g.tip),
            hollow,
            hollow_grade,
        }
    }

    /// Where on the slider each grade starts: the best it reaches at the best end.
    pub fn ticks(&self) -> Vec<(f64, u32)> {
        let mut from = 0.0;
        let mut out = Vec::new();
        for g in &self.grades {
            let to = self.place(g.scallop);
            // (a grade with no stretch of its own has no tick)
            if to > from + 1e-6 || out.is_empty() {
                out.push(((from * 1000.0).round() / 1000.0, g.grade));
            }
            from = to;
        }
        out
    }

    /// The feed for an operation whose own is `feed` (mm/min), at spindle speed `rpm`: scaled
    /// as the grade allows, never past what was tested.
    pub fn feed_for(&self, factor: f64, feed: f64, rpm: f64) -> f64 {
        let scale = if self.rpm > 0.0 && rpm > 0.0 {
            rpm / self.rpm
        } else {
            1.0
        };
        (factor * feed.min(self.feed * scale)).max(1.0)
    }

    /// The splits for an operation whose own are `(shallow, steep)`: the profile's where those
    /// are the defaults.
    pub fn splits(&self, shallow: f64, steep: f64) -> (f64, f64) {
        if (shallow, steep) == (DEFAULT_SHALLOW, DEFAULT_SPLIT) {
            (self.steep_split - 20.0, self.steep_split)
        } else {
            (shallow, steep)
        }
    }
}

/// The ball a finish slider goes by: its radius (a tapered ball's, its tip's).
pub fn ball_radius(shape: &ToolShape) -> Option<f64> {
    match *shape {
        ToolShape::Ball { diameter } => Some(0.5 * diameter),
        ToolShape::TaperedBall { tip_diameter, .. } => Some(0.5 * tip_diameter),
        ToolShape::Flat { .. } | ToolShape::Vbit { .. } => None,
    }
    .filter(|r| *r > 0.0)
}

/// The finish slider of an operation with one spacing all over (None: it has none, or it is
/// not set).
fn finish_of(op: &Operation) -> Option<f64> {
    match op {
        Operation::Raster3d(o) | Operation::Waterline(o) => o.finish,
        Operation::RotaryFinish(o) | Operation::RotaryParallel(o) => o.finish,
        Operation::RotaryFlowline(o) => o.finish,
        Operation::RotaryWall(o) => o.finish,
        _ => None,
    }
}

/// What the finish slider at `finish` gives operation `op`, which has one spacing all over: the
/// cusp that holds the grade in hollows too and, where the ball cuts with its tip, there as
/// well; `stepover` is the operation's own spacing (a waterline's step down: on the shallowest
/// slope it cuts the spacing on the surface is the cusp's). None: an operation without it, or
/// no ball.
pub fn point_for(op: &Operation, tool: &Tool, finish: f64) -> Option<SliderPoint> {
    let r = ball_radius(&tool.shape)?;
    let profile = tool.finish.as_deref();
    let mut at = profile.map_or_else(|| default_point(finish, r), |p| p.point(finish, r));
    let tip_slope = profile.map_or(0.0, |p| p.tip_slope.to_radians());
    // (off its tip: the tool far enough off the axis in Y, or on walls)
    let on_tip = match op {
        Operation::RotaryFinish(o) | Operation::RotaryParallel(o) => {
            o.y_offset.abs() < r * tip_slope.dsin()
        }
        Operation::Raster3d(_) | Operation::RotaryFlowline(_) => tip_slope > 0.0,
        Operation::Waterline(_) | Operation::RotaryWall(_) => false,
        _ => return None,
    };
    let share = at.hollow.min(1.0) * if on_tip { at.tip } else { 1.0 };
    at.cusp *= share;
    at.scallop *= share;
    let surface = af::spacing(at.cusp, r);
    at.stepover = match op {
        Operation::Waterline(o) => surface * o.min_slope.clamp(30.0, 90.0).to_radians().dsin(),
        _ => surface,
    };
    Some(at)
}

/// The operation as its finish slider has it: the spacing, the feed (with a finish profile),
/// and the smoothing, the tolerance and the point spacing no coarser than the scallop bears.
/// None: no slider set; Err: why it is not followed (the spacing as given is used).
pub fn driven(op: &Operation, tool: &Tool, rpm: f64) -> Option<Result<Operation, String>> {
    let finish = finish_of(op)?;
    let Some((at, r)) = point_for(op, tool, finish).zip(ball_radius(&tool.shape)) else {
        return Some(Err(
            "the finish slider takes a ball; the operation's own spacing is used".into(),
        ));
    };
    let feed = |own: f64| {
        tool.finish
            .as_deref()
            .map_or(own, |p| p.feed_for(at.feed, own, rpm))
    };
    let smoothing = Some(op.smoothing().min(0.15 * at.scallop).min(0.002));
    // (on a vise: the surface's grid; the 4th axis's moves are split where the surface rises
    // above them, so their own spacing stands and the tolerance goes no finer than the scallop:
    // finer, the impeller's flowline needed more than the planning budget, Mar)
    let tolerance = |own: f64| own.min((0.25 * at.scallop).max(0.0005));
    let tolerance_bar = |own: f64| own.min(at.scallop.max(0.002));
    // (a straight move along a hollow stands off it little next to the scallop)
    let sample = |own: f64| own.min((1.6 * r * at.scallop).sqrt().clamp(0.05, 0.5));
    let mut out = op.clone();
    match &mut out {
        Operation::Raster3d(o) => {
            (o.scallop, o.stepover) = (at.cusp, at.stepover);
            (o.sample, o.tolerance) = (sample(o.sample), tolerance(o.tolerance));
            (o.feed, o.smoothing) = (feed(o.feed), smoothing);
        }
        Operation::Waterline(o) => {
            o.step_down = at.stepover;
            (o.sample, o.tolerance) = (sample(o.sample), tolerance(o.tolerance));
            (o.feed, o.smoothing) = (feed(o.feed), smoothing);
        }
        Operation::RotaryFinish(o) | Operation::RotaryParallel(o) => {
            (o.stepover_deg, o.stepover_mm) = (None, Some(at.stepover));
            o.tolerance = tolerance_bar(o.tolerance);
            (o.feed, o.smoothing) = (feed(o.feed), smoothing);
        }
        Operation::RotaryFlowline(o) => {
            o.stepover_mm = at.stepover;
            o.tolerance = tolerance_bar(o.tolerance);
            (o.feed, o.smoothing) = (feed(o.feed), smoothing);
        }
        Operation::RotaryWall(o) => {
            o.step_down = at.stepover;
            o.tolerance = tolerance_bar(o.tolerance);
            (o.feed, o.smoothing) = (feed(o.feed), smoothing);
        }
        _ => return None,
    }
    Some(Ok(out))
}

/// The profile for `material` among a tool's (by name, as cutting data is matched): the one from a
/// test on the 4th axis for a setup there (`bar`), from the vise's block in a vise; else the other.
pub fn pick<'a>(
    profiles: &'a [FinishProfile],
    material: Option<&str>,
    bar: bool,
) -> Option<&'a FinishProfile> {
    let want = crate::profiles::material_key(material?);
    if want.is_empty() {
        return None;
    }
    let of = |p: &&FinishProfile| crate::profiles::material_key(&p.material) == want;
    profiles
        .iter()
        .filter(of)
        .find(|p| p.test.bar == bar)
        .or_else(|| profiles.iter().find(of))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test whose domes are graded by `g(column, row)`.
    fn test(g: impl Fn(usize, usize) -> DomeGrades) -> FinishTest {
        FinishTest {
            tool: 2,
            radius: 3.175 / 2.0,
            dome_radius: 5.0,
            material: "aluminium".into(),
            rpm: 12000.0,
            feed: 400.0,
            scallops: vec![0.002, 0.005, 0.01, 0.02],
            feeds: vec![0.6, 1.0, 1.5],
            adaptive: false,
            dishes: false,
            bar: false,
            grades: (0..3)
                .flat_map(|r| (0..4).map(move |c| (c, r)))
                .map(|(c, r)| g(c, r))
                .collect(),
        }
    }

    /// 5, 5, 4, 3 along the scallops, one worse at the fastest feed.
    fn usual(c: usize, r: usize) -> u8 {
        [5u8, 5, 4, 3][c] - u8::from(r == 2)
    }

    #[test]
    fn the_grades_give_limits_in_order_and_the_slider_its_ticks() {
        let p = test(|c, r| DomeGrades::all(usual(c, r))).derive().unwrap();
        p.validate().unwrap();
        assert_eq!(
            p.grades.iter().map(|g| g.grade).collect::<Vec<_>>(),
            [5, 4, 3]
        );
        let curve = 5.0 / (5.0 + 3.175 / 2.0);
        // grade 5 holds to the second column at 100% of the feed
        assert!(
            (p.grades[0].scallop - 0.005 * curve).abs() < 2e-4 * curve,
            "{p:?}"
        );
        assert!((p.grades[0].feed - 1.0).abs() < 0.02, "{p:?}");
        assert!(p.grades[1].scallop <= p.grades[2].scallop);
        assert!(p.grades[2].scallop <= 0.02 * curve + 1e-12);
        let t = p.ticks();
        assert_eq!(t[0], (0.0, 5));
        assert!(
            t.windows(2).all(|w| w[1].0 > w[0].0 && w[1].1 < w[0].1),
            "{t:?}"
        );
        // the slider: never better towards the fast end, 3 or better all along
        let pts: Vec<_> = (0..=100)
            .map(|k| p.point(k as f64 / 100.0, 1.5875))
            .collect();
        assert!(pts.windows(2).all(|w| w[1].grade <= w[0].grade
            && w[1].cusp > w[0].cusp
            && w[1].feed >= w[0].feed - 1e-9));
        assert_eq!((pts[0].grade, pts[100].grade), (5, 3));
        // all zones alike: no tip zone, the default factor
        assert_eq!((p.tip_slope, p.scallop_factor), (0.0, af::SCALLOP_FACTOR));
    }

    fn op(v: serde_json::Value) -> Operation {
        serde_json::from_value(v).unwrap()
    }

    /// One of each operation with a finish slider, at `finish`.
    fn each(finish: serde_json::Value) -> Vec<Operation> {
        use serde_json::json;
        let raster = json!({"tool": 1, "x_range": [0, 9], "y_range": [0, 9], "stepover": 1.0,
            "sample": 0.3, "step_down": 1.0, "floor": -5.0, "feed": 400.0, "plunge_feed": 100.0});
        let rotary = json!({"tool": 1, "pattern": "line", "x_range": [-9, 0],
            "stepover_deg": 3.0, "stepover_mm": 1.0, "step_down": 1.0, "feed": 400.0,
            "plunge_feed": 100.0});
        [
            ("raster3d", &raster),
            ("waterline", &raster),
            ("rotary_finish", &rotary),
            ("rotary_parallel", &rotary),
            ("rotary_flowline", &rotary),
            ("rotary_wall", &rotary),
        ]
        .into_iter()
        .map(|(kind, v)| {
            let mut v = v.clone();
            v["type"] = json!(kind);
            v["finish"] = finish.clone();
            op(v)
        })
        .collect()
    }

    fn fields(o: &Operation) -> serde_json::Value {
        serde_json::to_value(o).unwrap()
    }

    #[test]
    fn the_slider_sets_the_spacing_of_the_other_finishing_operations() {
        let r = 1.5875;
        let ball = Tool::new(1, "ball", ToolShape::Ball { diameter: 2.0 * r });
        let spacing = |o: &Operation| {
            let v = fields(o);
            match v["type"].as_str().unwrap() {
                "waterline" | "rotary_wall" => v["step_down"].as_f64().unwrap(),
                "raster3d" => v["stepover"].as_f64().unwrap(),
                _ => v["stepover_mm"].as_f64().unwrap(),
            }
        };
        for (best, fast) in each(0.0.into()).iter().zip(&each(1.0.into())) {
            let (b, f) = (
                driven(best, &ball, 12000.0).unwrap().unwrap(),
                driven(fast, &ball, 12000.0).unwrap().unwrap(),
            );
            // (the slider's ends: 0.002 and 0.02 mm, the factor taken off; a waterline's step
            // down on a slope of 30 degrees)
            let share = if fields(best)["type"] == "waterline" {
                0.5
            } else {
                1.0
            };
            let want = |s: f64| share * af::spacing(s / af::SCALLOP_FACTOR, r);
            assert!((spacing(&b) - want(0.002)).abs() < 1e-9, "{b:?}");
            assert!((spacing(&f) - want(0.02)).abs() < 1e-9, "{f:?}");
            // the feed as given without a profile, the smoothing a small part of the scallop
            assert_eq!(fields(&b)["feed"], 400.0);
            assert!(b.smoothing() <= 0.0003 + 1e-12 && f.smoothing() <= 0.002 + 1e-12);
            // (the tolerance no coarser than the scallop; the point spacing, on a vise, too)
            let vise = matches!(best, Operation::Raster3d(_) | Operation::Waterline(_));
            let tol = fields(&b)["tolerance"].as_f64().unwrap();
            assert!(tol <= if vise { 0.0005 } else { 0.002 } + 1e-12, "{b:?}");
            let sample = |o: &Operation| {
                fields(o)
                    .get("sample")
                    .or(fields(o).get("sample_mm"))
                    .cloned()
            };
            assert_eq!(sample(&b) == sample(best), !vise, "{b:?}");
            // the angular stepover gives way
            assert!(fields(&b).get("stepover_deg").is_none());
        }
        // (the raster's scallop, which its stepover goes by)
        let o = driven(&each(0.5.into())[0], &ball, 0.0).unwrap().unwrap();
        let cusp = af::target_scallop(0.5) / af::SCALLOP_FACTOR;
        assert!((fields(&o)["scallop"].as_f64().unwrap() - cusp).abs() < 1e-12);
        // not set: as it was; and no field more in its JSON
        for o in each(serde_json::Value::Null) {
            assert!(driven(&o, &ball, 12000.0).is_none());
            assert!(fields(&o).get("finish").is_none());
        }
        // no ball: said, its own spacing
        let flat = Tool::new(1, "flat", ToolShape::Flat { diameter: 3.0 });
        for o in each(0.5.into()) {
            assert!(driven(&o, &flat, 12000.0).unwrap().is_err());
        }
        // a tapered ball: its tip's
        let tapered = Tool::new(
            1,
            "tapered",
            ToolShape::TaperedBall {
                tip_diameter: 1.0,
                taper_angle: 3.0,
                diameter: 3.175,
            },
        );
        let o = driven(&each(1.0.into())[3], &tapered, 0.0)
            .unwrap()
            .unwrap();
        assert!((spacing(&o) - af::spacing(0.02 / af::SCALLOP_FACTOR, 0.5)).abs() < 1e-9);
        // a roughing has none
        let mut v = fields(&each(0.5.into())[0]);
        v["type"] = "rough3d".into();
        assert!(driven(&op(v), &ball, 0.0).is_none());
    }

    #[test]
    fn the_slider_with_a_profile_sets_the_feed_and_is_finer_on_the_tip() {
        // (worse at the tip, graded 4 at best at the fastest feed)
        let p = test(|c, r| {
            let g = usual(c, r);
            DomeGrades {
                top: Some(g.saturating_sub(1).max(1)),
                floor: Some(g.saturating_sub(1).max(1)),
                ..DomeGrades::all(g)
            }
        })
        .derive()
        .unwrap();
        let mut ball = Tool::new(1, "ball", ToolShape::Ball { diameter: 3.175 });
        ball.finish = Some(Box::new(p.clone()));
        for k in 0..=10 {
            let at = k as f64 / 10.0;
            let pt = p.point(at, 1.5875);
            let all = each(at.into());
            for o in &all {
                let d = driven(o, &ball, 12000.0).unwrap().unwrap();
                let feed = fields(&d)["feed"].as_f64().unwrap();
                assert!((feed - p.feed_for(pt.feed, 400.0, 12000.0)).abs() < 1e-9);
            }
            // the parallel finish cuts with its tip on flats, the wall finish never
            let raster = point_for(&all[0], &ball, at).unwrap();
            let wall = point_for(&all[5], &ball, at).unwrap();
            assert!((wall.cusp - pt.cusp).abs() < 1e-12);
            assert!((raster.cusp - pt.cusp * pt.tip).abs() < 1e-12);
            // a rotary parallel over the axis too; not with the tool off it in Y
            let mut off = all[3].clone();
            if let Operation::RotaryParallel(o) = &mut off {
                o.y_offset = 0.8;
            }
            let over = point_for(&all[3], &ball, at).unwrap();
            let off = point_for(&off, &ball, at).unwrap();
            assert!((over.cusp - raster.cusp).abs() < 1e-12);
            assert!((off.cusp - pt.cusp).abs() < 1e-12);
        }
        assert!(p.point(0.0, 1.5875).tip < 1.0, "{:?}", p.grades);
    }

    #[test]
    fn a_better_grade_at_a_coarser_scallop_is_evened_out() {
        // (the third column read better than the second)
        let t = test(|c, _| DomeGrades::all([5, 3, 4, 2][c]));
        let m = t.monotone(false, &|d| d.flank());
        for r in &m {
            assert!(r.windows(2).all(|w| w[1] <= w[0]), "{m:?}");
            assert_eq!((r[1], r[2]), (3.5, 3.5));
        }
        t.derive().unwrap().validate().unwrap();
    }

    #[test]
    fn a_grade_never_reached_has_no_tick_and_no_dome_graded_no_profile() {
        let p = test(|c, _| DomeGrades::all([4, 4, 3, 2][c]))
            .derive()
            .unwrap();
        assert_eq!(p.ticks().iter().map(|t| t.1).collect::<Vec<_>>(), [4, 3]);
        assert_eq!(p.point(0.0, 1.5875).grade, 4);
        assert_eq!(p.point(1.0, 1.5875).grade, 3);
        // nothing good enough: no grade promised, as slow as was tested
        let p = test(|_, _| DomeGrades::all(1)).derive().unwrap();
        assert!(p.grades.is_empty() && p.ticks().is_empty());
        assert_eq!(
            (p.point(0.5, 1.5875).grade, p.point(0.5, 1.5875).feed),
            (0, 0.6)
        );
        p.validate().unwrap();
        assert!(test(|_, _| DomeGrades::default()).derive().is_err());
    }

    #[test]
    fn the_tip_the_sides_and_measured_scallops() {
        let p = test(|c, r| {
            let g = usual(c, r);
            DomeGrades {
                top: Some(g.saturating_sub(1).max(1)),
                floor: Some(g.saturating_sub(1).max(1)),
                sides: Some(g.saturating_sub(2).max(1)),
                measured: Some([0.004, 0.01, 0.02, 0.04][c]),
                ..DomeGrades::all(g)
            }
        })
        .derive()
        .unwrap();
        assert!((p.scallop_factor - 2.0).abs() < 1e-9);
        assert!((4.0..=20.0).contains(&p.tip_slope), "{}", p.tip_slope);
        assert!(p.steep_split < DEFAULT_SPLIT && p.steep_split >= 45.0);
        // the tip finer for the same grade
        assert!(p.grades.iter().any(|g| g.tip < 0.9), "{:?}", p.grades);
        // splits typed by hand stay
        assert_eq!(p.splits(20.0, 70.0), (20.0, 70.0));
        assert_eq!(p.splits(35.0, 55.0).1, p.steep_split);
    }

    #[test]
    fn one_dome_graded_is_enough_the_rest_from_the_defaults() {
        let mut t = test(|_, _| DomeGrades::default());
        t.grades[5] = DomeGrades::all(5);
        let p = t.derive().unwrap();
        p.validate().unwrap();
        assert_eq!(p.grades[0].grade, 5);
        assert!(p.ticks().len() >= 2);
    }

    #[test]
    fn the_feed_never_passes_what_was_tested() {
        let p = test(|c, r| DomeGrades::all(usual(c, r))).derive().unwrap();
        assert_eq!(p.feed_for(1.5, 300.0, 12000.0), 450.0);
        assert_eq!(p.feed_for(1.5, 5000.0, 12000.0), 600.0);
        assert_eq!(p.feed_for(1.0, 5000.0, 6000.0), 200.0);
    }

    /// The block of domes and dishes, 2 x 2 of each: 5 and 3 along the scallops, the dishes'
    /// grades `worse`, one worse at the faster feed.
    fn plate(worse: u8) -> FinishTest {
        FinishTest {
            scallops: vec![0.005, 0.02],
            feeds: vec![1.0, 1.5],
            dishes: true,
            grades: (0..8)
                .map(|k| {
                    let dish = if k >= 4 { worse } else { 0 };
                    let g = [5u8, 3][k % 2] - u8::from(k % 4 >= 2);
                    DomeGrades::all(g.saturating_sub(dish).max(1))
                })
                .collect(),
            ..test(|_, _| DomeGrades::default())
        }
    }

    #[test]
    fn the_dishes_grades_are_the_hollows() {
        let p = plate(0).derive().unwrap();
        p.validate().unwrap();
        let h = p.hollow.clone().unwrap();
        // graded the same, the dishes were cut with coarser cusps: that much more is allowed
        let (d, b) = (5.0 / (5.0 + 3.175 / 2.0), 5.0 / (5.0 - 3.175 / 2.0));
        assert!((h[0].scallop / p.grades[0].scallop - b / d).abs() < 1e-3);
        let at = p.point(0.5, 1.5875);
        assert!(at.hollow > 1.0 && at.hollow_grade == at.grade, "{at:?}");
        // never past what that grade allows there, at any place of the slider
        for k in 0..=50 {
            let at = p.point(k as f64 / 50.0, 1.5875);
            if let Some(g) = h.iter().find(|g| g.grade == at.hollow_grade) {
                assert!(
                    at.cusp * at.hollow <= g.scallop * (1.0 + 1e-6),
                    "{at:?} {g:?}"
                );
                assert!(at.feed <= g.feed + 1e-9);
            }
        }
        // the slider's best end is finer than the test, its grades each with a stretch
        assert!(p.best < p.grades[0].scallop);
        assert_eq!(p.ticks()[0], (0.0, 5));
        assert!(p.ticks()[1].0 > 0.2, "{:?}", p.ticks());
        // the dishes graded worse: finer there, or said lower
        let w = plate(1).derive().unwrap();
        w.validate().unwrap();
        let (a, b) = (p.point(0.0, 1.5875), w.point(0.0, 1.5875));
        assert_eq!((a.grade, a.hollow_grade), (5, 5));
        assert_eq!((b.grade, b.hollow_grade), (5, 4));
        assert_eq!(b.cusp, a.cusp, "the domes' own grades are as they were");
        // the domes' feet graded two worse: half the feed along corners
        let mut f = plate(0);
        for d in &mut f.grades[..4] {
            d.fillet = d.uphill.map(|g| g.saturating_sub(2).max(1));
        }
        let f = f.derive().unwrap();
        assert!((0.4..0.65).contains(&f.corner_feed), "{}", f.corner_feed);
        assert_eq!(p.corner_feed, 1.0);
        // none good enough in the dishes
        let n = plate(4).derive().unwrap();
        assert_eq!(n.point(0.5, 1.5875).hollow_grade, 0);
        n.validate().unwrap();
        // the dishes not graded: as everywhere
        let mut t = plate(0);
        t.grades.truncate(4);
        let o = t.derive().unwrap();
        assert!(o.hollow.is_none() && o.point(0.5, 1.5875).hollow == 1.0);
    }

    #[test]
    fn a_profile_saved_before_there_were_dishes_is_read_as_it_was() {
        let p = test(|c, r| DomeGrades::all(usual(c, r))).derive().unwrap();
        let mut v = serde_json::to_value(&p).unwrap();
        assert!(v.get("hollow").is_none() && v["test"].get("dishes").is_none());
        // (as an older marcam wrote it: no such fields)
        v.as_object_mut().unwrap().remove("hollow");
        let back: FinishProfile = serde_json::from_value(v).unwrap();
        back.validate().unwrap();
        assert_eq!(back, p);
        assert_eq!(back.point(0.4, 1.5875).hollow, 1.0);
        // graded again: the same test
        assert_eq!(back.test.derive().unwrap(), p);
    }

    #[test]
    fn a_test_cut_by_adaptive_finishing_is_taken_at_its_own_scallops() {
        let t = FinishTest {
            scallops: vec![0.004, 0.01],
            feeds: vec![1.0, 1.3],
            adaptive: true,
            dishes: true,
            grades: (0..8)
                .map(|k| DomeGrades::all([5u8, 4][k % 2] - u8::from(k % 4 >= 2)))
                .collect(),
            ..test(|_, _| DomeGrades::default())
        };
        let p = t.derive().unwrap();
        p.validate().unwrap();
        // grade 5 to the finer column, 4 to the coarser, as the slider says them (the real
        // scallop), the same in hollows
        assert!((p.grades[0].scallop * af::SCALLOP_FACTOR - 0.004).abs() < 1e-5);
        assert!((p.grades[1].scallop * af::SCALLOP_FACTOR - 0.01).abs() < 1e-5);
        assert_eq!(p.hollow.as_ref().unwrap()[0].scallop, p.grades[0].scallop);
        assert_eq!(p.steep_split, DEFAULT_SPLIT);
        let at = p.point(p.ticks()[1].0, 1.5875);
        assert!((at.scallop - 0.004).abs() < 1e-4, "{at:?}");
        // the stock setting (the middle of the two) is between: grade 4
        let stock = af::target_scallop(0.5);
        assert!((stock - (0.004f64 * 0.01).sqrt()).abs() < 1e-5);
        // a scallop measured as aimed for: the usual factor
        let mut m = t.clone();
        m.grades[0].measured = Some(0.004);
        assert!((m.derive().unwrap().scallop_factor - af::SCALLOP_FACTOR).abs() < 1e-3);
        // out of the slider's range: refused
        let mut b = t;
        b.scallops[1] = 0.05;
        assert!(b.derive().unwrap_err().contains("0.02"));
    }
}
