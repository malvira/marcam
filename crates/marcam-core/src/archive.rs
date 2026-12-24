//! Minimal zip reader: stored, deflate and zstd entries. Enough for 3MF files, Fusion 360 tool
//! libraries (`.tools`) and Fusion design archives (`.f3d`, which use zstd). No zip64.
//!
//! The sizes an archive declares are not trusted: an entry may unpack to [`MAX_ENTRY_BYTES`] at
//! most, all the entries of an archive to [`MAX_TOTAL_BYTES`], and no entry to more than its own
//! header says. A file over a cap is an error before anything is allocated for it.

use std::io::Read;

/// The most one entry may unpack to (1 GiB).
pub const MAX_ENTRY_BYTES: u64 = 1 << 30;

/// The most all the entries of one archive may unpack to, by their headers (2 GiB).
pub const MAX_TOTAL_BYTES: u64 = 2 << 30;

/// What is reserved for an entry before any of it is unpacked; the rest grows as it is read.
const RESERVE_BYTES: usize = 16 << 20;

fn le16(d: &[u8], o: usize) -> Result<usize, String> {
    d.get(o..o.checked_add(2).ok_or("corrupt zip")?)
        .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
        .ok_or_else(|| "truncated zip".to_string())
}

fn le32(d: &[u8], o: usize) -> Result<usize, String> {
    d.get(o..o.checked_add(4).ok_or("corrupt zip")?)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or_else(|| "truncated zip".to_string())
}

fn mib(n: u64) -> u64 {
    n.div_ceil(1 << 20)
}

/// True if `d` starts like a zip archive.
pub fn is_zip(d: &[u8]) -> bool {
    d.starts_with(b"PK\x03\x04")
}

/// An entry's declared size against the caps, before anything is allocated for it: `size` is
/// what the header of entry `name` says it unpacks to, `total` what the entries before it said.
pub(crate) fn declared(name: &str, size: u64, total: &mut u64) -> Result<(), String> {
    if size > MAX_ENTRY_BYTES {
        return Err(format!(
            "zip {name}: says it unpacks to {} MiB, more than the {} MiB read from one entry",
            mib(size),
            mib(MAX_ENTRY_BYTES)
        ));
    }
    *total += size;
    if *total > MAX_TOTAL_BYTES {
        return Err(format!(
            "zip: its entries say they unpack to more than the {} MiB read from one archive",
            mib(MAX_TOTAL_BYTES)
        ));
    }
    Ok(())
}

/// `packed` unpacked through `decoder`, to `size` bytes at most (what the entry's header says,
/// already under the cap): an entry that unpacks to more is an error, not more memory. The size
/// is a claim, so only a part of it is reserved; the rest grows as the entry really unpacks,
/// and what comes back holds no more than it unpacked to.
fn unpack(mut decoder: impl Read, size: usize, name: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(size.min(RESERVE_BYTES));
    // (one byte past the size is read, to tell an entry that ends there from one that goes on)
    decoder
        .by_ref()
        .take(size as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("zip {name}: {e}"))?;
    if out.len() > size {
        return Err(format!(
            "zip {name}: unpacks to more than the {size} bytes its header says"
        ));
    }
    // (what was reserved on the header's word and not filled is given back: the caller holds
    // what the entry unpacked to)
    out.shrink_to_fit();
    Ok(out)
}

/// A deflated entry's bytes: `size` is what its header says it unpacks to (see [`unpack`]).
pub(crate) fn inflate(packed: &[u8], size: usize, name: &str) -> Result<Vec<u8>, String> {
    if size as u64 > MAX_ENTRY_BYTES {
        return Err(format!(
            "zip {name}: says it unpacks to {} MiB, more than the {} MiB read from one entry",
            mib(size as u64),
            mib(MAX_ENTRY_BYTES)
        ));
    }
    unpack(flate2::read::DeflateDecoder::new(packed), size, name)
}

/// Central directory: `(name, offset of its central record)` per entry.
pub fn entries(d: &[u8]) -> Result<Vec<(String, usize)>, String> {
    // end of central directory: last "PK\x05\x06" within the final 64 KiB + 22 bytes
    let lo = d.len().saturating_sub(65_557);
    let eocd = (lo..d.len().saturating_sub(21))
        .rev()
        .find(|&i| d[i..i + 4] == *b"PK\x05\x06")
        .ok_or("not a zip archive (no end of central directory)")?;
    let count = le16(d, eocd + 10)?;
    let mut at = le32(d, eocd + 16)?;
    let mut out = Vec::with_capacity(count);
    let mut total = 0u64;
    for _ in 0..count {
        // (the record's fixed part is inside the file: every field read below is)
        let fixed = at.checked_add(46).ok_or("corrupt zip central directory")?;
        if d.len() < fixed || d[at..at + 4] != *b"PK\x01\x02" {
            return Err("corrupt zip central directory".into());
        }
        let (n, e, c) = (le16(d, at + 28)?, le16(d, at + 30)?, le16(d, at + 32)?);
        let name = d.get(fixed..fixed + n).ok_or("truncated zip")?;
        let name = String::from_utf8_lossy(name).into_owned();
        declared(&name, le32(d, at + 24)? as u64, &mut total)?;
        out.push((name, at));
        at = fixed + n + e + c;
    }
    Ok(out)
}

