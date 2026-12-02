//! LZNT1 decompression — the corpus's only attribute-compression format
//! (worklog/REF-NTFSLIB.md §1).
//!
//! Evidence base (clean-room: behavior understood from the decompile, never
//! copied):
//! - The chunk decoder is `[NU] FUN_1800213e0 @ NTFSUtil_decompiled.c
//!   :25865-26080` (decompress.cpp) — one LZNT1 chunk → output bytes.
//! - The compression-unit driver is `[NU] FUN_180020e90 @ :25644-25768`:
//!   iterate the attribute's compressed stream one unit at a time; a unit
//!   whose first `u16` is ZERO is stored raw; otherwise decode chunks of
//!   `(h & 0xFFF) + 3` bytes until the unit is consumed.
//! - The format is LZNT1 ONLY: `rg -i 'xpress|lzx|rtldecompress'` over the
//!   corpus .mo line has zero hits — no XPRESS/LZX surface exists to port
//!   (REF-NTFSLIB §1 verdict).
//! - The encoder mirror (constants only, used by the round-trip tests below)
//!   is `[NL] FUN_1800012b0 @ NTFSLib_decompiled.c :143-560`: 1 flag byte
//!   per 8 tokens, 9 token scales, chunk header `0xB000 | ((total−3) &
//!   0xFFF)`, 0x1000-byte input cap per chunk.
//!
//! Where the reference is tolerant (a copy whose source window starts
//! before the chunk start reads zeros instead of failing), this port keeps
//! the tolerance byte-exact — recovery runs on damaged volumes, and the
//! reference's observable behavior is the contract.

use crate::error::{Error, Result};

/// Per-chunk output cap the driver passes to the chunk decoder
/// (`FUN_180020e90` call site @ :25729 — a generous 64 KiB bound).
const CHUNK_OUT_CAP: usize = 0x10000;

/// Number of tokens covered by one descriptor flag byte, LSB first
/// (`flags = *cursor; cursor++` @ :25912; 8 iterations @ :25916-25919 and
/// :25961 — symmetric with the compressor's 8-token descriptor,
/// `[NL] :488-504`).
const TOKENS_PER_DESCRIPTOR: usize = 8;

/// A chunk's whole on-disk size — header included — is `(h & 0xFFF) + 3`
/// bytes (`@ :25903`).
#[inline]
fn chunk_total(header: u16) -> usize {
    (header as usize & 0xFFF) + 3
}

/// Decompress one LZNT1 chunk. Returns the number of output bytes produced.
///
/// Guards mirror the reference's (`:25872-25892`): a chunk must carry more
/// than its 2-byte header. `out` must be at least the expected output; the
/// driver always provides `CHUNK_OUT_CAP` (the reference's bound,
/// `:25729`), and every overrun is the typed `:0x142` / `:0x14F` /
/// `:0x12B` failure class.
pub fn decompress_chunk(chunk: &[u8], out: &mut [u8]) -> Result<usize> {
    if chunk.len() <= 2 {
        // decompress.cpp :0xE9 (chunk_len <= 2)
        return Err(Error::parse("lznt1 chunk carries no payload", 0));
    }
    let header = u16::from_le_bytes([chunk[0], chunk[1]]);
    let total = chunk_total(header);
    if total > chunk.len() {
        // The driver guarantees chunk_len == total (block < chunk_total is
        // its :0x80 failure); here the shorter input is the same class.
        return Err(Error::parse("lznt1 chunk shorter than its header field", 0));
    }
    if (header as i16) >= 0 {
        // Bit 15 clear: UNCOMPRESSED chunk — payload is `total − 2` bytes
        // copied verbatim after the header (`memcpy @ :25976-25980`), with
        // the `out_cap < chunk_total − 2 → :0x14F` bound (:25971-25975).
        let payload = total - 2;
        if out.len() < payload {
            // decompress.cpp :0x14F
            return Err(Error::parse("lznt1 uncompressed chunk overruns output", 0));
        }
        out[..payload].copy_from_slice(&chunk[2..2 + payload]);
        return Ok(payload);
    }
    // Bit 15 set: COMPRESSED chunk — token stream after the header.
    let mut ip = 2usize;
    let mut op = 0usize;
    'chunks: while ip < total {
        let flags = chunk[ip];
        ip += 1;
        for k in 0..TOKENS_PER_DESCRIPTOR {
            if flags >> k & 1 == 0 {
                // Literal token: one byte.
                if ip >= total {
                    // Malformed chunk: the token stream ended inside a
                    // descriptor group. The reference reads past the chunk
                    // (C++ UB, no documented bound) — this port stops
                    // (documented interpretation, PARITY-DELTAS).
                    break 'chunks;
                }
                if out.len() <= op {
                    // decompress.cpp :0x142
                    return Err(Error::parse("lznt1 literal overruns output", 0));
                }
                out[op] = chunk[ip];
                op += 1;
                ip += 1;
            } else {
                // Copy token: 2 bytes, little-endian.
                if ip + 2 > total {
                    break 'chunks;
                }
                let token = u16::from_le_bytes([chunk[ip], chunk[ip + 1]]);
                ip += 2;
                // Position scale: n = halvings of (out_pos − 1) until <= 15
                // (:25930-25932).
                let n = position_scale(op);
                let len = (token as usize & (0xFFFu32 >> n) as usize) + 3; // :25933
                                                                           // Displacement: high (4 + n) bits, stored as disp − 1
                                                                           // (:25937 — the encoder writes (disp−1)·multiplier,
                                                                           // `[NL] :276-300`).
                let disp = (token >> (12 - n)) as usize;
                if op + len > out.len() {
                    // decompress.cpp :0x12B
                    return Err(Error::parse("lznt1 copy overruns output", 0));
                }
                for i in 0..len {
                    // Read index = `op − disp − 1 + i` (:25942-25961 — the
                    // sheet's `(src+i−1 < 1) ? 0` guard is the decompile's
                    // 1-based pointer form: in 0-based terms the zero-fill
                    // covers only a NEGATIVE source index, the "undersized
                    // history" tolerance; the encoder mirror's round trip
                    // (below) pins this reading).
                    let read_index = op as i64 - disp as i64 - 1 + i as i64;
                    let b = if read_index < 0 {
                        0
                    } else {
                        out[read_index as usize]
                    };
                    out[op + i] = b;
                }
                op += len;
            }
        }
    }
    Ok(op)
}

