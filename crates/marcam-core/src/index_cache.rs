//! Drop-cutter indexes made once and shared while a plan runs.
//!
//! Building a drop-cutter's index over a fine mesh takes about a second (Mar's 355,710-triangle
//! impeller) and an indexed roughing, the operations of a vise setup and the gouge check after
//! them each made the same one again: per angle twice in the roughing, once more per angle in
//! the gouge check, once per operation on a vise. Inside a [`scope`] (planning, its checks and
//! posting: one `plan_and_post`) each index asked for is kept, keyed by everything it is made
//! from: the kind of index, the mesh's triangles (a fingerprint of their every bit), the cutter,
//! the angle the mesh is turned to and how far off the axis it reaches. A changed mesh, cutter or
//! angle is a different key, so it is never handed an index made for another. The index is the
//! same whether made now or kept (its making reads nothing else), so toolpaths and G-code are
//! bit-identical with the cache on or off.
//!
//! What is kept is bounded ([`CAP_BYTES`]: tens of megabytes an index on a fine mesh, and the
//! browser's memory, once grown, never shrinks): the first ones asked for are kept, and one that
//! does not fit any more is made, used and let go as before (with every angle asked for in turn,
//! dropping the oldest would keep none that is asked for again). Everything is let go when the
//! outermost scope ends. Outside a scope (and on other threads) nothing is kept.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::dropcutter::{Cutter, DropCutter, OffsetDrop};
use crate::mesh::Mesh;
use crate::strategy::three_axis::DropCutter3;

/// Most bytes of indexes kept at once (natively; in the browser less, its memory being the
/// tab's): five of the impeller's turned indexes, and the rotary ones beside them, fit.
#[cfg(not(target_arch = "wasm32"))]
pub const CAP_BYTES: usize = 1 << 30;
#[cfg(target_arch = "wasm32")]
pub const CAP_BYTES: usize = 512 << 20;

/// What an index is made from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Key {
    kind: u8,
    mesh: [u64; 2],
    tris: usize,
    cutter: [u64; 4],
    /// The angle the mesh is turned to ([`Mesh::rotated_x`]), its bits; None: as given.
    angle: Option<u64>,
    /// How far off the axis it reaches (rotary), its bits.
    reach: u64,
}

struct Kept {
    key: Key,
    index: Rc<dyn Any>,
}

#[derive(Default)]
struct Store {
    kept: Vec<Kept>,
    bytes: usize,
}

/// Indexes reused / made since the last [`take_counts`] (in a scope).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub reused: usize,
    pub made: usize,
}

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    static STORE: RefCell<Store> = RefCell::new(Store::default());
    static OFF: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Cell<Counts> = const { Cell::new(Counts { reused: 0, made: 0 }) };
}

/// Indexes kept while it lives (on this thread). Scopes nest: the outermost one's end lets
/// everything go.
pub struct Scope(());

/// Start keeping indexes until the returned scope (and every one around it) ends.
pub fn scope() -> Scope {
    DEPTH.with(|d| d.set(d.get() + 1));
    Scope(())
}

impl Drop for Scope {
    fn drop(&mut self) {
        let left = DEPTH.with(|d| {
            let v = d.get().saturating_sub(1);
            d.set(v);
            v
        });
        if left == 0 {
            STORE.with(|s| *s.borrow_mut() = Store::default());
        }
    }
}

/// Turn the cache off (or on again) on this thread: every index made afresh (tests compare
/// the two).
pub fn set_enabled(on: bool) {
    OFF.with(|o| o.set(!on));
    if !on {
        STORE.with(|s| *s.borrow_mut() = Store::default());
    }
}

/// Reused / made since the last call (counted in a scope only), and reset.
pub fn take_counts() -> Counts {
    COUNTS.with(|c| c.replace(Counts::default()))
}

/// Bytes of indexes kept now.
pub fn kept_bytes() -> usize {
    STORE.with(|s| s.borrow().bytes)
}

