#![forbid(unsafe_code)]

//! Protocol 754 (Minecraft 1.16.5) framing: varints, packet encoding, and the
//! packet IDs the port needs. Pure plumbing; no simulation here.

/// Read a unsigned var-int (up to 5 bytes, 32-bit) from the front of `buf`.
/// Returns (value, bytes_consumed).
pub fn read_var_u32(buf: &[u8]) -> Option<(u32, usize)> {
    let mut val: u32 = 0;
    for (i, b) in buf.iter().take(5).enumerate() {
        val |= ((b & 0x7f) as u32) << (7 * i);
        if b & 0x80 == 0 {
            return Some((val, i + 1));
        }
    }
    None
}

/// Read a signed var-int (Long, up to 10 bytes).
pub fn read_var_i64(buf: &[u8]) -> Option<(i64, usize)> {
    let mut val: i64 = 0;
    for (i, b) in buf.iter().take(10).enumerate() {
        val |= ((b & 0x7f) as i64) << (7 * i);
        if b & 0x80 == 0 {
            return Some((val, i + 1));
        }
    }
    None
}

/// Encode an unsigned var-int into `out`, returning bytes written.
pub fn write_var_u32(out: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut b = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            b |= 0x80;
        }
        out.push(b);
        if val == 0 {
            break;
        }
    }
}

/// Encode a signed var-int (Long) into `out`.
pub fn write_var_i64(out: &mut Vec<u8>, val: i64) {
    let mut val = val as u64;
    loop {
        let mut b = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            b |= 0x80;
        }
        out.push(b);
        if val == 0 {
            break;
        }
    }
}

/// Frame a packet: length-prefixed (var-int) payload. `data` is the already
/// encoded payload (packet id + fields).
pub fn frame_packet(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5);
    write_var_u32(&mut out, data.len() as u32);
    out.extend_from_slice(data);
    out
}

/// Unframe one packet from `buf`. Returns (payload, bytes_consumed).
pub fn unframe_packet(buf: &[u8]) -> Option<(&[u8], usize)> {
    let (len, n) = read_var_u32(buf)?;
    if buf.len() < n + len as usize {
        return None;
    }
    Some((&buf[n..n + len as usize], n + len as usize))
}

// Packet IDs (play phase, clientbound/serverbound) needed by the port.
pub const PB_KEEP_ALIVE: u32 = 0x1F; // serverbound 0x1F keep alive (1.16.5: serverbound keep alive is 0x1F)
pub const PB_CHAT: u32 = 0x03;
pub const SB_PLAYER_POSITION: u32 = 0x13; // serverbound player position (1.16.5)
pub const SB_PLAYER_LOOK: u32 = 0x14;
pub const SB_USE_BLOCK: u32 = 0x1D;
pub const SB_ATTACK: u32 = 0x1B;
pub const SB_HOLD_CHANGE: u32 = 0x21;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn var_u32_roundtrip() {
        for v in [0u32, 1, 127, 128, 255, 16383, 16384, u32::MAX] {
            let mut buf = Vec::new();
            write_var_u32(&mut buf, v);
            let (got, n) = read_var_u32(&buf).unwrap();
            assert_eq!(got, v);
            assert_eq!(n, buf.len());
        }
    }

    #[test]
    fn var_i64_roundtrip() {
        for v in [0i64, 1, -1, i64::MAX, i64::MIN, 1234567890123] {
            let mut buf = Vec::new();
            write_var_i64(&mut buf, v);
            let (got, n) = read_var_i64(&buf).unwrap();
            assert_eq!(got, v);
            assert_eq!(n, buf.len());
        }
    }

    #[test]
    fn frame_unframe() {
        let payload = vec![0x1f, 0x01, 0x02, 0x03];
        let framed = frame_packet(&payload);
        let (got, n) = unframe_packet(&framed).unwrap();
        assert_eq!(got, &payload);
        assert_eq!(n, framed.len());
        // partial buffer -> None
        assert!(unframe_packet(&framed[..framed.len() - 1]).is_none());
    }
}