//! Seeded fuzzing of the readers of files someone else wrote: the zip reader (`archive.rs`: 3MF,
//! tool libraries, design archives), the `.marcam` bundle (`project_file::read_bundle`), meshes
//! (`Mesh::from_bytes`: binary and ASCII STL, 3MF, several part files together) and G-code
//! (`gcode_in::read`).
//!
//! Each reader is given random bytes and mutations of small valid files (bits flipped, cut
//! short, pieces removed, repeated, spliced in from elsewhere, length fields set to huge
//! values, for G-code also words and numbers put in). A case fails on a panic, on a time over
//! its limit, or on memory over its limit (the bytes held at once, counted by this test's
//! allocator: a few KB that say they are 4 GiB must be an error, not 4 GiB). An `Err` that says
//! what is wrong is fine. G-code read twice is the same program, every warning and error names
//! a line of the program, and nothing is read from `unread_from` on.
//!
//! The cases are fixed (the same on every run and machine). More of them, and one replayed:
//!
//!   MARCAM_READER_FUZZ_CASES=200000 cargo test --release -p marcam-core --test reader_fuzz
//!   MARCAM_READER_FUZZ_SEED=1234 cargo test --release -p marcam-core --test reader_fuzz gcode -- --nocapture
//!
//! A failing case says its seed and its input, made smaller first (in hex; a long one is written
//! to the target folder's `tmp/reader-fuzz/`).

use marcam::gcode_in::{self, Frame};
use marcam::{archive, project_file, Mesh};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ memory: bytes held, per thread

/// Counts what each thread holds (the tests run side by side, each reader on its own thread).
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn held(by: isize) {
    let _ = HELD.try_with(|h| {
        let now = h.get() + by;
        h.set(now);
        let _ = PEAK.try_with(|p| p.set(p.get().max(now)));
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            held(l.size() as isize);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            held(l.size() as isize);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        held(-(l.size() as isize));
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            held(new as isize - l.size() as isize);
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// The most bytes `f` held at once, over what was held when it started.
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.with(Cell::get);
    PEAK.with(|p| p.set(before));
    let out = f();
    let peak = PEAK.with(Cell::get) - before;
    (out, peak.max(0) as usize)
}

// ------------------------------------------------------------------ limits

/// The most a case may hold at once: its input is some KB (64 KiB at most). A zip entry reserves
/// 16 MiB at most while it is unpacked (`archive.rs`; given back once it is), one at a time.
const MAX_HELD: usize = 128 << 20;

/// The longest a case may take (they take microseconds; a debug build on a busy machine is
/// allowed for).
const MAX_TIME: Duration = Duration::from_secs(10);

/// A case that has not come back after this long is a hang: the test process is ended, with
/// the case named.
const HANG: Duration = Duration::from_secs(120);

/// The longest input made.
const MAX_INPUT: usize = 64 << 10;

// ------------------------------------------------------------------ random numbers (xorshift64*)

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        // (splitmix: seeds 0, 1, 2 ... give unrelated streams)
        let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Rng((z ^ (z >> 31)) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    /// 0..n (0 when n is 0).
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() >> 11) as usize % n
        }
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
    /// A length: mostly short, now and then long.
    fn len(&mut self, most: usize) -> usize {
        match self.below(4) {
            0 => self.below(8),
            1 => self.below(64),
            2 => self.below(512.min(most) + 1),
            _ => self.below(most + 1),
        }
    }
}

// ------------------------------------------------------------------ mutations

/// Sizes and offsets a crafted file lies with.
const HUGE: &[u32] = &[
    0xffff_ffff,
    0xffff_fffe,
    0x8000_0000,
    0x7fff_ffff,
    0x4000_0001,
    0x4000_0000,
    0x3fff_ffff,
    0x0100_0000,
    0x0001_0000,
    0xffff,
    0x8000,
    0x7fff,
    0x100,
    0xff,
    1,
    0,
];

fn put(d: &mut [u8], at: usize, v: u32, wide: bool) {
    let b = v.to_le_bytes();
    let n = if wide { 4 } else { 2 };
    if let Some(s) = d.get_mut(at..at + n) {
        s.copy_from_slice(&b[..n]);
    }
}

/// One change to `d`: `other` is another valid file to take pieces from.
fn mutate_once(rng: &mut Rng, d: &mut Vec<u8>, other: &[u8]) {
    let n = d.len();
    match rng.below(13) {
        // bits flipped
        0 | 1 => {
            for _ in 0..1 + rng.below(8) {
                if n > 0 {
                    let i = rng.below(n);
                    d[i] ^= 1 << rng.below(8);
                }
            }
        }
        // a byte set
        2 => {
            if n > 0 {
                let i = rng.below(n);
                d[i] = *rng.pick(&[0, 1, 0x7f, 0x80, 0xff, b'P', b'K', b'\n', b' ']);
            }
        }
        // cut short
        3 => d.truncate(rng.below(n + 1)),
        // a piece removed
        4 => {
            let a = rng.below(n + 1);
            let b = (a + rng.len(n)).min(n);
            d.drain(a..b);
        }
        // a piece repeated
        5 => {
            let a = rng.below(n + 1);
            let b = (a + rng.len(n)).min(n);
            let piece = d[a..b].to_vec();
            let at = rng.below(n + 1);
            d.splice(at..at, piece);
        }
        // a piece of another file put in, or over what is there
        6 | 7 => {
            let a = rng.below(other.len() + 1);
            let b = (a + rng.len(other.len())).min(other.len());
            let at = rng.below(n + 1);
            let over = if rng.below(2) == 0 {
                at
            } else {
                (at + (b - a)).min(n)
            };
            d.splice(at..over, other[a..b].iter().copied());
        }
        // random bytes put in
        8 => {
            let k = rng.len(64);
            let piece = rng.bytes(k);
            let at = rng.below(n + 1);
            d.splice(at..at, piece);
        }
        // a 2- or 4-byte number anywhere set to a huge value
        9 | 10 => {
            let (v, wide) = (*rng.pick(HUGE), rng.below(2) == 0);
            let at = rng.below(n + 1);
            put(d, at, v, wide);
        }
        // a field of a zip record (after a "PK" signature) or of a file's start set to one
        _ => {
            let marks: Vec<usize> = (0..n.saturating_sub(1))
                .filter(|&i| d[i] == b'P' && d[i + 1] == b'K')
                .collect();
            let base = if marks.is_empty() || rng.below(8) == 0 {
                rng.below(n.min(96) + 1)
            } else {
                *rng.pick(&marks) + 4 + rng.below(44)
            };
            let (v, wide) = (*rng.pick(HUGE), rng.below(2) == 0);
            put(d, base, v, wide);
        }
    }
}