/// A fingerprint of a mesh's triangles: every coordinate's bits, two independent 64-bit lanes.
pub(crate) fn fingerprint(mesh: &Mesh) -> [u64; 2] {
    #[inline]
    fn mix(a: u64, b: u64) -> u64 {
        let m = (a as u128).wrapping_mul(b as u128);
        (m as u64) ^ ((m >> 64) as u64)
    }
    const K: [u64; 4] = [
        0xa076_1d64_78bd_642f,
        0xe703_7ed1_a0b4_28db,
        0x8ebc_6af0_9c88_c6e3,
        0x5899_65cc_7537_4cc3,
    ];
    let (mut h1, mut h2) = (K[0] ^ mesh.triangles.len() as u64, K[1]);
    for t in &mesh.triangles {
        for p in t {
            for c in p {
                let v = c.to_bits();
                h1 = mix(h1 ^ v, K[2]);
                h2 = mix(h2.rotate_left(23) ^ v, K[3]) ^ h2;
            }
        }
    }
    [h1, h2]
}

fn cutter_bits(c: Cutter) -> [u64; 4] {
    match c {
        Cutter::Flat { radius } => [0, radius.to_bits(), 0, 0],
        Cutter::Ball { radius } => [1, radius.to_bits(), 0, 0],
        Cutter::Cone { radius, half_angle } => [2, radius.to_bits(), half_angle.to_bits(), 0],
        Cutter::Bull { radius, corner } => [4, radius.to_bits(), corner.to_bits(), 0],
        Cutter::TaperedBall {
            tip_radius,
            half_angle,
            radius,
        } => [
            3,
            radius.to_bits(),
            half_angle.to_bits(),
            tip_radius.to_bits(),
        ],
    }
}

fn active() -> bool {
    DEPTH.with(|d| d.get()) > 0 && !OFF.with(|o| o.get())
}

/// The index `key` names: kept, or made by `make` (and kept when it fits).
fn get<T: 'static>(
    key: impl FnOnce() -> Key,
    make: impl FnOnce() -> T,
    bytes: impl FnOnce(&T) -> usize,
) -> Rc<T> {
    if !active() {
        return Rc::new(make());
    }
    let key = key();
    let found = STORE.with(|s| {
        s.borrow()
            .kept
            .iter()
            .find(|k| k.key == key)
            .and_then(|k| k.index.clone().downcast::<T>().ok())
    });
    if let Some(index) = found {
        COUNTS.with(|c| {
            let mut v = c.get();
            v.reused += 1;
            c.set(v)
        });
        return index;
    }
    let index = Rc::new(make());
    COUNTS.with(|c| {
        let mut v = c.get();
        v.made += 1;
        c.set(v)
    });
    let n = bytes(&index);
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        if s.bytes + n <= CAP_BYTES {
            s.bytes += n;
            s.kept.push(Kept {
                key,
                index: index.clone(),
            });
        }
    });
    index
}

/// [`DropCutter3::new`] over `mesh`, turned first to `angle` ([`Mesh::rotated_x`]) when given.
pub fn dc3(mesh: &Mesh, angle: Option<f64>, cutter: Cutter) -> Rc<DropCutter3> {
    get(
        || Key {
            kind: 0,
            mesh: fingerprint(mesh),
            tris: mesh.triangles.len(),
            cutter: cutter_bits(cutter),
            angle: angle.map(f64::to_bits),
            reach: 0,
        },
        || match angle {
            Some(a) => DropCutter3::new(&mesh.rotated_x(a), cutter),
            None => DropCutter3::new(mesh, cutter),
        },
        DropCutter3::heap_bytes,
    )
}

/// [`DropCutter::reaching`] (`reach` 0: [`DropCutter::new`]).
pub fn rotary(mesh: &Mesh, cutter: Cutter, reach: f64) -> Rc<DropCutter> {
    get(
        || Key {
            kind: 1,
            mesh: fingerprint(mesh),
            tris: mesh.triangles.len(),
            cutter: cutter_bits(cutter),
            angle: None,
            reach: reach.abs().to_bits(),
        },
        || DropCutter::reaching(mesh, cutter, reach),
        DropCutter::heap_bytes,
    )
}

