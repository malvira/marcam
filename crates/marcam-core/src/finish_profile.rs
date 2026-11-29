//! Finish calibration: the finish test's layout and the grades read off it, the finish profile
//! they give a tool in a material, and what that profile says at each place of the finish
//! slider. A profile lives with its tool in the tool library, one for each material.
//!
//! The test is the dome grid ([`crate::finish_test`]): a column of domes for each scallop, a row
//! for each feed, every dome cut by plain one-way parallel passes along X. Each is graded by eye,
//! 5 (no lines visible) to 1 (chatter, tearing or gouges), in five zones.
//!
//! What is derived is kept monotone (a coarser scallop or a faster feed is never better) and
//! never goes past what was tested; what the grades don't say stays at the defaults.

use crate::det::Det;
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

/// The zones of a dome: its name, and where.
pub const ZONES: [(&str, &str); 5] = [
    ("top", "Top"),
    ("uphill", "Uphill flank"),
    ("downhill", "Downhill flank"),
    ("sides", "Side flanks"),
    ("floor", "Floor beside it"),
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
            measured: None,
        }
    }
    fn flank(&self) -> Option<f64> {
        match (self.uphill, self.downhill) {
            (Some(a), Some(b)) => Some(a.min(b) as f64),
            (a, b) => a.or(b).map(f64::from),
        }
    }
    fn tip(&self) -> Option<f64> {
        match (self.top, self.floor) {
            (Some(a), Some(b)) => Some(a.min(b) as f64),
            (a, b) => a.or(b).map(f64::from),
        }
    }
}

/// A finish test: its settings (a column of domes for each scallop, a row for each feed) and
/// the grades read off it, row by row (the first row first, its columns in order).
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
        if self.grades.len() > self.scallops.len() * self.feeds.len() {
            return e("more domes graded than it has");
        }
        for d in &self.grades {
            let all = [d.top, d.uphill, d.downhill, d.sides, d.floor];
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
            .filter(|d| d.flank().is_some() || d.tip().is_some())
            .count()
    }

    fn dome(&self, col: usize, row: usize) -> DomeGrades {
        self.grades
            .get(row * self.scallops.len() + col)
            .copied()
            .unwrap_or_default()
    }

    /// The grades of `of`, a row of the test each, made monotone: never better with a coarser
    /// scallop or a faster feed. A dome not graded takes the default profile's, between what
    /// the domes graded allow.
    fn monotone(&self, of: &dyn Fn(&DomeGrades) -> Option<f64>) -> Vec<Vec<f64>> {
        let (nc, nr) = (self.scallops.len(), self.feeds.len());
        let known = |c: usize, r: usize| of(&self.dome(c, r));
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

    /// A grade between the domes: straight between the feeds, and between the scallops by ratio.
    fn at(&self, m: &[Vec<f64>], scallop: f64, feed: f64) -> f64 {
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
        let (c, tc) = place(&self.scallops, scallop, true);
        let (r, tr) = place(&self.feeds, feed, false);
        let row = |r: usize| m[r][c] + (m[r][c + 1] - m[r][c]) * tc;
        row(r) + (row(r + 1) - row(r)) * tr
    }

    /// The finish profile these grades give.
    pub fn derive(&self) -> Result<FinishProfile, String> {
        self.validate()?;
        if self.graded() == 0 {
            return Err("finish test: no dome graded yet".into());
        }
        let flank = self.monotone(&|d| d.flank().or(d.tip()));
        let tip = self.monotone(&|d| d.tip().or(d.flank()));
        // (the flanks graded curve away under the passes: the cusp there is the flat's less
        // the dome's curvature)
        let curve = self.dome_radius / (self.dome_radius + self.radius);
        let (s0, s1) = (self.scallops[0], self.scallops[self.scallops.len() - 1]);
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
        let scallops = between(&self.scallops, &|t| s0 * (s1 / s0).dpowf(t));
        let feeds = between(&self.feeds, &|t| f0 + (f1 - f0) * t);
        // (round numbers, the same written and read again; never past what they stand for)
        let down = |v: f64, n: f64| (v * n + 1e-6).floor() / n;
        let mut grades: Vec<GradeLimit> = Vec::new();
        for g in [5u32, 4, 3] {
            let (ms, mf) = grades
                .last()
                .map_or((s0, f0), |l| (l.scallop / curve, l.feed));
            // the quickest scallop and feed (the stepover is the scallop's root) that still
            // give the grade, no finer and no slower than a better grade's
            let mut best: Option<(f64, f64, f64)> = None;
            for &s in &scallops {
                if s < ms * (1.0 - 1e-9) {
                    continue;
                }
                for &f in &feeds {
                    if f < mf - 1e-9 || self.at(&flank, s, f) < g as f64 - 1e-6 {
                        continue;
                    }
                    let quick = s.sqrt() * f;
                    if best.is_none_or(|b| quick > b.0 + 1e-12) {
                        best = Some((quick, s, f));
                    }
                }
            }
            // (none quicker: the better grade's own)
            let found = best
                .map(|b| (b.1, b.2))
                .or(grades.last().map(|l| (l.scallop / curve, l.feed)));
            let Some((s, f)) = found else { continue };
            // how much finer the tip's own zone must be for the same grade
            let fine = (0..=STEPS)
                .map(|i| s * (s0 / s).dpowf(i as f64 / STEPS as f64))
                .find(|&t| self.at(&tip, t, f) >= g as f64 - 1e-6);
            grades.push(GradeLimit {
                grade: g,
                scallop: down(s * curve, 1e7),
                feed: down(f, 1e3),
                tip: down(fine.map_or(0.3, |t| (t / s).clamp(0.3, 1.0)), 1e3),
            });
        }
        let mean = |v: Vec<f64>| (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
        let avg = |d: &DomeGrades| match (d.uphill, d.downhill) {
            (Some(a), Some(b)) => Some(0.5 * (a as f64 + b as f64)),
            (a, b) => a.or(b).map(f64::from),
        };
        // the tip's zone: as wide as it is worse
        let worse = mean(
            self.grades
                .iter()
                .filter_map(|d| Some(avg(d)? - d.tip()?))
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
                .filter_map(|d| Some(avg(d)? - d.sides? as f64))
                .collect(),
        );
        let steep_split = side.map_or(DEFAULT_SPLIT, |d| (65.0 - 10.0 * d).clamp(45.0, 65.0));
        // measured scallops against the ones asked for (the middle one)
        let nc = self.scallops.len();
        let mut ratios: Vec<f64> = self
            .grades
            .iter()
            .enumerate()
            .filter_map(|(k, d)| Some(d.measured? / self.scallops[k % nc]))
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
            best: down(s0 * curve, 1e7),
            grades,
            tip_slope: down(tip_slope, 10.0),
            steep_split: down(steep_split, 10.0),
            test: self.clone(),
        })
    }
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
    /// The finest cusp tested (mm, on the surface).
    pub best: f64,
    /// The grades it reaches, the best first (none: not even the lowest, 3).
    pub grades: Vec<GradeLimit>,
    /// Below this slope the tip's share applies (degrees; 0: nowhere).
    pub tip_slope: f64,
    /// Levels from this slope on (degrees).
    pub steep_split: f64,
    /// The test it came from (to be graded again).
    pub test: FinishTest,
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
    }
}