/// A valid file with one to four changes, `MAX_INPUT` long at most.
fn mutated(rng: &mut Rng, seeds: &[Vec<u8>]) -> Vec<u8> {
    let mut d = rng.pick(seeds).clone();
    let other = rng.pick(seeds).clone();
    for _ in 0..1 + rng.below(4) {
        mutate_once(rng, &mut d, &other);
    }
    d.truncate(MAX_INPUT);
    d
}

// ------------------------------------------------------------------ running a case

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn panic_text(e: Box<dyn std::any::Any + Send>) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "a panic with no message".into())
}

/// What is wrong with reading `input` (a panic, too long, too much held), if anything.
fn fault(check: &dyn Fn(&[u8]), input: &[u8]) -> Option<String> {
    let t = Instant::now();
    let (got, peak) = peak_of(|| catch_unwind(AssertUnwindSafe(|| check(input))));
    let took = t.elapsed();
    if let Err(e) = got {
        return Some(format!("panicked: {}", panic_text(e)));
    }
    if peak > MAX_HELD {
        return Some(format!(
            "held {} MiB at once (the limit: {} MiB) for {} bytes read",
            peak >> 20,
            MAX_HELD >> 20,
            input.len()
        ));
    }
    if took > MAX_TIME {
        return Some(format!("took {took:.1?} (the limit: {MAX_TIME:?})"));
    }
    None
}

/// `input` made smaller while reading it still panics: pieces removed, ever shorter ones.
fn smaller(check: &dyn Fn(&[u8]), input: &[u8]) -> Vec<u8> {
    let panics = |d: &[u8]| catch_unwind(AssertUnwindSafe(|| check(d))).is_err();
    let mut d = input.to_vec();
    let (mut piece, mut tries) = (d.len().div_ceil(2).max(1), 0);
    while piece > 0 && tries < 4000 {
        let mut at = 0;
        let mut cut = false;
        while at < d.len() && tries < 4000 {
            let mut t = d.clone();
            t.drain(at..(at + piece).min(d.len()));
            tries += 1;
            if panics(&t) {
                d = t;
                cut = true;
            } else {
                at += piece;
            }
        }
        if !cut || piece == 1 {
            piece /= 2;
        }
    }
    d
}

/// Ends the process when one case has run for `HANG` (a reader that never comes back would
/// otherwise hold the suite until its own time limit, with nothing said).
struct Watch {
    case: Arc<AtomicU64>,
    since: Arc<AtomicU64>,
    t0: Instant,
}

fn watch(reader: &'static str) -> Watch {
    let w = Watch {
        case: Arc::new(AtomicU64::new(u64::MAX)),
        since: Arc::new(AtomicU64::new(0)),
        t0: Instant::now(),
    };
    let (case, since, t0) = (w.case.clone(), w.since.clone(), w.t0);
    // (the thread ends with the watch: it then holds the last of `case`)
    std::thread::spawn(move || {
        while Arc::strong_count(&case) > 1 {
            std::thread::sleep(Duration::from_millis(200));
            let c = case.load(Ordering::Relaxed);
            let run = t0
                .elapsed()
                .as_secs()
                .saturating_sub(since.load(Ordering::Relaxed));
            if c != u64::MAX && run > HANG.as_secs() {
                eprintln!(
                    "reader fuzz: {reader} has not come back from case {c} after {run} s (a hang): \
                     MARCAM_READER_FUZZ_SEED={c} replays it"
                );
                std::process::abort();
            }
        }
    });
    w
}

impl Watch {
    fn start(&self, case: u64) {
        self.since
            .store(self.t0.elapsed().as_secs(), Ordering::Relaxed);
        self.case.store(case, Ordering::Relaxed);
    }
    fn done(&self) {
        self.case.store(u64::MAX, Ordering::Relaxed);
    }
}

fn env_u64(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|s| s.parse().ok())
}

/// `cases` cases of `reader` (MARCAM_READER_FUZZ_CASES: that many instead; MARCAM_READER_FUZZ_SEED:
/// that one only): case `k`'s input is `make`'s from a generator seeded with `k`.
fn fuzz(
    reader: &'static str,
    cases: u64,
    make: &dyn Fn(&mut Rng, u64) -> Vec<u8>,
    check: &dyn Fn(&[u8]),
) {
    let (from, to) = match env_u64("MARCAM_READER_FUZZ_SEED") {
        Some(s) => (s, s + 1),
        None => (0, env_u64("MARCAM_READER_FUZZ_CASES").unwrap_or(cases)),
    };
    let w = watch(reader);
    let t = Instant::now();
    for k in from..to {
        let input = make(&mut Rng::new(k), k);
        w.start(k);
        let wrong = fault(check, &input);
        w.done();
        if let Some(wrong) = wrong {
            fail(reader, &format!("case {k}"), check, &input, &wrong);
        }
    }
    eprintln!(
        "reader fuzz: {reader}: {} cases in {:.2?}",
        to - from,
        t.elapsed()
    );
}

