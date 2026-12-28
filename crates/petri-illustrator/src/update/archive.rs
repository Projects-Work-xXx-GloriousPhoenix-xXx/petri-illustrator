//! Taking one file out of the archive of a release.

use std::io::Read;

/// The largest program taken out.
const LARGEST: u64 = 512 * 1024 * 1024;

fn number(bytes: &[u8], at: usize, size: usize) -> Option<usize> {
    let bytes = bytes.get(at..at.checked_add(size)?)?;
    Some(bytes.iter().rev().fold(0, |n, &b| n << 8 | usize::from(b)))
}

fn read_all(from: impl Read) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    from.take(LARGEST).read_to_end(&mut all).ok()?;
    Some(all)
}

/// The file at `path` in a zip archive.
pub(super) fn from_zip(archive: &[u8], path: &str) -> Option<Vec<u8>> {
    // The list of the files is found from the end.
    let end = archive.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let count = number(archive, end + 10, 2)?;
    let mut at = number(archive, end + 16, 4)?;
    for _ in 0..count {
        if archive.get(at..at + 4)? != b"PK\x01\x02" {
            return None;
        }
        let method = number(archive, at + 10, 2)?;
        let size = number(archive, at + 20, 4)?;
        let [name, extra, comment] =
            [28, 30, 32].map(|field| number(archive, at + field, 2).unwrap_or(0));
        let found = archive.get(at + 46..at + 46 + name)?;
        if found == path.as_bytes() {
            let local = number(archive, at + 42, 4)?;
            let skipped = number(archive, local + 26, 2)? + number(archive, local + 28, 2)?;
            let start = local + 30 + skipped;
            let packed = archive.get(start..start.checked_add(size)?)?;
            return match method {
                0 => Some(packed.to_vec()),
                8 => read_all(flate2::read::DeflateDecoder::new(packed)),
                _ => None,
            };
        }
        at += 46 + name + extra + comment;
    }
    None
}

/// The file at `path` in a gzipped tar archive.
#[cfg_attr(windows, allow(dead_code))]
pub(super) fn from_tar_gz(archive: &[u8], path: &str) -> Option<Vec<u8>> {
    let all = read_all(flate2::read::GzDecoder::new(archive))?;
    let text = |bytes: &[u8]| {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
    };
    let mut at = 0;
    while let Some(head) = all.get(at..at + 512).filter(|h| h[0] != 0) {
        let size = usize::from_str_radix(&text(&head[124..136]), 8).ok()?;
        let start = at + 512;
        if text(&head[..100]).trim_start_matches("./") == path {
            return Some(all.get(start..start.checked_add(size)?)?.to_vec());
        }
        at = start.checked_add(size.div_ceil(512) * 512)?;
    }
    None
}