/// Contents of one entry.
pub fn read(d: &[u8], name: &str, entries: &[(String, usize)]) -> Result<Vec<u8>, String> {
    let &(_, cen) = entries
        .iter()
        .find(|(n, _)| n == name)
        .ok_or_else(|| format!("zip has no {name}"))?;
    if d.len() < cen.checked_add(46).ok_or("corrupt zip central directory")? {
        return Err("truncated zip".into());
    }
    let method = le16(d, cen + 10)?;
    let csize = le32(d, cen + 20)?;
    let size = le32(d, cen + 24)?;
    let local = le32(d, cen + 42)?;
    // the size the header declares is checked before anything is allocated for it (here too: the
    // directory may have been read from another file)
    declared(name, size as u64, &mut 0)?;
    let fixed = local.checked_add(30).ok_or("corrupt zip local header")?;
    if d.len() < fixed || d[local..local + 4] != *b"PK\x03\x04" {
        return Err("corrupt zip local header".into());
    }
    let start = fixed + le16(d, local + 26)? + le16(d, local + 28)?;
    let raw = start
        .checked_add(csize)
        .and_then(|end| d.get(start..end))
        .ok_or("truncated zip entry")?;
    match method {
        0 => unpack(raw, size, name),
        8 => inflate(raw, size, name),
        93 => unpack(
            ruzstd::decoding::StreamingDecoder::new(raw).map_err(|e| format!("zip {name}: {e}"))?,
            size,
            name,
        ),
        m => Err(format!("zip {name}: unsupported compression method {m}")),
    }
}

