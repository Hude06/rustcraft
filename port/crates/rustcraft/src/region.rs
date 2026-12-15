#![forbid(unsafe_code)]

//! Anvil region file I/O framing (1.16.5): 4KiB header of 1024 location
//! entries (3-byte offset in 4KiB sectors + 1-byte sector count) and 1024
//! timestamp entries, then sector data. Chunk payloads are NBT; this module
//! handles the framing only, taking/returning the compressed payload bytes.

pub const SECTOR: usize = 4096;
pub const ENTRIES: usize = 1024;

#[derive(Clone, Copy)]
pub struct Location {
    pub offset_sector: u32,
    pub sectors: u32,
}

/// Read a region file's chunk location table. Returns (locations, timestamps).
pub fn read_table(data: &[u8]) -> Option<(Vec<Option<Location>>, Vec<u32>)> {
    if data.len() < 2 * ENTRIES * 4 {
        return None;
    }
    let mut locs = Vec::with_capacity(ENTRIES);
    for i in 0..ENTRIES {
        let o = i * 4;
        let off = ((data[o] as u32) << 16) | ((data[o + 1] as u32) << 8) | data[o + 2] as u32;
        let sec = data[o + 3] as u32;
        locs.push(if off == 0 && sec == 0 {
            None
        } else {
            Some(Location { offset_sector: off, sectors: sec })
        });
    }
    let mut ts = Vec::with_capacity(ENTRIES);
    for i in 0..ENTRIES {
        let o = ENTRIES * 4 + i * 4;
        ts.push(u32::from_be_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]));
    }
    Some((locs, ts))
}

/// Read one chunk payload from a region file.
pub fn read_chunk(data: &[u8], idx: usize, locs: &[Option<Location>]) -> Option<Vec<u8>> {
    let loc = match locs.get(idx).copied()? { Some(l) => l, None => return None };
    let start = (loc.offset_sector as usize) * SECTOR;
    if data.len() < start + SECTOR {
        return None;
    }
    // first 4 bytes of the sector: payload length, then 1 byte compression type
    let len = u32::from_be_bytes([
        data[start], data[start + 1], data[start + 2], data[start + 3],
    ]) as usize;
    let ctype = data[start + 4];
    if ctype != 1 && ctype != 2 && ctype != 3 && ctype != 4 {
        return None;
    }
    let body = &data[start + 5..start + 5 + len];
    if ctype == 1 {
        // zlib
        use std::io::Read as _;
        let mut d = flate2::read::ZlibDecoder::new(body);
        let mut out = Vec::new();
        d.read_to_end(&mut out).ok()?;
        Some(out)
    } else {
        Some(body.to_vec()) // gzip/lzma handled by caller with payload
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_table() {
        let data = vec![0u8; 2 * ENTRIES * 4];
        let (locs, ts) = read_table(&data).unwrap();
        assert!(locs.iter().all(|l| l.is_none()));
        assert_eq!(ts.len(), ENTRIES);
    }
}