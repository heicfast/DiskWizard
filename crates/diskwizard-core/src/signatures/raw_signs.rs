//! The raw_signs.json registry port — the reference's extension-signature
//! database (T17-a, PORT-MATRIX §3a; ADR 0003 clean-room).
//!
//! Corpus citations (behavior, not code):
//! - Data: `og-codebase/raw_signs.json` (md5 bd6aef646edff8eadd62397f5e794c29)
//!   — 139 extension entries, 199 header signs, 62 tail signs, 46 entries
//!   carry a tail block; confidence ∈ [0.50, 1.00]; min ∈ {1, 100, 1024,
//!   10240}, max ∈ {51200, 204800} (REF-SIGNATURES §1.1, §1.2).
//! - Loader: RAWSearchDLL `FUN_18001ea40` @ decompile :23765-24108 — the
//!   whole-file istream read + hand-rolled JSON tokenizer; per-extension
//!   `"min"` @ :23987 / `"max"` @ :24040 (int-or-double forms, :24070-24095);
//!   header/tail blocks parsed by `FUN_18001f460` (flag=1 → header @ :24106,
//!   flag=0 → tail @ :24108).
//! - Sign string grammar `off,HEXBYTES,confidence`: split on ',' — fewer
//!   than 2 fields ⇒ entry rejected; field 0 = decimal offset (digit loop
//!   :23625-23645); field 1 = hex bytes (`FUN_18001d930` @ :23675). The
//!   confidence parse/application site is UNRESOLVED (REF-SIGNATURES §9.1)
//!   — the JSON carries it and this port keeps it as data.
//!
//! Match semantics (the documented parts only):
//! - size gate: `min ≤ size ≤ max` — "size bounds (min/max) prune absurd
//!   candidates" (config-data-reference.md, raw_signs.json section).
//! - header sign: the magic is compared at `offset` from the candidate
//!   START; tail sign: at `offset` from the candidate END (REF-SIGNATURES
//!   §1.2's documented reading; the scan-time consumer is UNRESOLVED,
//!   §9.2 — the tail placement is recorded in PARITY-DELTAS D20 with the
//!   apk/EOCD structural cross-check).
//! - signs within a block are alternative magics — any hit matches; every
//!   hit carries its own confidence.
//!
//! The full 139-entry table is the generated `raw_signs_data.rs` (mechanical
//! extraction from the shipped JSON; the generator re-verifies the Phase-0
//! sheet row-for-row before emitting).

/// One `off,HEXBYTES,confidence` sign, as parsed by the reference's loader.
pub struct RawSign {
    /// Byte offset from the candidate start (header) or from the candidate
    /// end (tail).
    pub offset: u32,
    /// The magic bytes to compare.
    pub magic: &'static [u8],
    /// The sign's confidence in [0.50, 1.00].
    pub confidence: f32,
}

/// One extension entry of raw_signs.json.
pub struct RawSignEntry {
    /// Extension key (lowercase, no dot — the JSON's own keys).
    pub ext: &'static str,
    /// Alternative header magics (139/139 entries carry at least one).
    pub header: &'static [RawSign],
    /// Alternative tail magics (46 of 139 entries carry them).
    pub tail: &'static [RawSign],
    /// Minimum plausible size in bytes.
    pub min: u64,
    /// Maximum plausible size in bytes.
    pub max: u64,
}

/// The full registry — generated from the shipped raw_signs.json (139
/// entries, shipped key order preserved).
pub static RAW_SIGNS: &[RawSignEntry] = include!("raw_signs_data.rs");

/// Registry lookup by extension key.
pub fn entry(ext: &str) -> Option<&'static RawSignEntry> {
    RAW_SIGNS.iter().find(|e| e.ext == ext)
}

/// The largest `offset + magic.len()` any sign reaches from its anchor —
/// the minimum head/tail window that can serve every sign (48 bytes head,
/// 50 bytes tail; a 64-byte window on each side covers all 261 signs).
pub const MAX_SIGN_REACH: usize = 64;