/// One made-up file (not from the generator): the same limits.
fn directed(reader: &'static str, what: &str, input: &[u8], check: &dyn Fn(&[u8])) {
    let w = watch(reader);
    w.start(0);
    let wrong = fault(check, input);
    w.done();
    if let Some(wrong) = wrong {
        fail(reader, what, check, input, &wrong);
    }
}

fn fail(reader: &str, case: &str, check: &dyn Fn(&[u8]), input: &[u8], wrong: &str) -> ! {
    let small = if wrong.starts_with("panicked") {
        smaller(check, input)
    } else {
        input.to_vec()
    };
    let shown = if small.len() <= 400 {
        format!("input ({} bytes, hex): {}", small.len(), hex(&small))
    } else {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("reader-fuzz");
        let _ = std::fs::create_dir_all(&dir);
        let name: String = format!("{reader}-{case}.bin")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let f = dir.join(name);
        let _ = std::fs::write(&f, &small);
        format!("input ({} bytes) written to {}", small.len(), f.display())
    };
    panic!("reader fuzz: {reader}, {case}: {wrong}\n{shown}");
}

// ------------------------------------------------------------------ valid files to start from

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn file(p: &str) -> Vec<u8> {
    std::fs::read(root().join(p)).unwrap_or_else(|e| panic!("{p}: {e}"))
}

/// How an entry of a made zip is packed.
#[derive(Clone, Copy, PartialEq)]
enum Pack {
    Stored,
    Deflate,
    /// zstd (method 93, as Fusion's design archives): one raw block.
    Zstd,
}

fn pack(data: &[u8], how: Pack) -> (u16, Vec<u8>) {
    match how {
        Pack::Stored => (0, data.to_vec()),
        Pack::Deflate => {
            use std::io::Write;
            let mut e =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(data).unwrap();
            (8, e.finish().unwrap())
        }
        Pack::Zstd => {
            // magic, a frame header (single segment, the content's size in one byte), then one
            // last raw block
            assert!(data.len() < 256);
            let mut z = vec![0x28, 0xb5, 0x2f, 0xfd, 0x20, data.len() as u8];
            let head = ((data.len() as u32) << 3) | 1;
            z.extend_from_slice(&head.to_le_bytes()[..3]);
            z.extend_from_slice(data);
            (93, z)
        }
    }
}