impl FinishProfile {
    pub fn validate(&self) -> Result<(), String> {
        self.test.validate()?;
        let ok = self.scallop_factor > 0.0
            && self.feed > 0.0
            && self.best > 0.0
            && (0.0..=45.0).contains(&self.tip_slope)
            && (0.0..=90.0).contains(&self.steep_split)
            && self
                .grades
                .iter()
                .all(|g| g.scallop > 0.0 && g.feed > 0.0 && g.tip > 0.0 && g.tip <= 1.0)
            && self
                .grades
                .windows(2)
                .all(|w| w[1].grade < w[0].grade && w[1].scallop >= w[0].scallop - 1e-12);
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
        SliderPoint {
            at,
            grade: g.map_or(0, |g| g.grade),
            cusp,
            scallop: cusp * self.scallop_factor,
            stepover: af::spacing(cusp, radius),
            feed: row.map_or(self.test.feeds[0], |g| g.feed),
            tip: row.map_or(0.3, |g| g.tip),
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

/// The profile for `material` among a tool's (by name, as cutting data is matched).
pub fn pick<'a>(
    profiles: &'a [FinishProfile],
    material: Option<&str>,
) -> Option<&'a FinishProfile> {
    let want = crate::profiles::material_key(material?);
    if want.is_empty() {
        return None;
    }
    profiles
        .iter()
        .find(|p| crate::profiles::material_key(&p.material) == want)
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

    #[test]
    fn a_better_grade_at_a_coarser_scallop_is_evened_out() {
        // (the third column read better than the second)
        let t = test(|c, _| DomeGrades::all([5, 3, 4, 2][c]));
        let m = t.monotone(&|d| d.flank());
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
}