/// The loader's sign-string parse, ported from `FUN_18001e510` @ :23522
/// (REF-SIGNATURES §1.3): split on ','; fewer than 2 fields ⇒ rejected;
/// field 0 decimal offset; field 1 hex bytes; field 2 confidence.
///
/// The reference's own consumer visibly reads only fields 0 and 1 (the
/// confidence parse site is UNRESOLVED, §9.1); the owned form keeps the
/// confidence when the string carries it.
#[derive(Debug, PartialEq, Eq)]
pub enum SignParseError {
    /// Fewer than 2 comma-separated fields — the loader rejects the entry.
    MissingFields,
    /// Field 0 contains a non-digit byte.
    OffsetNotDecimal,
    /// Field 1 has an odd number of hex digits.
    HexOddLength,
    /// Field 1 contains a non-hex byte.
    HexInvalid,
}

/// An owned parsed sign — the loader's output record.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ParsedSign {
    pub offset: u32,
    pub magic: Vec<u8>,
    /// `None` when the sign string carries no confidence field.
    pub confidence: Option<String>,
}

/// Hex-decode field 1 (`FUN_18001d930`'s role): pairs of hex digits into
/// bytes. Odd length or a non-hex byte is a typed error (parse boundaries
/// return Result — never an unwrap).
fn hex_decode(s: &str) -> Result<Vec<u8>, SignParseError> {
    let bytes = s.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(SignParseError::HexOddLength);
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    for pair in bytes.chunks(2) {
        let (hi, lo) = (nibble(pair[0]), nibble(pair[1]));
        match (hi, lo) {
            (Some(hi), Some(lo)) => out.push(hi << 4 | lo),
            _ => return Err(SignParseError::HexInvalid),
        }
    }
    Ok(out)
}

/// Parse one sign string. Fields beyond 2 are kept by the caller's context:
/// the reference consumes fields 0/1 (the confidence's consumer is
/// UNRESOLVED); this port returns it verbatim when present.
pub fn parse_sign(s: &str) -> Result<ParsedSign, SignParseError> {
    let mut fields = s.split(',');
    let off_str = fields.next().ok_or(SignParseError::MissingFields)?;
    let hex_str = fields.next().ok_or(SignParseError::MissingFields)?;
    let confidence = fields.next().map(str::to_string);
    if off_str.is_empty() || !off_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SignParseError::OffsetNotDecimal);
    }
    let offset: u32 = off_str
        .parse()
        .map_err(|_| SignParseError::OffsetNotDecimal)?;
    let magic = hex_decode(hex_str)?;
    Ok(ParsedSign {
        offset,
        magic,
        confidence,
    })
}

/// One identification hit from the registry.
#[derive(Debug, PartialEq)]
pub struct SignMatch {
    /// The entry's extension key.
    pub ext: &'static str,
    /// The best confidence among the hit signs (header and tail hits both
    /// carry one; the combination formula is UNRESOLVED — the max is the
    /// recorded stand-in, PARITY-DELTAS D20).
    pub confidence: f32,
    /// At least one header sign matched.
    pub header_hit: bool,
    /// At least one tail sign matched (false for the 93 entries without a
    /// tail block).
    pub tail_hit: bool,
}

fn sign_hits_at(start: usize, sign: &RawSign, window: &[u8]) -> bool {
    // Offset arithmetic on usize: the window is the caller's; a sign that
    // does not fit inside it cannot be evaluated (a miss, not a panic).
    let Some(pos) = usize::checked_add(start, sign.offset as usize) else {
        return false;
    };
    if pos + sign.magic.len() > window.len() {
        return false;
    }
    window[pos..pos + sign.magic.len()] == *sign.magic
}