/// A zip of `files` (CRCs left 0: the readers do not check them).
fn make_zip(files: &[(&str, &[u8], Pack)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data, how) in files {
        let (method, body) = pack(data, *how);
        let offset = out.len() as u32;
        let sizes = |v: &mut Vec<u8>| {
            v.extend_from_slice(&method.to_le_bytes());
            v.extend_from_slice(&[0; 8]); // time, date, crc
            v.extend_from_slice(&(body.len() as u32).to_le_bytes());
            v.extend_from_slice(&(data.len() as u32).to_le_bytes());
            v.extend_from_slice(&(name.len() as u16).to_le_bytes());
        };
        out.extend_from_slice(b"PK\x03\x04\x14\0\0\0");
        sizes(&mut out);
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&body);
        central.extend_from_slice(b"PK\x01\x02\x14\0\x14\0\0\0");
        sizes(&mut central);
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let cd = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

const MODEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <!-- a tetrahedron, and an assembly of two of it -->
 <resources>
  <object id="1" type="model"><mesh>
   <vertices>
    <vertex x="0" y="0" z="0"/><vertex x="10" y="0" z="0"/>
    <vertex x="0" y="10" z="0"/><vertex x="0" y="0" z="10.5"/>
   </vertices>
   <triangles>
    <triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3"/>
    <triangle v1="1" v2="2" v3="3"/><triangle v1="2" v2="0" v3="3"/>
   </triangles>
  </mesh></object>
  <object id="2" type="model"><components>
   <component objectid="1"/>
   <component objectid="1" transform="1 0 0 0 1 0 0 0 1 20 0 -1e1"/>
  </components></object>
 </resources>
 <build><item objectid="2" transform="0 1 0 -1 0 0 0 0 1 5 5 0"/></build>
</model>
"#;

const PROJECT: &str = "schema = \"marcam-project/0.2\"\nname = \"fuzz\"\n\n[[models]]\nid = \"part\"\nfile = \"parts/part.stl\"\n";

const ASCII_STL: &str = "solid part\n facet normal 0 0 -1\n  outer loop\n   vertex 0 0 0\n   vertex 0 10 0\n   vertex 10 0 0\n  endloop\n endfacet\n facet normal 0 -1 0\n  outer loop\n   vertex 0 0 0\n   vertex 1e1 0 0\n   vertex 0 0 -10.25\n  endloop\n endfacet\nendsolid part\n";

/// A small binary STL (a fixture's: 12 triangles).
fn binary_stl() -> Vec<u8> {
    file("tests/fixtures/deburr3d/deburr3d.stl")
}

/// Several part files given together (`mesh::BUNDLE_MAGIC`).
fn parts(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = marcam::mesh::BUNDLE_MAGIC.to_vec();
    for (n, b) in files {
        out.extend((n.len() as u32).to_le_bytes());
        out.extend(n.as_bytes());
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(*b);
    }
    out
}

fn three_mf() -> Vec<u8> {
    make_zip(&[
        ("[Content_Types].xml", b"<Types/>", Pack::Stored),
        ("3D/3dmodel.model", MODEL.as_bytes(), Pack::Deflate),
    ])
}

fn zip_seeds() -> Vec<Vec<u8>> {
    vec![
        three_mf(),
        make_zip(&[
            ("a.txt", b"hello", Pack::Stored),
            ("dir/", b"", Pack::Stored),
            ("dir/b.json", b"{\"tools\": [1, 2, 3]}", Pack::Deflate),
            ("c.zst", b"zstd, one raw block", Pack::Zstd),
        ]),
        make_zip(&[("zeros", &[0u8; 20_000], Pack::Deflate)]),
        make_zip(&[]),
        bundle_seeds().remove(0),
    ]
}

fn bundle_seeds() -> Vec<Vec<u8>> {
    let stl = binary_stl();
    vec![
        // what the web app saves (a fixture), and what `write_bundle` writes now
        file("tests/fixtures/corners/corner_before_after.marcam"),
        project_file::write_bundle(
            PROJECT,
            &[
                ("parts/part.stl".to_string(), stl.clone()),
                ("notes.txt".to_string(), b"stored as it is".to_vec()),
            ],
        ),
        make_zip(&[
            ("parts/", b"", Pack::Stored),
            ("parts/part.stl", ASCII_STL.as_bytes(), Pack::Deflate),
            (
                "old.project.json",
                b"{\"schema\": \"marcam-project/0.2\"}",
                Pack::Stored,
            ),
        ]),
    ]
}

fn mesh_seeds() -> Vec<Vec<u8>> {
    let stl = binary_stl();
    let mut faces = stl.clone();
    faces[..marcam::mesh::FACES_HEADER.len()].copy_from_slice(marcam::mesh::FACES_HEADER);
    vec![
        stl.clone(),
        ASCII_STL.as_bytes().to_vec(),
        faces,
        three_mf(),
        parts(&[("a.stl", &stl), ("sub/b.stl", ASCII_STL.as_bytes())]),
        parts(&[("m.3mf", &three_mf())]),
    ]
}

const NC_VISE: &str = "%\nO1001 (a made-up program)\n(units, plane, offsets)\nN10 G21 G17 G90 G94 G54\nN20 T1 M6\nN30 S12000 M3\nG0 X0 Y0 Z10 ; to the start\nG1 Z-1.5 F120\nG1 X10 F600\nG2 X20 Y10 I0 J10\nG3 X10 Y20 R10\nG2 X10 Y20 I0 J-5 Z-2\nG18\nG2 X14 Z-2 R2\nG19 G3 Y24 Z-2 J2\nG17 G91\nG1 X-5 Y-5\nG90 G4 P0.5\nG20 G1 X1.0 F30\nG21\nT3 M6\nS8000 M4\n/G1 X50\nG0 Z10 H1 D1 Q5\nG81 X5 Y5 Z-3 R1\nG0 X0\nM5\nM30\nG0 X99\n";

const NC_ROTARY: &str = "G21 G90\nT2 M6\nS10000 M3\nG0 X0 Z20 A0\nG1 Z8 F200\nG1 X30 A360 F900\nG1 X30.5 A720\nG91 G1 A-90 X-1\nG90 G0 Z20\nG1 Y1\nG93 G1 X5 A10 F0.5\nG1 X6\nM30\n";

fn nc_seeds() -> Vec<Vec<u8>> {
    // (the knob's first program, as the post wrote it: its head, and lines of its middle)
    let knob = String::from_utf8(file("examples/knob/output/knob_1_profile.nc")).unwrap();
    let lines: Vec<&str> = knob.lines().collect();
    assert!(lines.len() > 2000, "the knob's program got short");
    let head = lines[..120].join("\n");
    let middle = lines[1000..1120].join("\r\n");
    vec![
        NC_VISE.as_bytes().to_vec(),
        NC_ROTARY.as_bytes().to_vec(),
        head.into_bytes(),
        middle.into_bytes(),
    ]
}

// ------------------------------------------------------------------ what each reader must do

/// The zip reader: the directory, then every entry by its name, and the first entry.
fn check_zip(d: &[u8]) {
    let _ = archive::is_zip(d);
    if let Ok(es) = archive::entries(d) {
        for (name, at) in &es {
            assert!(*at < d.len(), "entry {name:?} at {at}, past the file");
            let _ = archive::read(d, name, &es);
        }
    }
    let _ = archive::read_where(d, |_| true);
    let _ = archive::read_where(d, |n| n.ends_with(".model"));
}

/// A `.marcam`: its project is text and no file is a folder.
fn check_bundle(d: &[u8]) {
    let _ = project_file::is_bundle(d);
    if let Ok((project, files)) = project_file::read_bundle(d) {
        let held: usize =
            project.len() + files.iter().map(|(n, b)| n.len() + b.len()).sum::<usize>();
        assert!(held <= MAX_HELD, "a bundle of {held} bytes");
        for (name, _) in &files {
            assert!(!name.ends_with('/'), "a folder {name:?} among the files");
        }
    }
}

/// A mesh: binary or ASCII STL, 3MF, or several part files (the first is read).
fn check_mesh(d: &[u8]) {
    if let Ok(m) = Mesh::from_bytes(d) {
        assert!(
            m.faces.is_empty() || m.faces.len() == m.triangles.len(),
            "{} face ids for {} triangles",
            m.faces.len(),
            m.triangles.len()
        );
        let _ = m.bounds();
    }
    if let Ok(Some(files)) = marcam::mesh::bundle(d) {
        let all: usize = files.iter().map(|(_, b)| b.len()).sum();
        assert!(all <= d.len(), "part files longer than what holds them");
    }
    let _ = marcam::mesh::bundle_file(d, "a.stl");
    let _ = marcam::mesh::is_step(d);
}

/// The line a warning or an error names (`line N: ...`).
fn named_line(s: &str) -> Option<usize> {
    let rest = s.strip_prefix("line ")?;
    rest[..rest.find(':')?].parse().ok()
}

/// G-code, for both kinds of setup: the same program each time it is read, every warning and
/// error on a line of it, the steps in the program's order, nothing read from `unread_from` on.
fn check_gcode(d: &[u8]) {
    let text = String::from_utf8_lossy(d);
    for frame in [Frame::Three, Frame::Rotary] {
        let p = gcode_in::read(&text, frame);
        let again = gcode_in::read(&text, frame);
        // (as text: a NaN is not equal to itself)
        assert!(
            p == again || format!("{p:?}") == format!("{again:?}"),
            "read twice, two programs"
        );
        let n = text.lines().count();
        assert_eq!(p.lines.len(), n, "the program's lines");
        assert!(p.lines.iter().map(String::as_str).eq(text.lines()));
        for w in p.warnings.iter().chain(&p.errors) {
            let line = named_line(w).unwrap_or_else(|| panic!("names no line: {w:?}"));
            assert!((1..=n).contains(&line), "{w:?}: the program has {n} lines");
        }
        let mut last = 0;
        for s in &p.steps {
            assert!(
                (1..=n).contains(&s.line),
                "a step on line {} of {n}",
                s.line
            );
            assert!(s.line >= last, "steps out of the program's order");
            last = s.line;
            assert!(!s.rapid || s.feed.is_none(), "a rapid with a feed");
        }
        if let Some(u) = p.unread_from {
            assert!((1..=n).contains(&u), "unread from line {u} of {n}");
            assert!(last < u, "a step on line {last}, not read from line {u} on");
            assert!(
                p.warnings.iter().any(|w| named_line(w) == Some(u)),
                "not read from line {u} on, and no warning says so"
            );
        }
        let mut at = 0;
        for (k, (step, t)) in p.tool_changes.iter().enumerate() {
            assert!(
                *step <= p.steps.len() && *step >= at,
                "tool change {k} at step {step}"
            );
            at = *step;
            assert!(p.tools.contains(t), "a change to T{t}, not among the tools");
        }
    }
}

// ------------------------------------------------------------------ G-code as text

const NC_WORDS: &[&str] = &[
    "G0",
    "G1",
    "G2",
    "G3",
    "G00",
    "G01",
    "G02",
    "G03",
    "G4",
    "G17",
    "G18",
    "G19",
    "G20",
    "G21",
    "G90",
    "G91",
    "G90.1",
    "G91.1",
    "G93",
    "G94",
    "G53",
    "G28",
    "G54",
    "G59",
    "G81",
    "G40",
    "G43",
    "G",
    "M3",
    "M4",
    "M5",
    "M6",
    "M2",
    "M30",
    "M0",
    "M98",
    "T",
    "T1",
    "T99999999999",
    "S",
    "F",
    "X",
    "Y",
    "Z",
    "A",
    "I",
    "J",
    "K",
    "R",
    "P",
    "N",
    "O",
    "H",
    "D",
    "E",
    "B",
    "x",
    "g1",
    "(",
    ")",
    "((",
    ";",
    "%",
    "/",
    "\n",
    "\r\n",
    "\r",
    " ",
    "\t",
    "\u{feff}",
    "\u{e9}",
    "=",
    "#1",
    "*",
];

const NC_NUMBERS: &[&str] = &[
    "0", "1", "-1", "0.001", "-0.0", "10", "360", "1e3", ".", "-", "+", "1.2.3", "--5", "1-2",
    "99999999", "0.000000001", "1000000000000000000000",
    // (digits enough to be infinite as a number)
    "99999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999",
    "", "5", "2.5", "-2.5", "20", "0.5", "7", "3",
];

/// Lines of words and numbers: most of them moves, with whatever else a program may hold.
fn nc_text(rng: &mut Rng) -> Vec<u8> {
    let mut s = String::new();
    for _ in 0..rng.below(40) {
        for _ in 0..rng.below(7) {
            s.push_str(rng.pick(NC_WORDS));
            if rng.below(5) > 0 {
                s.push_str(rng.pick(NC_NUMBERS));
            }
            if rng.below(3) == 0 {
                s.push(' ');
            }
        }
        s.push('\n');
    }
    s.into_bytes()
}

/// A program with words and numbers put in, taken out and swapped (as text, so most of it still
/// reads), and now and then changed as bytes.
fn nc_mutated(rng: &mut Rng, seeds: &[Vec<u8>]) -> Vec<u8> {
    if rng.below(4) == 0 {
        return mutated(rng, seeds);
    }
    let mut d = rng.pick(seeds).clone();
    for _ in 0..1 + rng.below(6) {
        let n = d.len();
        let at = rng.below(n + 1);
        match rng.below(5) {
            // a word, a number, or both put in
            0 => {
                let w = format!("{}{}", rng.pick(NC_WORDS), rng.pick(NC_NUMBERS));
                d.splice(at..at, w.bytes());
            }
            1 => {
                d.splice(at..at, rng.pick(NC_WORDS).bytes());
            }
            // the number at (or after) a place swapped for another
            2 => {
                let is_num = |b: u8| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+');
                if let Some(a) = (at..n).find(|&i| is_num(d[i])) {
                    let b = (a..n).find(|&i| !is_num(d[i])).unwrap_or(n);
                    d.splice(a..b, rng.pick(NC_NUMBERS).bytes());
                }
            }
            // a line moved to another place, or said many times
            3 => {
                let a = d[..at]
                    .iter()
                    .rposition(|&b| b == b'\n')
                    .map_or(0, |i| i + 1);
                let b = (at..n).find(|&i| d[i] == b'\n').map_or(n, |i| i + 1);
                let line = d[a..b].to_vec();
                let times = if rng.below(4) == 0 {
                    1 + rng.below(50)
                } else {
                    1
                };
                let to = rng.below(n + 1);
                for _ in 0..times {
                    d.splice(to..to, line.iter().copied());
                }
            }
            _ => mutate_once(rng, &mut d, &[]),
        }
    }
    d.truncate(MAX_INPUT);
    d
}

// ------------------------------------------------------------------ the tests

/// Random bytes, half of them behind the start a reader looks for.
fn random(rng: &mut Rng, starts: &[&[u8]]) -> Vec<u8> {
    let n = rng.len(4096);
    let mut d = rng.bytes(n);
    if rng.below(2) == 0 {
        let s = rng.pick(starts);
        d.splice(0..0, s.iter().copied());
    }
    d
}

/// Half the cases random bytes, half changed valid files.
fn either(rng: &mut Rng, k: u64, starts: &[&[u8]], seeds: &[Vec<u8>]) -> Vec<u8> {
    if k.is_multiple_of(4) {
        random(rng, starts)
    } else {
        mutated(rng, seeds)
    }
}

#[test]
fn the_valid_files_read() {
    // (what the cases start from is read whole: a change to a reader or a fixture that broke
    // one would leave the fuzzing on error paths only)
    for z in zip_seeds() {
        let es = archive::entries(&z).unwrap();
        for (name, _) in &es {
            archive::read(&z, name, &es).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
    let zstd = &zip_seeds()[1];
    let es = archive::entries(zstd).unwrap();
    assert_eq!(
        archive::read(zstd, "c.zst", &es).unwrap(),
        b"zstd, one raw block"
    );
    for b in bundle_seeds() {
        let (project, _) = project_file::read_bundle(&b).unwrap();
        assert!(!project.is_empty());
    }
    let counts: Vec<usize> = mesh_seeds()
        .iter()
        .map(|m| Mesh::from_bytes(m).unwrap().triangles.len())
        .collect();
    assert_eq!(counts, [12, 2, 12, 8, 12, 8]);
    for (k, nc) in nc_seeds().iter().enumerate() {
        let text = std::str::from_utf8(nc).unwrap();
        let frame = if k == 0 { Frame::Three } else { Frame::Rotary };
        let p = gcode_in::read(text, frame);
        assert!(p.steps.len() > 5, "program {k}: {} steps", p.steps.len());
        check_gcode(nc);
    }
    // the made-up programs end at a G code that is not read
    assert_eq!(gcode_in::read(NC_VISE, Frame::Three).unread_from, Some(25));
    assert_eq!(
        gcode_in::read(NC_ROTARY, Frame::Rotary).unread_from,
        Some(11)
    );
}

#[test]
fn zip_reader() {
    let seeds = zip_seeds();
    let starts: &[&[u8]] = &[b"PK\x03\x04", b"PK\x05\x06", b"PK\x01\x02"];
    fuzz(
        "zip",
        30_000,
        &|rng, k| {
            let mut d = either(rng, k, starts, &seeds);
            // (random bytes with an end-of-directory record after them: the directory is looked for)
            if k % 8 == 0 {
                d.extend_from_slice(b"PK\x05\x06");
                let tail = rng.bytes(18);
                d.extend_from_slice(&tail);
            }
            d
        },
        &check_zip,
    );
}

#[test]
fn zip_reader_with_another_files_directory() {
    // (`archive::read` takes the directory as given: one read from the valid file, the bytes
    // changed since)
    let seeds = zip_seeds();
    let dirs: Vec<_> = seeds.iter().map(|z| archive::entries(z).unwrap()).collect();
    fuzz(
        "zip-directory",
        10_000,
        &|rng, _| mutated(rng, &seeds),
        &|d| {
            for es in &dirs {
                for (name, _) in es {
                    let _ = archive::read(d, name, es);
                }
            }
        },
    );
    // and a directory that points anywhere
    fuzz("zip-offsets", 5_000, &|rng, _| mutated(rng, &seeds), &|d| {
        let mut rng = Rng::new(d.len() as u64);
        for _ in 0..4 {
            let at = match rng.below(4) {
                0 => usize::MAX - rng.below(64),
                1 => d.len().saturating_sub(rng.below(64)),
                2 => rng.below(d.len() + 64),
                _ => rng.next() as usize,
            };
            let _ = archive::read(d, "x", &[("x".to_string(), at)]);
        }
    });
}

#[test]
fn marcam_bundle() {
    let seeds = bundle_seeds();
    let starts: &[&[u8]] = &[b"PK\x03\x04", b"PK\x05\x06"];
    fuzz(
        "bundle",
        30_000,
        &|rng, k| either(rng, k, starts, &seeds),
        &check_bundle,
    );
}

#[test]
fn mesh_reader() {
    let seeds = mesh_seeds();
    let starts: &[&[u8]] = &[
        b"solid ",
        b"solid a\nfacet\nvertex 1 2 3\nvertex ",
        b"PK\x03\x04",
        marcam::mesh::BUNDLE_MAGIC,
        marcam::mesh::FACES_HEADER,
        b"ISO-10303-21;",
    ];
    fuzz(
        "mesh",
        40_000,
        &|rng, k| {
            let mut d = either(rng, k, starts, &seeds);
            // (random bytes the length a binary STL's count says)
            if k % 16 == 0 && d.len() >= 84 {
                let n = (d.len() - 84) / 50;
                d.truncate(84 + 50 * n);
                d[80..84].copy_from_slice(&(n as u32).to_le_bytes());
            }
            d
        },
        &check_mesh,
    );
}

#[test]
fn gcode_reader() {
    let seeds = nc_seeds();
    fuzz(
        "gcode",
        20_000,
        &|rng, k| match k % 4 {
            0 => random(rng, &[b"G1 X", b"G2 X1 Y1 I", b"%\n"]),
            1 => nc_text(rng),
            _ => nc_mutated(rng, &seeds),
        },
        &check_gcode,
    );
}

// ------------------------------------------------------------------ files made to be large

/// `z` with entry `k`'s unpacked size set, in its central record and its local header.
fn declare(mut z: Vec<u8>, k: usize, size: u32) -> Vec<u8> {
    let eocd = z.len() - 22;
    let le32 = |z: &[u8], o: usize| u32::from_le_bytes(z[o..o + 4].try_into().unwrap()) as usize;
    let le16 = |z: &[u8], o: usize| u16::from_le_bytes(z[o..o + 2].try_into().unwrap()) as usize;
    let mut cen = le32(&z, eocd + 16);
    for _ in 0..k {
        cen += 46 + le16(&z, cen + 28) + le16(&z, cen + 30) + le16(&z, cen + 32);
    }
    let local = le32(&z, cen + 42);
    z[cen + 24..cen + 28].copy_from_slice(&size.to_le_bytes());
    z[local + 22..local + 26].copy_from_slice(&size.to_le_bytes());
    z
}

#[test]
fn sizes_a_file_only_claims() {
    // every entry of every valid file saying each huge size in turn: an error or its real
    // bytes, never the size it says
    for (reader, seeds, check) in [
        ("zip", zip_seeds(), &check_zip as &dyn Fn(&[u8])),
        ("bundle", bundle_seeds(), &check_bundle),
        ("mesh", vec![three_mf()], &check_mesh),
    ] {
        for (s, z) in seeds.iter().enumerate() {
            for k in 0..archive::entries(z).unwrap().len() {
                for &size in HUGE {
                    let d = declare(z.clone(), k, size);
                    let what = format!("file {s}, entry {k} saying {size} bytes");
                    directed(reader, &what, &d, check);
                }
            }
        }
    }
    // 4 GiB claimed is an error, from each of them
    let big = declare(three_mf(), 1, u32::MAX);
    assert!(archive::entries(&big).is_err());
    assert!(Mesh::from_bytes(&big).is_err());
    let big = declare(bundle_seeds().remove(1), 1, u32::MAX);
    assert!(project_file::read_bundle(&big).is_err());
    // a binary STL of 4 billion triangles by its count, and part files 4 GiB long by theirs
    let mut stl = binary_stl();
    stl[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    directed(
        "mesh",
        "a binary STL saying 4 billion triangles",
        &stl,
        &check_mesh,
    );
    assert!(Mesh::from_bytes(&stl).is_err());
    let mut p = parts(&[("a.stl", &binary_stl())]);
    let at = marcam::mesh::BUNDLE_MAGIC.len();
    for lie in [at, at + 4 + 5] {
        let mut q = p.clone();
        q[lie..lie + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        directed("mesh", "part files saying 4 GiB", &q, &check_mesh);
        assert!(Mesh::from_bytes(&q).is_err());
    }
    p.truncate(p.len() - 1);
    assert!(Mesh::from_bytes(&p).is_err());
}

#[test]
fn zeros_packed_small() {
    // 32 MiB of zeros in 32 KiB, its header saying so: read (under the limit); saying 5 bytes: an
    // error, with nothing like 32 MiB held
    let zeros = vec![0u8; 32 << 20];
    let z = make_zip(&[
        (
            project_file::BUNDLE_PROJECT,
            PROJECT.as_bytes(),
            Pack::Stored,
        ),
        ("zeros.stl", &zeros, Pack::Deflate),
    ]);
    drop(zeros);
    assert!(z.len() < 64 << 10);
    directed("zip", "32 MiB of zeros", &z, &check_zip);
    let lie = declare(z, 1, 5);
    for (reader, check) in [
        ("zip", &check_zip as &dyn Fn(&[u8])),
        ("bundle", &check_bundle),
    ] {
        let (_, peak) = peak_of(|| check(&lie));
        assert!(
            peak < 1 << 20,
            "{reader}: {peak} bytes held for an entry that says 5"
        );
    }
    assert!(project_file::read_bundle(&lie).is_err());
}

// ------------------------------------------------------------------ small files that grow

/// A 3MF model of `levels` assemblies, each of `fan` of the one below, the lowest one triangle:
/// `fan` to the power `levels` triangles from a few hundred bytes.
fn fan_out(levels: usize, fan: usize) -> Vec<u8> {
    let mut xml = String::from("<model><resources><object id=\"0\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh></object>");
    for k in 1..=levels {
        xml += &format!("<object id=\"{k}\"><components>");
        for _ in 0..fan {
            xml += &format!("<component objectid=\"{}\"/>", k - 1);
        }
        xml += "</components></object>";
    }
    xml += &format!("</resources><build><item objectid=\"{levels}\"/></build></model>");
    make_zip(&[("3D/3dmodel.model", xml.as_bytes(), Pack::Deflate)])
}

#[test]
fn a_3mf_assembly_within_bounds() {
    // (what a real assembly looks like: a few levels, a few parts each)
    let d = fan_out(4, 3);
    directed("mesh", "81 triangles in 4 levels", &d, &check_mesh);
    assert_eq!(Mesh::from_bytes(&d).unwrap().triangles.len(), 81);
    // an assembly of itself is an error
    let own = make_zip(&[(
        "3D/3dmodel.model",
        b"<model><resources><object id=\"1\"><components><component objectid=\"1\"/><component objectid=\"1\"/></components></object></resources></model>",
        Pack::Stored,
    )]);
    directed("mesh", "an assembly of itself", &own, &check_mesh);
    assert!(Mesh::from_bytes(&own).is_err());
}

// Found by this test's made-up files on 2026-12-24 (review item B4), each a fault of the engine
// fixed since in a commit of its own, which turned its test on.

/// A 3MF whose assemblies each hold two of the one below is 2^levels triangles: 451 bytes of zip
/// (22 levels) were read to 4,194,304 triangles, 288 MiB, in 0.2 s (32 levels would be 4 billion,
/// 309 GiB: only the depth was capped) until 2026-12-24. What the components come to is now
/// counted before any of it is made (`mesh.rs`, `MAX_3MF_TRIANGLES`, `MAX_3MF_PLACED`): an error that names the
/// bound. The same of assemblies with no triangle at all (nothing to hold, 4 million objects to
/// walk) is an error too.
#[test]
fn a_3mf_of_nested_assemblies_is_bounded() {
    let d = fan_out(22, 2);
    directed("mesh", "2^22 triangles in 451 bytes", &d, &check_mesh);
    let e = Mesh::from_bytes(&d).unwrap_err().to_string();
    assert!(e.contains("4194304") && e.contains("1000000"), "{e}");
    // (2^19 triangles are under the bound: read)
    let under = fan_out(19, 2);
    directed("mesh", "2^19 triangles", &under, &check_mesh);
    assert_eq!(Mesh::from_bytes(&under).unwrap().triangles.len(), 1 << 19);
    let mut xml = String::from("<model><resources><object id=\"0\"></object>");
    for k in 1..=22 {
        xml += &format!(
            "<object id=\"{k}\"><components><component objectid=\"{0}\"/><component objectid=\"{0}\"/></components></object>",
            k - 1
        );
    }
    xml += "</resources><build><item objectid=\"22\"/></build></model>";
    let empty = make_zip(&[("3D/3dmodel.model", xml.as_bytes(), Pack::Deflate)]);
    directed("mesh", "2^22 empty objects", &empty, &check_mesh);
    let e = Mesh::from_bytes(&empty).unwrap_err().to_string();
    assert!(e.contains("objects") && e.contains("4000000"), "{e}");
}

/// Part files given together (`mesh::BUNDLE_MAGIC`) whose first file is again such a bundle,
/// 10,000 deep (22 bytes a level): `Mesh::from_bytes` called itself once a level and overflowed
/// a 2 MiB stack between 5,000 and 8,000 levels in a release build, which ends the process (a
/// stack overflow is not a panic; the browser's engine has a smaller stack), until 2026-12-24.
/// It now steps down without a call a level, `mesh::MAX_BUNDLE_DEPTH` (4) deep at most (the app
/// writes one): deeper is an error.
#[test]
fn part_files_nested_deep_are_an_error() {
    let nested = |levels: usize| {
        let mut d = binary_stl();
        for _ in 0..levels {
            d = parts(&[("", &d)]);
        }
        d
    };
    let d = nested(10_000);
    let read = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            directed("mesh", "part files 10,000 deep", &d, &check_mesh);
            let e = Mesh::from_bytes(&d).unwrap_err().to_string();
            assert!(e.contains("more than 4 deep"), "{e}");
        })
        .unwrap();
    read.join().unwrap();
    // (the depth the app writes, and the deepest read: the mesh of the file itself)
    let plain = Mesh::from_bytes(&binary_stl()).unwrap();
    for levels in [1, marcam::mesh::MAX_BUNDLE_DEPTH] {
        assert_eq!(Mesh::from_bytes(&nested(levels)).unwrap(), plain);
    }
    assert!(Mesh::from_bytes(&nested(marcam::mesh::MAX_BUNDLE_DEPTH + 1)).is_err());
}

/// Every full circle of a large radius is 6,284 steps (`gcode_in.rs`, `arc`: a step of 0.001 rad
/// at least), 96 bytes each, whatever the line's length: 400 lines of `G2X0I100000F9` (5.6 KiB)
/// were 2,513,601 steps, 384 MiB held by one reading (a 1 MiB program: 26 GiB), until
/// 2026-12-24. A program's arcs of more than 1 m radius now become `gcode_in::ARC_STEPS` steps
/// and 4 a byte at most: the arc that would pass it ends the reading at its line, with a
/// warning. (The arcs a machine turns, of 1 m radius at most, are counted apart, up to
/// `gcode_in::ARC_STEPS_ORDINARY`: `gcode_in`'s `the_steps_of_a_programs_arcs_are_bounded`.)
#[test]
fn gcode_arcs_are_bounded() {
    let text = format!("G0X0Y0Z0\n{}", "G2X0I100000F9\n".repeat(400));
    directed("gcode", "400 full circles", text.as_bytes(), &check_gcode);
    let p = gcode_in::read(&text, Frame::Three);
    let most = gcode_in::ARC_STEPS + gcode_in::ARC_STEPS_PER_BYTE * text.len();
    assert!(p.steps.len() <= 1 + most, "{} steps", p.steps.len());
    let cut = p.unread_from.expect("not read to its end");
    assert!(p.warnings.iter().any(|w| {
        w.starts_with(&format!(
            "line {cut}: the program's arcs of more than 1000 mm radius are more than {most} steps"
        ))
    }));
}

/// `read_bundle` kept what `archive::inflate` reserved for each deflated entry (the smaller of
/// the size it says and 16 MiB), not what it unpacked to: 120 entries of 64 zeros each, each
/// saying 16 MiB (together under the archive's 2 GiB), are a `.marcam` of 11,863 bytes that read
/// without an error and held 1,920 MiB, until 2026-12-24. What is reserved and not filled is now
/// given back as each entry is read (`archive.rs`, `unpack`).
#[test]
fn a_bundle_holds_what_it_unpacked_not_what_it_reserved() {
    let files: Vec<(String, Vec<u8>)> =
        (0..120).map(|k| (format!("f{k}"), vec![0u8; 64])).collect();
    let mut z = project_file::write_bundle(PROJECT, &files);
    for k in 1..=120 {
        z = declare(z, k, 16 << 20);
    }
    directed(
        "bundle",
        "120 entries saying 16 MiB each",
        &z,
        &check_bundle,
    );
    let (_, read) = project_file::read_bundle(&z).unwrap();
    assert_eq!(read.len(), 120);
    assert!(read
        .iter()
        .all(|(_, b)| b.len() == 64 && b.capacity() < 4096));
}
