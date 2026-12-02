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
//! Match semantics — code-pinned by worklog/T17-SEMANTICS.md (the agent-C
//! dig into the decompile, which resolved REF-SIGNATURES §9.1/§9.2):
//! - size gate: min/max are KiB — every reference gate compares the
//!   candidate size against the JSON value `<< 10` (§1.4, G:25269/:25318);
//!   a `max` of 0 means the 500 MiB default cap (0x1f400000, G:25320).
//! - header sign: compared at `candidate + offset` (§1.2, G:24727).
//! - tail sign (offset O, length L): lands `(50 − O)` bytes before the
//!   computed end of file — sign window `[SIZE−(50−O), SIZE−(50−O)+L)`
//!   (§1.3, G:25266) — verified against the shipped apk/dotx/uasset/
//!   lrprev/hxt/resw entries.
//! - a header hit gates the candidate; a tail block is REQUIRED when the
//!   entry carries one (§1.6, G:24941/:25186).
//! - overlapping candidates rank by header sign LENGTH descending — the
//!   reference's flat-record sort (sign-length DESC, offset ASC,
//!   first-match-wins — §1.2, FUN_180024770 @ G:28391). The JSON
//!   confidence field is decorative: parsed nowhere, stored nowhere,
//!   applied nowhere (§1.5) — carried here as data, never a rank.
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
    /// Minimum plausible size in KiB (`<< 10` at every reference gate —
    /// T17-SEMANTICS §1.4).
    pub min: u64,
    /// Maximum plausible size in KiB; 0 = the 500 MiB default cap
    /// (T17-SEMANTICS §1.4, G:25318-25327).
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
    /// The winning header sign's JSON confidence — carried DATA only: the
    /// reference parses fields 0/1 and never reads the confidence
    /// (T17-SEMANTICS §1.5). Never used for ranking.
    pub confidence: f32,
    /// The winning header sign's length — the reference's ranking key
    /// (sign-length DESC, T17-SEMANTICS §1.2).
    pub header_sign_len: usize,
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
/// A candidate matches an entry when the KiB size gate passes, at least one
/// header sign hits, and — when the entry carries a tail block — at least
/// one tail sign hits (T17-SEMANTICS §1.4/§1.6). Results are ranked by the
/// winning header sign's length descending (the reference's flat-record
/// sort, §1.2); the carried confidence is data, never a rank (§1.5).
pub fn identify(head: &[u8], tail: &[u8], size: u64) -> Vec<SignMatch> {
    let mut out: Vec<SignMatch> = Vec::new();
    for entry in RAW_SIGNS {
        // KiB gates (T17-SEMANTICS §1.4): min/max compare `<< 10`; a max
        // of 0 = the 500 MiB default cap. Below min or at/above the
        // effective max ⇒ rejected.
        let eff_max = if entry.max == 0 {
            500 * 1024 * 1024
        } else {
            entry.max * 1024
        };
        if size < entry.min * 1024 || size >= eff_max {
            continue;
        }
        // Header match: compare at candidate + offset (§1.2, G:24727). The
        // winning sign = longest matching magic (ties: smaller offset) —
        // the flat-record sort key.
        let mut header_hit = false;
        let mut best_len = 0usize;
        let mut best_off = u32::MAX;
        let mut confidence = 0.0f32;
        for sign in entry.header {
            if sign_hits_at(0, sign, head)
                && (sign.magic.len() > best_len
                    || (sign.magic.len() == best_len && sign.offset < best_off))
            {
                header_hit = true;
                best_len = sign.magic.len();
                best_off = sign.offset;
                confidence = sign.confidence;
            }
        }
        if !header_hit {
            continue;
        }
        // Tail match (§1.3, G:25266): a tail sign (offset O, length L)
        // lands (50 − O) bytes before the computed EOF — inside the tail
        // window (the file's last W bytes) at position W − (50 − O),
        // requiring W ≥ (50 − O) + L.
        let mut tail_hit = false;
        for sign in entry.tail {
            let back = 50usize.saturating_sub(sign.offset as usize);
            let Some(pos) = tail.len().checked_sub(back) else {
                continue;
            };
            if pos + sign.magic.len() > tail.len() {
                continue;
            }
            if tail[pos..pos + sign.magic.len()] == *sign.magic {
                tail_hit = true;
            }
        }
        // A tail block is REQUIRED when the entry carries one (§1.6).
        if !entry.tail.is_empty() && !tail_hit {
            continue;
        }
        out.push(SignMatch {
            ext: entry.ext,
            confidence,
            header_sign_len: best_len,
            header_hit,
            tail_hit,
        });
    }
    out.sort_by(|a, b| {
        b.header_sign_len
            .cmp(&a.header_sign_len)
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

    /// The identification matrix: KiB size gates, header offset, the
    /// (50 − O) tail placement, sign-length ranking. Fixture: the apk row —
    /// header PK\x03\x04 at 0; tail "PK\x05\x06\x00\x00\x00\x00" = the
    /// first 8 bytes of a 22-byte EOCD — O=28 ⇒ (50−28)=22 bytes before
    /// EOF (T17-SEMANTICS §1.3's shipped-entry cross-check).
    #[test]
    fn identify_matrix_size_header_tail_and_ranking() {
        // A 4-KiB candidate (min 1 KiB): PK header at 0, EOCD-shaped tail.
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"PK\x03\x04");
        let mut tail = vec![0u8; 64];
        let tpos = tail.len() - 22;
        tail[tpos..tpos + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");

        let hits = identify(&head, &tail, 4096);
        let apk_hit = hits
            .iter()
            .position(|h| h.ext == "apk")
            .expect("apk matches: header + tail, size in gate");
        assert!(hits[apk_hit].header_hit && hits[apk_hit].tail_hit);
        assert_eq!(hits[apk_hit].header_sign_len, 4);
        assert_eq!(hits[apk_hit].confidence, 0.59); // header sign's carried conf

        // KiB size gate: apk max 51200 = 50 MiB — a 60-MiB candidate is
        // pruned; a 100-byte candidate fails the 1-KiB min.
        assert!(identify(&head, &tail, 60_000_000)
            .iter()
            .all(|h| h.ext != "apk"));
        assert!(identify(&head, &tail, 100).iter().all(|h| h.ext != "apk"));

        // Size gate below min (cpr: min 10240 KiB = 10 MiB): its 8-byte
        // header at +8 does not matter below the gate (row 2: "NUNDROOT").
        let mut small = vec![0u8; 16];
        small[8..16].copy_from_slice(b"NUNDROOT");
        let cpr = entry("cpr").unwrap();
        assert_eq!(cpr.header[0].offset, 8);
        assert!(identify(&small, &small, 8_192_000)
            .iter()
            .all(|h| h.ext != "cpr"));
        // cpr carries a tail block (O=1, 18 bytes) — required (§1.6): it
        // lands (50−1)=49 bytes before EOF, so a full tail window matches.
        let mut cpr_tail = vec![0u8; 80];
        let csign = entry("cpr").unwrap().tail[0].magic;
        let cpos = cpr_tail.len() - 49;
        cpr_tail[cpos..cpos + csign.len()].copy_from_slice(csign);
        assert!(identify(&small, &cpr_tail, 10_485_760)
            .iter()
            .any(|h| h.ext == "cpr"));
        assert!(identify(&small, &small, 10_485_760)
            .iter()
            .all(|h| h.ext != "cpr"));

        // Header offset ≠ 0: itc2's sign sits at +2 (row 1); itc2 has NO
        // tail block — the header hit alone matches (§1.6).
        let mut itc2_head = vec![0u8; 64];
        let m = entry("itc2").unwrap().header[0].magic;
        itc2_head[2..2 + m.len()].copy_from_slice(m);
        assert!(identify(&itc2_head, &[], 2000)
            .iter()
            .any(|h| h.ext == "itc2"));
        // Same bytes at the wrong offset: no hit.
        let mut shifted = vec![0u8; 64];
        shifted[3..3 + m.len()].copy_from_slice(m);
        assert!(identify(&shifted, &[], 2000)
            .iter()
            .all(|h| h.ext != "itc2"));
    }

    /// Overlapping candidates rank by header sign LENGTH descending — the
    /// reference's flat-record sort (T17-SEMANTICS §1.2); the JSON
    /// confidence is carried data, never a rank (§1.5). Ties break by
    /// extension ascending.
    #[test]
    fn identify_ranks_overlaps_by_longest_sign() {
        // ifo: "DVDV" at 0 (4-byte sign, conf 0.96) — the top candidate for
        // a DVD-video manager blob (min 10240 KiB ⇒ a 20-MiB candidate).
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"DVDV");
        let hits = identify(&head, &[], 20_000_000);
        assert_eq!(hits.first().map(|h| h.ext), Some("ifo"));
        assert_eq!(hits.first().unwrap().confidence, 0.96);
        // The longer sign wins the rank regardless of confidence: ifo's
        // second header sign is the 9-byte "DVDVIDEODVD-" (conf 0.90).
        let mut long_head = vec![0u8; 64];
        long_head[0..9].copy_from_slice(b"DVDVIDEO-");
        let hits = identify(&long_head, &[], 20_000_000);
        assert_eq!(hits.first().map(|h| h.ext), Some("ifo"));
        assert_eq!(hits.first().unwrap().header_sign_len, 9);
        // Deterministic order: run twice, same result.
        let mut both = vec![0u8; 64];
        both[0..7].copy_from_slice(b"#EXTM3U");
        let a = identify(&both, &[], 20_000_000);
        let b = identify(&both, &[], 20_000_000);
        assert_eq!(a, b);
    }

    /// The tail placement (T17-SEMANTICS §1.3, G:25266): a tail sign
    /// (offset O) lands (50 − O) bytes before EOF — apk's O=28 ⇒ 22 bytes
    /// before the end (the first 8 bytes of a 22-byte EOCD). The tail block
    /// is REQUIRED (§1.6): at the wrong distance the entry does not match.
    #[test]
    fn tail_lands_50_minus_offset_bytes_before_eof() {
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"PK\x03\x04");
        // EOCD-shaped bytes at (50−28)=22 from the end: hit.
        let mut tail = vec![0u8; 64];
        let tpos = tail.len() - 22;
        tail[tpos..tpos + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
        let hits = identify(&head, &tail, 4096);
        let apk = hits.iter().find(|h| h.ext == "apk").unwrap();
        assert!(apk.header_hit && apk.tail_hit);
        // Same bytes at 21 or 23 from the end: the sign misses — and the
        // apk entry (which carries a tail block) then does NOT match.
        for wrong in [21usize, 23] {
            let mut t = vec![0u8; 64];
            let p = t.len() - wrong;
            t[p..p + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
            assert!(
                identify(&head, &t, 4096).iter().all(|h| h.ext != "apk"),
                "tail at {wrong} from the end must not match"
            );
        }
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