/// [`OffsetDrop::new`].
pub fn offset(mesh: &Mesh, cutter: Cutter) -> Rc<OffsetDrop> {
    get(
        || Key {
            kind: 2,
            mesh: fingerprint(mesh),
            tris: mesh.triangles.len(),
            cutter: cutter_bits(cutter),
            angle: None,
            reach: 0,
        },
        || OffsetDrop::new(mesh, cutter),
        OffsetDrop::heap_bytes,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri_mesh(dz: f64) -> Mesh {
        Mesh {
            triangles: vec![
                [[0.0, 0.0, 1.0 + dz], [10.0, 0.0, 1.0], [0.0, 10.0, 2.0]],
                [[10.0, 0.0, 1.0], [10.0, 10.0, 3.0], [0.0, 10.0, 2.0]],
            ],
            ..Default::default()
        }
    }

    #[test]
    fn kept_in_a_scope_only_and_by_every_input() {
        let (m, c) = (tri_mesh(0.0), Cutter::Ball { radius: 1.0 });
        // outside a scope: made each time
        assert!(!Rc::ptr_eq(&dc3(&m, None, c), &dc3(&m, None, c)));
        let s = scope();
        take_counts();
        let a = dc3(&m, Some(30.0), c);
        assert!(Rc::ptr_eq(&a, &dc3(&m, Some(30.0), c)));
        assert!(Rc::ptr_eq(&a, &dc3(&tri_mesh(0.0), Some(30.0), c)));
        // anything else it is made from: another index
        assert!(!Rc::ptr_eq(&a, &dc3(&m, Some(30.001), c)));
        assert!(!Rc::ptr_eq(&a, &dc3(&m, None, c)));
        assert!(!Rc::ptr_eq(
            &a,
            &dc3(&m, Some(30.0), Cutter::Flat { radius: 1.0 })
        ));
        assert!(!Rc::ptr_eq(
            &a,
            &dc3(&m, Some(30.0), Cutter::Ball { radius: 1.01 })
        ));
        // (one bit of one coordinate)
        let mut m2 = tri_mesh(0.0);
        m2.triangles[1][2][0] = f64::from_bits(m2.triangles[1][2][0].to_bits() + 1);
        assert!(!Rc::ptr_eq(&a, &dc3(&m2, Some(30.0), c)));
        assert!(!Rc::ptr_eq(&a, &dc3(&tri_mesh(1e-9), Some(30.0), c)));
        let r = rotary(&m, c, 0.0);
        assert!(Rc::ptr_eq(&r, &rotary(&m, c, 0.0)));
        assert!(!Rc::ptr_eq(&r, &rotary(&m, c, 0.5)));
        let o = offset(&m, c);
        assert!(Rc::ptr_eq(&o, &offset(&m, c)));
        assert_eq!(
            take_counts(),
            Counts {
                reused: 4,
                made: 10
            }
        );
        assert!(kept_bytes() > 0);
        {
            // (nested: the same store)
            let _inner = scope();
            assert!(Rc::ptr_eq(&a, &dc3(&m, Some(30.0), c)));
        }
        assert!(kept_bytes() > 0);
        drop(s);
        assert_eq!(kept_bytes(), 0);
        // off: made each time, in a scope too
        let _s = scope();
        set_enabled(false);
        assert!(!Rc::ptr_eq(&dc3(&m, None, c), &dc3(&m, None, c)));
        set_enabled(true);
        assert!(Rc::ptr_eq(&dc3(&m, None, c), &dc3(&m, None, c)));
    }

    #[test]
    fn the_same_answers_kept_or_made() {
        let (m, c) = (tri_mesh(0.0), Cutter::Ball { radius: 1.5 });
        let fresh = DropCutter3::new(&m.rotated_x(20.0), c);
        let _s = scope();
        let _ = dc3(&m, Some(20.0), c);
        let kept = dc3(&m, Some(20.0), c);
        for i in -5..15 {
            for j in -5..15 {
                let (x, y) = (i as f64 * 0.7, j as f64 * 0.7);
                assert_eq!(
                    fresh.z_at(x, y, -1e9).to_bits(),
                    kept.z_at(x, y, -1e9).to_bits()
                );
            }
        }
    }
}