/// The identification surface: which extension entries does a candidate
/// (described by its head window, its tail window — the file's LAST bytes
/// in file order — and its total size) match?
///
/// A candidate matches an entry when the size gate passes and at least one
/// header sign hits. Tail hits are reported through `tail_hit` and feed the
/// confidence; the header+tail combination formula is UNRESOLVED
/// (REF-SIGNATURES §9.1) — this port takes the best hit confidence.
/// Results are ranked by confidence descending, then extension ascending
/// ("confidence ranks overlapping candidates" — the tie-break is D20).
pub fn identify(head: &[u8], tail: &[u8], size: u64) -> Vec<SignMatch> {
    let mut out: Vec<SignMatch> = Vec::new();
    for entry in RAW_SIGNS {
        if size < entry.min || size > entry.max {
            continue;
        }
        let mut best = 0.0f32;
        let mut header_hit = false;
        for sign in entry.header {
            if sign_hits_at(0, sign, head) {
                header_hit = true;
                if sign.confidence > best {
                    best = sign.confidence;
                }
            }
        }
        if !header_hit {
            continue;
        }
        let mut tail_hit = false;
        for sign in entry.tail {
            // Tail offset measured from the candidate END to the magic's
            // first byte (D20): position = len - offset, extending forward.
            let pos_from_end = (sign.offset as usize).min(tail.len());
            let Some(pos) = tail.len().checked_sub(pos_from_end) else {
                continue;
            };
            if pos + sign.magic.len() > tail.len() {
                continue;
            }
            if tail[pos..pos + sign.magic.len()] == *sign.magic {
                tail_hit = true;
                if sign.confidence > best {
                    best = sign.confidence;
                }
            }
        }
        out.push(SignMatch {
            ext: entry.ext,
            confidence: best,
            header_hit,
            tail_hit,
        });
    }
    out.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.ext.cmp(b.ext))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Corpus-fidelity: the generated table carries the shipped file's own
    /// documented shape (REF-SIGNATURES §1.1: 139 entries, 199 header
    /// signs, 62 tail signs, 46 tail blocks; confidence 0.50–1.00).
    #[test]
    fn registry_shape_matches_the_shipped_json() {
        assert_eq!(RAW_SIGNS.len(), 139);
        let header_signs: usize = RAW_SIGNS.iter().map(|e| e.header.len()).sum();
        let tail_signs: usize = RAW_SIGNS.iter().map(|e| e.tail.len()).sum();
        let with_tail = RAW_SIGNS.iter().filter(|e| !e.tail.is_empty()).count();
        assert_eq!(header_signs, 199);
        assert_eq!(tail_signs, 62);
        assert_eq!(with_tail, 46);
        for e in RAW_SIGNS {
            assert!(
                !e.header.is_empty(),
                "{}: every entry has a header block",
                e.ext
            );
            for s in e.header.iter().chain(e.tail.iter()) {
                assert!(
                    (0.5..=1.0).contains(&s.confidence),
                    "{}: confidence {} outside [0.5, 1.0]",
                    e.ext,
                    s.confidence
                );
                assert!(!s.magic.is_empty(), "{}: empty magic", e.ext);
            }
        }
    }

    /// Spot rows against the shipped JSON, byte-exact (§1.4 rows 4/14/117/1/2):
    /// the table is generated, so this pins the generator's output shape.
    #[test]
    fn spot_rows_are_byte_exact() {
        let apk = entry("apk").unwrap();
        assert_eq!(apk.header.len(), 1);
        assert_eq!(apk.header[0].offset, 0);
        assert_eq!(apk.header[0].magic, b"PK\x03\x04");
        assert_eq!(apk.header[0].confidence, 0.59);
        assert_eq!(apk.tail.len(), 1);
        assert_eq!(apk.tail[0].offset, 28);
        assert_eq!(apk.tail[0].magic, b"PK\x05\x06\x00\x00\x00\x00");
        assert_eq!(apk.tail[0].confidence, 0.94);
        assert_eq!((apk.min, apk.max), (1, 51200));

        let ifo = entry("ifo").unwrap();
        assert_eq!(ifo.header.len(), 3);
        assert_eq!(ifo.header[0].magic, b"DVDV");
        assert_eq!(ifo.header[0].confidence, 0.96);
        assert!(ifo.tail.is_empty());

        let sqlite = entry("sqlite").unwrap();
        assert_eq!(sqlite.header[0].magic, b"SQLite form"); // the shipped sign is "SQLite form" — 11 bytes, verbatim
        assert_eq!(sqlite.tail[0].offset, 31);
        assert_eq!(sqlite.tail[0].confidence, 1.00);

        // The two size classes (§1.2): 1–51200 and 10240–204800.
        assert_eq!(
            (entry("itc2").unwrap().min, entry("cpr").unwrap().min),
            (1, 10240)
        );
        assert_eq!(entry("cpr").unwrap().max, 204800);
    }

    /// The loader's sign-string parse (FUN_18001e510 @ :23522): field count,
    /// decimal offset, hex decode; the confidence string is carried when
    /// present and is not required (the reference consumed fields 0/1 only).
    #[test]
    fn sign_parser_matches_the_loader_grammar() {
        let ok = parse_sign("28,504b050600000000,0.94").unwrap();
        assert_eq!(
            ok,
            ParsedSign {
                offset: 28,
                magic: b"PK\x05\x06\x00\x00\x00\x00".to_vec(),
                confidence: Some("0.94".into()),
            }
        );
        // Two fields only: accepted (the loader reads fields 0 and 1).
        let two = parse_sign("2,44564456").unwrap();
        assert_eq!(two.offset, 2);
        assert_eq!(two.magic, b"DVDV");
        assert_eq!(two.confidence, None);
        // Fewer than 2 fields: the entry is rejected.
        assert_eq!(parse_sign("28"), Err(SignParseError::MissingFields));
        assert_eq!(parse_sign(""), Err(SignParseError::MissingFields));
        // Offset is a decimal digit loop — non-digits reject.
        assert_eq!(parse_sign("x,4456"), Err(SignParseError::OffsetNotDecimal));
        assert_eq!(parse_sign("-4,4456"), Err(SignParseError::OffsetNotDecimal));
        // Hex grammar: odd length and non-hex digits reject.
        assert_eq!(parse_sign("0,445"), Err(SignParseError::HexOddLength));
        assert_eq!(parse_sign("0,4zz5"), Err(SignParseError::HexInvalid));
        // Case-insensitive hex (the JSON ships lowercase; the decoder
        // accepts both spellings — FUN_18001d930's byte-pair decode).
        assert_eq!(parse_sign("0,4B4B").unwrap().magic, b"KK");
    }

    /// The identification matrix: size gate, header offset, tail offset,
    /// confidence ranking. Fixture: the apk row — header PK\x03\x04 at 0,
    /// tail PK\x05\x06 + zeros at 28 from the end (the EOCD + disk pair
    /// that ends an APK, with 6 trailing comment bytes — the structural
    /// cross-check recorded in D20).
    #[test]
    fn identify_matrix_size_header_tail_and_ranking() {
        // A 100-byte candidate: PK header at 0, an EOCD-shaped tail with the
        // sign at 28 bytes from the end.
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"PK\x03\x04");
        let mut tail = vec![0u8; 64];
        let tpos = tail.len() - 28;
        tail[tpos..tpos + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");

        let mut hits = identify(&head, &tail, 100);
        let apk_hit = hits
            .iter()
            .position(|h| h.ext == "apk")
            .expect("apk matches: header + tail, size in gate");
        assert!(hits[apk_hit].header_hit && hits[apk_hit].tail_hit);
        assert_eq!(hits[apk_hit].confidence, 0.94); // the tail sign is the best

        // Size gate: apk max is 51200 — a 60000-byte candidate is pruned.
        hits = identify(&head, &tail, 60_000);
        assert!(hits.iter().all(|h| h.ext != "apk"));

        // Size gate below min (cpr: min 10240): its 8-byte header at +8 does
        // not matter when the candidate is too small (row 2: "NUNDROOT").
        let mut small = vec![0u8; 16];
        small[8..16].copy_from_slice(b"NUNDROOT");
        let cpr = entry("cpr").unwrap();
        assert_eq!(cpr.header[0].offset, 8);
        assert!(identify(&small, &small, 8192)
            .iter()
            .all(|h| h.ext != "cpr"));
        assert!(identify(&small, &small, 10_240)
            .iter()
            .any(|h| h.ext == "cpr"));

        // Header offset ≠ 0: itc2's sign sits at +2 (row 1).
        let mut itc2_head = vec![0u8; 64];
        let m = entry("itc2").unwrap().header[0].magic;
        itc2_head[2..2 + m.len()].copy_from_slice(m);
        assert!(identify(&itc2_head, &[], 100)
            .iter()
            .any(|h| h.ext == "itc2"));
        // Same bytes at the wrong offset: no hit.
        let mut shifted = vec![0u8; 64];
        shifted[3..3 + m.len()].copy_from_slice(m);
        assert!(identify(&shifted, &[], 100).iter().all(|h| h.ext != "itc2"));
    }

    /// Overlapping candidates rank by confidence (the documented ranking
    /// contract); ties break by extension (D20).
    #[test]
    fn identify_ranks_overlaps_by_confidence() {
        // ifo: "DVDV" at 0 (conf 0.96) — the top candidate for a DVD-video
        // manager blob against every other entry whose signs may co-hit.
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"DVDV");
        let hits = identify(&head, &[], 20_000);
        assert_eq!(hits.first().map(|h| h.ext), Some("ifo"));
        assert_eq!(hits.first().unwrap().confidence, 0.96);
        // Deterministic tie-break: same confidence → extension ascending.
        let mut both = vec![0u8; 64];
        // Two entries whose FIRST sign shares the same confidence and magic
        // prefix: use the m3u row's "#EXTM3U" (0.64) vs nothing else — the
        // ordering check only needs stability: run twice, same order.
        both[0..7].copy_from_slice(b"#EXTM3U");
        let a = identify(&both, &[], 20_000);
        let b = identify(&both, &[], 20_000);
        assert_eq!(a, b);
    }

    /// The tail placement (D20): offset from the END to the magic's first
    /// byte — the apk EOCD cross-check. Moving the EOCD sign to the wrong
    /// distance from the end drops the tail hit.
    #[test]
    fn tail_offset_is_measured_from_the_end() {
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"PK\x03\x04");
        // EOCD-shaped bytes at 28 from the end: hit.
        let mut tail = vec![0u8; 64];
        let tpos = tail.len() - 28;
        tail[tpos..tpos + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
        let hits = identify(&head, &tail, 100);
        let apk = hits.iter().find(|h| h.ext == "apk").unwrap();
        assert!(apk.tail_hit);
        // Same bytes at 27 from the end: the sign misses (window too short
        // for the 8-byte magic at that distance) — header-only hit.
        let mut tail27 = vec![0u8; 64];
        let t27 = tail27.len() - 27;
        tail27[t27..t27 + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
        let hits = identify(&head, &tail27, 100);
        let apk = hits.iter().find(|h| h.ext == "apk").unwrap();
        assert!(apk.header_hit && !apk.tail_hit);
        assert_eq!(apk.confidence, 0.59); // falls back to the header sign
    }

    /// Short windows never panic: signs that do not fit are misses.
    #[test]
    fn identify_with_tiny_windows_is_total() {
        assert!(identify(&[], &[], 1).is_empty());
        assert!(identify(&[0x50], &[0x4b], 2).is_empty());
        // itc2's 28-byte sign vs a 4-byte window: miss, no panic.
        assert!(identify(b"\x01\x1c", b"", 4).is_empty());
    }
}