/// `n = 0; for (p = out_pos − 1; p > 15; p >>= 1) n++` (@ :25930-25932) —
/// the number of halvings of `out_pos − 1` until it fits in 4 bits.
#[inline]
fn position_scale(out_pos: usize) -> u32 {
    let mut p = out_pos as i64 - 1;
    let mut n = 0u32;
    while p > 15 {
        p >>= 1;
        n += 1;
    }
    n
}

/// Decompress a compressed-$DATA stream, one compression unit at a time
/// (`FUN_180020e90 @ :25644-25768`).
///
/// `unit` is the compression-unit size in bytes (the attribute's
/// `+0x22` field interpreted as `2^field × bytes-per-cluster` — the value
/// that reconciles the corpus's two own unit sites on default volumes, see
/// the integration in `recover`; `0` is the driver's `:0x1D` refusal).
///
/// Unit framing, byte-exact with the reference:
/// - a unit whose first `u16` is ZERO is STORED RAW — the whole unit is
///   copied verbatim (`@ :25710-25712`);
/// - otherwise chunks are decoded back-to-back while
///   `(cursor − block_start) + 2 < block`, each chunk `chunk_total` bytes,
///   a chunk larger than the block is the `:0x80` failure, and the walk
///   stops early if the next `u16` would be zero (`@ :25731-25735`).
pub fn decompress_stream(src: &[u8], unit: usize, dst: &mut Vec<u8>) -> Result<()> {
    if unit == 0 {
        // decompress.cpp :0x1D — the caller's compression unit is zero
        return Err(Error::parse("lznt1 compression unit is zero", 0));
    }
    let mut offset = 0usize;
    while offset < src.len() {
        let block = unit.min(src.len() - offset);
        if block < 2 {
            // decompress.cpp :0x6B — a block must at least carry a chunk
            // header.
            return Err(Error::parse(
                "lznt1 unit tail shorter than a chunk header",
                offset,
            ));
        }
        let first = u16::from_le_bytes([src[offset], src[offset + 1]]);
        if first == 0 {
            // Zero-header unit: stored raw (:25710-25712).
            dst.extend_from_slice(&src[offset..offset + block]);
        } else {
            let mut cursor = offset;
            // while (cursor − block_start) < block − 2 (:25718)
            while cursor - offset + 2 < block {
                let header = u16::from_le_bytes([src[cursor], src[cursor + 1]]);
                let total = chunk_total(header);
                if block < total {
                    // decompress.cpp :0x80
                    return Err(Error::parse("lznt1 chunk larger than its unit", cursor));
                }
                let chunk = &src[cursor..cursor + total];
                let before = dst.len();
                dst.resize(before + CHUNK_OUT_CAP, 0);
                let produced = decompress_chunk(chunk, &mut dst[before..])?;
                dst.truncate(before + produced);
                cursor += total;
                // Stop early if the next chunk header would be zero
                // (:25731-25735).
                if cursor + 2 <= offset + block {
                    let next = u16::from_le_bytes([src[cursor], src[cursor + 1]]);
                    if next == 0 {
                        break;
                    }
                }
            }
        }
        offset += unit;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Fixture encoder (test-support only)
// ---------------------------------------------------------------------------

/// Build one valid LZNT1 chunk from the corpus's own format constants
/// (`[NL] FUN_1800012b0 @ :143-560`): one descriptor byte per 8 tokens,
/// LSB first (:488-504); token = `(len − 3) & mask | (disp − 1) ·
/// multiplier` over the 9-scale table (:276-300); compressed-chunk header
/// `0xB000 | ((total − 3) & 0xFFF)` (:567-570); incompressible inputs fall
/// back to the uncompressed-chunk form (payload + 2 header, bit 15 clear).
///
/// The match strategy is a plain greedy longest-match search — NOT the
/// reference's hash-chain `LZNT1FindMatchStandard` (REF-NTFSLIB §1.5);
/// any valid LZNT1 encoding decodes identically, so the fixture builder
/// only needs format validity. Used by the round-trip tests and the
/// testkit's compressed-file fixtures — never by any recovery path.
pub fn encode_chunk_for_fixtures(input: &[u8]) -> Vec<u8> {
    let mut groups: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut desc = 0u8;
    let mut used = 0usize;
    let mut body: Vec<u8> = Vec::new();
    let mut i = 0usize;
    let mut op = 0usize; // decoder output position (position-scale input)
    while i < input.len() {
        let n = position_scale(op);
        let mask = (0xFFFu32 >> n) as usize;
        let max_len = mask + 3;
        let max_disp = ((0xFu64 << n) + 1) as usize;
        let mut best_len = 0usize;
        let mut best_disp = 0usize;
        if op > 0 {
            let start = op.saturating_sub(max_disp);
            let mut s = start;
            while s <= op && s < input.len() {
                let mut l = 0usize;
                while i + l < input.len()
                    && l < max_len
                    && s + l < op
                    && input[s + l] == input[i + l]
                {
                    l += 1;
                }
                if l > best_len {
                    best_len = l;
                    best_disp = op - s;
                    if best_len == max_len {
                        break;
                    }
                }
                s += 1;
            }
        }
        if best_len >= 3 {
            let token = (((best_disp - 1) << (12 - n)) | ((best_len - 3) & mask)) as u16;
            desc |= 1 << used;
            body.extend_from_slice(&token.to_le_bytes());
            op += best_len;
            i += best_len;
        } else {
            body.push(input[i]);
            op += 1;
            i += 1;
        }
        used += 1;
        if used == 8 {
            groups.push((desc, std::mem::take(&mut body)));
            desc = 0;
            used = 0;
        }
    }
    if used > 0 {
        groups.push((desc, body));
    }
    let mut wire: Vec<u8> = Vec::new();
    for (d, group_body) in &groups {
        wire.push(*d);
        wire.extend_from_slice(group_body);
    }
    if !input.is_empty() && 2 + wire.len() >= input.len() {
        // No saving: the uncompressed-chunk form (payload + 2 header,
        // bit 15 clear — total = payload + 2).
        let payload = input.len();
        let header = ((payload + 2) - 3) & 0xFFF;
        let mut out = Vec::with_capacity(payload + 2);
        out.extend_from_slice(&(header as u16).to_le_bytes());
        out.extend_from_slice(input);
        return out;
    }
    let total = 2 + wire.len();
    let header = 0xB000u16 | (((total - 3) & 0xFFF) as u16);
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&header.to_le_bytes());
    out.extend_from_slice(&wire);
    out
}

/// Build a compressed-$DATA stream: `unit`-sized blocks, each holding LZNT1
/// chunks (input capped at 0x1000 bytes per chunk — the compressor's cap,
/// `[NL] :188-190`); every unit except the last is padded to exactly
/// `unit` bytes (the driver advances whole units, `offset += *unit_p` @
/// :25759-25760); the padding is decode-neutral (the walk's next-u16==0
/// early stop, :25731-25735). Fixture-builder only.
pub fn encode_stream_for_fixtures(src: &[u8], unit: usize) -> Vec<u8> {
    let units = src.len().div_ceil(unit);
    let mut out = Vec::new();
    for (idx, block) in src.chunks(unit).enumerate() {
        let mut unit_bytes = Vec::new();
        for chunk in block.chunks(0x1000) {
            unit_bytes.extend_from_slice(&encode_chunk_for_fixtures(chunk));
        }
        let is_last = idx == units - 1;
        if is_last {
            out.extend_from_slice(&unit_bytes);
        } else {
            // Inter-unit padding to the exact unit size.
            unit_bytes.resize(unit, 0);
            out.extend_from_slice(&unit_bytes);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncompressed_chunk_round_trips() {
        // Bit 15 clear: payload = (h & 0xFFF) + 1 = total − 2 copied raw.
        let payload = b"uncompressed payload!!";
        let total = payload.len() + 2;
        let header = ((total - 3) & 0xFFF) as u16; // bit 15 clear
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&header.to_le_bytes());
        chunk.extend_from_slice(payload);
        let mut out = vec![0u8; CHUNK_OUT_CAP];
        let n = decompress_chunk(&chunk, &mut out).unwrap();
        assert_eq!(n, payload.len());
        assert_eq!(&out[..n], payload);
    }

    /// Wire-interleave a run of literal bytes: one `0x00` descriptor byte
    /// precedes each group of up to 8 literal tokens (:25912 + :488-504 —
    /// descriptors cover 8 tokens, LSB first).
    fn literal_wire(literals: &[u8]) -> Vec<u8> {
        let mut wire = Vec::new();
        for group in literals.chunks(8) {
            wire.push(0x00);
            wire.extend_from_slice(group);
        }
        wire
    }

    #[test]
    fn literals_only_chunk_round_trips() {
        // A compressed chunk with only literal tokens: descriptors every 8
        // tokens, then the bytes.
        let payload: Vec<u8> = (0..=17u8).collect();
        let body = literal_wire(&payload);
        let total = 2 + body.len();
        let header = 0xB000u16 | (((total - 3) & 0xFFF) as u16);
        let chunk = [&header.to_le_bytes()[..], &body].concat();
        let mut out = vec![0u8; CHUNK_OUT_CAP];
        let n = decompress_chunk(&chunk, &mut out).unwrap();
        assert_eq!(n, payload.len());
        assert_eq!(&out[..n], &payload);
    }

    #[test]
    fn copy_token_decodes_with_position_scale_zero() {
        // out_pos − 1 <= 15 → n = 0: token = (disp − 1) << 12 | (len − 3).
        // Descriptor 0b10 (token index 1 is a copy): a literal, then the
        // copy token, then a literal.
        let disp = 1usize; // repeat the byte right before
        let len = 4usize;
        let token = (((disp - 1) << 12) | (len - 3)) as u16;
        let mut body: Vec<u8> = vec![0b10];
        body.push(b'a'); // literal (token 0)
        body.extend_from_slice(&token.to_le_bytes()); // copy token (token 1)
        body.push(b'z'); // literal (token 2)
        let total = 2 + body.len();
        let header = 0xB000u16 | (((total - 3) & 0xFFF) as u16);
        let chunk = [&header.to_le_bytes()[..], &body].concat();
        let mut out = vec![0u8; CHUNK_OUT_CAP];
        let n = decompress_chunk(&chunk, &mut out).unwrap();
        assert_eq!(n, 6);
        assert_eq!(&out[..n], b"aaaaaz");
    }

    #[test]
    fn copy_token_reads_zero_before_chunk_start() {
        // A copy with displacement beyond the produced history reads ZEROS
        // (the reference's tolerant window, :25942-25961).
        let disp = 9usize; // only 1 byte of history exists
        let len = 4usize;
        let token = (((disp - 1) << 12) | (len - 3)) as u16;
        let mut body: Vec<u8> = vec![0b10];
        body.push(b'x'); // literal
        body.extend_from_slice(&token.to_le_bytes()); // copy token
        let total = 2 + body.len();
        let header = 0xB000u16 | (((total - 3) & 0xFFF) as u16);
        let chunk = [&header.to_le_bytes()[..], &body].concat();
        let mut out = vec![0u8; CHUNK_OUT_CAP];
        let n = decompress_chunk(&chunk, &mut out).unwrap();
        // history = "x" (1 byte); disp 9 → the source runs before the chunk
        // start; those bytes read as 0.
        assert_eq!(n, 5);
        assert_eq!(&out[..n], &[0x78, 0, 0, 0, 0]);
    }

    #[test]
    fn guard_short_chunk_rejected() {
        assert!(decompress_chunk(&[0x00], &mut [0u8; 8]).is_err());
        assert!(decompress_chunk(&[0x00, 0x00], &mut [0u8; 8]).is_err());
    }

    #[test]
    fn guard_output_too_small_rejected() {
        let payload = b"twelve bytes";
        let total = payload.len() + 2;
        let header = ((total - 3) & 0xFFF) as u16;
        let chunk = [&header.to_le_bytes()[..], payload].concat();
        // out smaller than the payload → the :0x14F class.
        let mut out = vec![0u8; 4];
        assert!(decompress_chunk(&chunk, &mut out).is_err());
    }

    #[test]
    fn encoder_mirror_round_trips() {
        // Round-trip: compress with the corpus encoder constants, decompress
        // with the port, byte equality — real copy tokens at progressing
        // position scales plus incompressible (literal-only) inputs.
        let cases: Vec<Vec<u8>> = vec![
            b"aaaaaaaaaaaaaaaaaaaabbbbbbbaaaaaaaaaaaa".to_vec(),
            (0..200u32).map(|i| (i % 7) as u8).collect(),
            (0..300u32).map(|i| i as u8).collect(),
            vec![0x41u8; 4096],
            b"abc".to_vec(),
        ];
        for input in cases {
            let chunk = encode_chunk_for_fixtures(&input);
            let mut out = vec![0u8; CHUNK_OUT_CAP];
            let n = decompress_chunk(&chunk, &mut out).unwrap();
            assert_eq!(&out[..n], &input[..], "round-trip failed for {input:?}");
        }
    }

    #[test]
    fn zero_header_unit_copied_raw() {
        // A unit whose first u16 is zero is stored raw (:25710-25712).
        let mut src = vec![0u8; 16];
        src[4] = 0xAA; // arbitrary content — copied verbatim
        let mut dst = Vec::new();
        decompress_stream(&src, 16, &mut dst).unwrap();
        assert_eq!(dst, src);
    }

    #[test]
    fn stream_units_decode_back_to_back() {
        // Unit 1: a compressed chunk padded with raw bytes to the unit
        // size; unit 2: a zero-header (raw) unit. The stream decoder walks
        // both.
        let payload = b"0123456789abcdef"; // 16 bytes
        let body = literal_wire(payload); // two descriptor groups
        let chunk_len = 2 + body.len();
        let unit = 32usize;
        let header = 0xB000u16 | (((chunk_len - 3) & 0xFFF) as u16);
        let mut src = Vec::new();
        src.extend_from_slice(&header.to_le_bytes());
        src.extend_from_slice(&body);
        // Pad the rest of unit 1 with zeros: the walk's next-u16==0 check
        // breaks the chunk loop there (:25731-25735), so the padding does
        // not contribute output.
        src.resize(unit, 0);
        let raw_unit = {
            let mut u = [0xBBu8; 32];
            // A raw unit's first u16 must be zero to take the stored-raw
            // path; the rest is arbitrary.
            u[0] = 0;
            u[1] = 0;
            u
        };
        src.extend_from_slice(&raw_unit);
        let mut dst = Vec::new();
        decompress_stream(&src, unit, &mut dst).unwrap();
        assert_eq!(&dst[..payload.len()], payload);
        assert_eq!(&dst[payload.len()..], &raw_unit[..]);
    }

    #[test]
    fn stream_unit_zero_rejected() {
        let mut dst = Vec::new();
        assert!(decompress_stream(&[1u8, 2u8, 3u8], 0, &mut dst).is_err());
    }

    #[test]
    fn stream_chunk_larger_than_unit_rejected() {
        // A compressed chunk whose header field exceeds the unit → :0x80.
        let header = 0xB000u16 | 0x0FFu16; // total = 0x0FF + 3 = 258
        let mut src = vec![0u8; 260];
        src[0] = (header & 0xFF) as u8;
        src[1] = (header >> 8) as u8;
        let mut dst = Vec::new();
        assert!(decompress_stream(&src, 64, &mut dst).is_err());
    }

    #[test]
    fn long_run_position_scale_progresses() {
        // 0x41 × 4096 produces copies at out positions beyond 16, 32, … —
        // the position scale must progress for the round-trip to hold; the
        // encoder-mirror test covers it, this pins a 1 KiB variant.
        let input = vec![0x58u8; 1024];
        let chunk = encode_chunk_for_fixtures(&input);
        let mut out = vec![0u8; CHUNK_OUT_CAP];
        let n = decompress_chunk(&chunk, &mut out).unwrap();
        assert_eq!(n, input.len());
        assert_eq!(&out[..n], &input[..]);
    }
}
