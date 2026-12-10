//! (survey item 40) A surface's roughness from a finish's tool, stepover and feed: the scallop
//! between passes (h) and the feed marks along them (fz^2 / 8 R for a round tip), Rz about
//! their sum, Ra about 0.257 Rz (a cusp profile's mean). Estimates, not measurements: the
//! factor is the published one for ball-end cusps, not yet calibrated on a cut plate here.

use crate::dropcutter::Cutter;
use serde::Serialize;

/// Ra over Rz for a train of round cusps.
pub const RA_PER_RZ: f64 = 0.257;
/// Flutes counted when the tool's are not known.
pub const FLUTES: f64 = 2.0;

/// The estimate, in microns.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Roughness {
    pub scallop_um: f64,
    pub feed_mark_um: f64,
    pub rz_um: f64,
    pub ra_um: f64,
}

/// The scallop height (mm) a `stepover` leaves on a flat floor: the inverse of
/// [`Cutter::scallop_width`]. None: a flat tool (no scallop on a floor).
pub fn scallop_of(c: &Cutter, stepover: f64) -> Option<f64> {
    c.scallop_width(1e-6)?;
    // (the width grows with the height: halve the bracket)
    let (mut lo, mut hi) = (0.0f64, c.radius().max(1e-3));
    if c.scallop_width(hi).unwrap_or(0.0) < stepover {
        return Some(hi);
    }
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if c.scallop_width(mid).unwrap_or(0.0) < stepover {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

/// The feed marks' height (mm) along a pass: fz^2 / 8 R of the tip's radius. Zero for a cone's
/// point and a flat tool's corner (their marks are not round: not estimated).
pub fn feed_mark(c: &Cutter, fz: f64) -> f64 {
    let r = match *c {
        Cutter::Ball { radius } => radius,
        Cutter::TaperedBall { tip_radius, .. } => tip_radius,
        _ => return 0.0,
    };
    if r <= 0.0 {
        return 0.0;
    }
    fz * fz / (8.0 * r)
}

/// The roughness of a finish `stepover` apart fed `fz` a tooth. None: a flat tool.
pub fn roughness(c: &Cutter, stepover: f64, fz: f64) -> Option<Roughness> {
    let h = scallop_of(c, stepover)?;
    let f = feed_mark(c, fz);
    let rz = h + f;
    Some(Roughness {
        scallop_um: h * 1000.0,
        feed_mark_um: f * 1000.0,
        rz_um: rz * 1000.0,
        ra_um: RA_PER_RZ * rz * 1000.0,
    })
}

/// The scallop height (mm) that gives `ra_um` with the feed marks of `fz`: Rz from Ra, less the
/// feed marks. None: the feed marks alone are rougher (feed slower), or a flat tool.
pub fn scallop_for_ra(c: &Cutter, ra_um: f64, fz: f64) -> Option<f64> {
    c.scallop_width(1e-6)?;
    let rz = ra_um / 1000.0 / RA_PER_RZ;
    let h = rz - feed_mark(c, fz);
    (h > 1e-6).then_some(h)
}

/// The feed per tooth of `feed` (mm/min) at `rpm`, [`FLUTES`] flutes.
pub fn feed_per_tooth(feed: f64, rpm: f64) -> f64 {
    if rpm <= 0.0 {
        0.0
    } else {
        feed / (rpm * FLUTES)
    }
}