/// Read the first entry whose name satisfies `pick`.
pub fn read_where(d: &[u8], pick: impl Fn(&str) -> bool) -> Result<(String, Vec<u8>), String> {
    let es = entries(d)?;
    let name = es
        .iter()
        .map(|(n, _)| n.clone())
        .find(|n| pick(n))
        .ok_or("no matching entry in the archive")?;
    let data = read(d, &name, &es)?;
    Ok((name, data))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    /// Minimal zip writer for tests (stored or deflated entries, CRC left 0).
    pub(crate) fn make_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data, deflate) in files {
            let body = if *deflate {
                let mut e =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;
            let mut h = b"PK".to_vec();
            h.extend_from_slice(&[20, 0, 0, 0]);
            h.extend_from_slice(&method.to_le_bytes());
            h.extend_from_slice(&[0; 8]); // time, date, crc
            h.extend_from_slice(&(body.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&[0, 0]);
            h.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&h);
            out.extend_from_slice(&body);
            let mut c = b"PK".to_vec();
            c.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            c.extend_from_slice(&method.to_le_bytes());
            c.extend_from_slice(&[0; 8]);
            c.extend_from_slice(&(body.len() as u32).to_le_bytes());
            c.extend_from_slice(&(data.len() as u32).to_le_bytes());
            c.extend_from_slice(&(name.len() as u16).to_le_bytes());
            c.extend_from_slice(&[0; 12]);
            c.extend_from_slice(&offset.to_le_bytes());
            c.extend_from_slice(name.as_bytes());
            central.extend_from_slice(&c);
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&central);
        let mut e = b"PK".to_vec();
        e.extend_from_slice(&[0; 4]);
        e.extend_from_slice(&(files.len() as u16).to_le_bytes());
        e.extend_from_slice(&(files.len() as u16).to_le_bytes());
        e.extend_from_slice(&(central.len() as u32).to_le_bytes());
        e.extend_from_slice(&cd_off.to_le_bytes());
        e.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&e);
        out
    }

    #[test]
    fn stored_deflated_and_missing() {
        let z = make_zip(&[
            ("a.txt", b"hello".as_slice(), false),
            ("b.json", b"{}".as_slice(), true),
        ]);
        let es = super::entries(&z).unwrap();
        assert_eq!(super::read(&z, "a.txt", &es).unwrap(), b"hello");
        assert_eq!(super::read(&z, "b.json", &es).unwrap(), b"{}");
        assert!(super::read(&z, "c", &es).is_err());
        assert!(super::entries(b"PK nope").is_err());
    }

    /// `z` with the unpacked size of its entry `k` set to `size`, in its central record and its
    /// local header (a crafted archive: the size is whatever its writer says).
    fn declare(mut z: Vec<u8>, k: usize, size: u32) -> Vec<u8> {
        let cen = raw_entries(&z)[k];
        let local = super::le32(&z, cen + 42).unwrap();
        z[cen + 24..cen + 28].copy_from_slice(&size.to_le_bytes());
        z[local + 22..local + 26].copy_from_slice(&size.to_le_bytes());
        z
    }

    /// Where each central record of `z` (from `make_zip`) is, whatever sizes it declares.
    fn raw_entries(z: &[u8]) -> Vec<usize> {
        let eocd = z.len() - 22;
        let mut at = super::le32(z, eocd + 16).unwrap();
        (0..super::le16(z, eocd + 10).unwrap())
            .map(|_| {
                let here = at;
                at += 46 + super::le16(z, at + 28).unwrap();
                here
            })
            .collect()
    }

    #[test]
    fn a_huge_declared_size_is_an_error() {
        // five bytes that say they are 4 GiB, stored and deflated: refused when the directory is
        // read, and by `read` itself with a directory made elsewhere (nothing is reserved for it)
        for deflate in [false, true] {
            let good = make_zip(&[("a.txt", b"hello".as_slice(), deflate)]);
            let es = super::entries(&good).unwrap();
            let z = declare(good, 0, u32::MAX);
            let e = super::entries(&z).unwrap_err();
            assert!(e.contains("a.txt") && e.contains("4096 MiB"), "{e}");
            let e = super::read(&z, "a.txt", &es).unwrap_err();
            assert!(e.contains("a.txt") && e.contains("1024 MiB"), "{e}");
            assert!(super::read_where(&z, |_| true).is_err());
            // the cap itself is allowed: the size is only a claim, and five bytes come out
            let z = declare(z, 0, super::MAX_ENTRY_BYTES as u32);
            let es = super::entries(&z).unwrap();
            assert_eq!(super::read(&z, "a.txt", &es).unwrap(), b"hello");
        }
    }

    #[test]
    fn the_total_declared_size_is_capped() {
        // three entries of 1 GiB each by their headers: each within the entry's cap, together over
        // the archive's
        let files = [
            ("a", b"1".as_slice(), false),
            ("b", b"2".as_slice(), false),
            ("c", b"3".as_slice(), false),
        ];
        let gib = super::MAX_ENTRY_BYTES as u32;
        // (2 GiB to the byte, with the third's one byte: allowed)
        let at = declare(declare(make_zip(&files), 0, gib), 1, gib - 1);
        assert_eq!(super::entries(&at).unwrap().len(), 3);
        let over = declare(at.clone(), 2, 2);
        assert!(super::entries(&over).is_err());
        let three = declare(declare(at, 1, gib), 2, gib);
        let e = super::entries(&three).unwrap_err();
        assert!(e.contains("2048 MiB"), "{e}");
    }

    #[test]
    fn an_entry_never_unpacks_past_its_declared_size() {
        // 64 MiB of zeros deflate to about 64 KiB; with a header that says 5 bytes it is an error,
        // not 64 MiB
        let zeros = vec![0u8; 64 << 20];
        let good = make_zip(&[("bomb", zeros.as_slice(), true)]);
        assert!(good.len() < 1 << 20);
        let es = super::entries(&good).unwrap();
        assert_eq!(super::read(&good, "bomb", &es).unwrap().len(), 64 << 20);
        let z = declare(good, 0, 5);
        let es = super::entries(&z).unwrap();
        let e = super::read(&z, "bomb", &es).unwrap_err();
        assert!(e.contains("more than the 5 bytes"), "{e}");
        // and a stored entry longer than it says
        let z = declare(make_zip(&[("a.txt", b"hello".as_slice(), false)]), 0, 2);
        let es = super::entries(&z).unwrap();
        assert!(super::read(&z, "a.txt", &es).is_err());
    }

    #[test]
    fn an_entry_holds_what_it_unpacked_not_what_its_header_says() {
        // 64 bytes that say they are 16 MiB (the most reserved for a claim), stored and
        // deflated: the bytes that come back hold 64, not the 16 MiB reserved while reading
        for deflate in [false, true] {
            let z = declare(
                make_zip(&[("a", [0u8; 64].as_slice(), deflate)]),
                0,
                16 << 20,
            );
            let es = super::entries(&z).unwrap();
            let got = super::read(&z, "a", &es).unwrap();
            assert_eq!(got.len(), 64);
            assert!(got.capacity() < 4096, "holds {} bytes", got.capacity());
        }
    }

    #[test]
    fn offsets_past_the_file_are_errors_not_panics() {
        let good = make_zip(&[("a.txt", b"hello".as_slice(), true)]);
        let es = super::entries(&good).unwrap();
        let cen = es[0].1;
        // the local header's offset, the packed size, and the directory's own offset
        for at in [cen + 42, cen + 20, good.len() - 6] {
            let mut z = good.clone();
            z[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            let got = super::entries(&z).and_then(|es| super::read(&z, "a.txt", &es));
            assert!(got.is_err());
        }
        let far = [("a.txt".to_string(), usize::MAX - 3)];
        assert!(super::read(&good, "a.txt", &far).is_err());
    }
}
