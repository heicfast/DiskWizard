//! The grammar validators port — structural checks beyond magic
//! (T17-b, PORT-MATRIX §3b; REF-SIGNATURES §4).
//!
//! Every validator is a clean-room port of the corpus-documented rule
//! set, with the citation on each. The generic layer (§4.9) rides on
//! these: the index-first school (walk the internal index for the exact
//! size — ZIP CD walk), the brute-force school (the walk ends at the
//! first grammar break — the last valid position is the size), and the
//! two-generation dual validation (the magic registry's chains carry the
//! modern → legacy analyser pairs; rejection needs both to fail).

use super::magic::TYPE_ID_HEIC;

/// ZIP carve outcome — the reference's status contract
/// (rawsearchdll--zip-analyser-carving.md §1-§4).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ZipStatus {
    /// 0x48 — full carve with the central directory walked.
    Full,
    /// 0xd — indexless zip (only local headers found); the UI presents
    /// "structure incomplete" archives differently.
    Indexless,
}

/// The ZIP central-directory walk result (§2-§4).
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ZipCarve {
    /// The exact carve size: the SUM of the parsed entries — never a guess
    /// (§2: "the final carve size is computed from the SUM of parsed
    /// entries, not guessed").
    pub exact_size: u64,
    /// 0x48 full-with-CD / 0xd indexless.
    pub status: ZipStatus,
    /// How many ZIP structures the walk consumed.
    pub structures: usize,
    /// The inner inventory (entry names accumulate — §2: "the analyser
    /// returns the complete inner file inventory").
    pub names: Vec<String>,
    /// The carve END after zero-padding extension (§3) — the sector
    /// boundary where the padding stopped; equals `exact_size` when no
    /// padding extended.
    pub extended_end: u64,
}

/// The ZIP padding-extension cap: 5,242,881 bytes ≈ 5.24 MB (§3).
pub const ZIP_PADDING_CAP: u64 = 0x500001;

/// The ZIP analyser's end-of-archive handling: after the walk breaks,
/// extend through zero padding sector-aligned; stop when a sector's LAST
/// 16 BYTES (the 4 dwords at s-4/-8/-12/-16) are non-zero; cap at
/// `ZIP_PADDING_CAP` (§3). The buffer bounds the port's world: the final
/// partial sector is not checkable and the extension never runs past it.
fn padding_extension(buf: &[u8], end: u64, sector_size: u64) -> u64 {
    let sector = sector_size as usize;
    if sector == 0 || sector < 16 || end as usize > buf.len() {
        return end;
    }
    // Align DOWN to the sector boundary containing the walk end (§3).
    let mut p = (end as usize / sector) * sector;
    let mut span: u64 = 0;
    while p + sector <= buf.len() && span < ZIP_PADDING_CAP {
        // The sector's LAST 16 BYTES (4 dwords) must all be zero to keep
        // extending through it.
        if buf[p + sector - 16..p + sector].iter().any(|&b| b != 0) {
            break;
        }
        p += sector;
        span += sector_size;
    }
    // No checkable sector at all: the extension stays at the walk end;
    // checked zero sectors extend past it to the last verified boundary.
    (p as u64).max(end)
}

/// Read a structure-relative u16 (bounds-checked — a missing byte ends
/// the walk, never a panic).
fn u16_at(buf: &[u8], pos: usize, field: usize) -> Option<u16> {
    let lo = *buf.get(pos + field)?;
    let hi = *buf.get(pos + field + 1)?;
    Some(u16::from_le_bytes([lo, hi]))
}

/// Read a structure-relative u32 (bounds-checked).
fn u32_at(buf: &[u8], pos: usize, field: usize) -> Option<u32> {
    let b0 = *buf.get(pos + field)?;
    let b1 = *buf.get(pos + field + 1)?;
    let b2 = *buf.get(pos + field + 2)?;
    let b3 = *buf.get(pos + field + 3)?;
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}

/// The ZIP central-directory walk (`FUN_1800176e0` main, `FUN_1800176b0`
/// probe, `FUN_180045690` per-entry parser; decompile :18290-18560 —
/// rawsearchdll--zip-analyser-carving.md).
///
/// All three ZIP structures anchor the carve: PK\x03\x04 local header
/// (sanity: the u16 at +8 ≤ 10 and the u16 at +0x1A ∈ [1, 0x102] — the
/// doc's field reading, D23), PK\x01\x02 central-directory entry (the
/// preferred anchor), PK\x05\x06 EOCD. Anything else → the analyser
/// rejects the candidate outright (§1).
///
/// The walk iterates structures sequentially; the first non-ZIP structure
/// ends the archive (§2). CD entries read name len +0x1C, extra len
/// +0x1E, comment len +0x20; LFH entries read their own name/extra lens
/// (+0x1A/+0x1C in the real LFH layout — the doc's CD offsets are the CD
/// entry's); EOCD reads its comment len at +0x14. `buf` is the candidate
/// region; `sector_size` the storage device's real sector size (the
/// analyser queries it rather than assuming 512 — §5.3).
pub fn validate_zip(buf: &[u8], sector_size: u64) -> Option<ZipCarve> {
    const LFH: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
    const CD: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    const EOCD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];

    let head = buf.get(..4)?;
    if head != LFH && head != CD && head != EOCD {
        return None; // "Anything else → no match — rejected outright" (§1).
    }
    let mut pos: usize = 0;
    let mut total: u64 = 0;
    let mut structures = 0usize;
    let mut names: Vec<String> = Vec::new();
    let mut saw_cd = false;
    while pos + 4 <= buf.len() {
        let magic = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        let entry_end: Option<usize> = match magic {
            LFH => {
                // Sanity checks on the LFH anchor (§1): u16@+8 ≤ 10 and
                // u16@+0x1A ∈ [1, 0x102]; failing sanity = not a valid
                // anchor = the walk ends.
                let ver = u16_at(buf, pos, 8)?;
                let name_len = u16_at(buf, pos, 0x1a)?;
                if ver > 10 || name_len == 0 || name_len > 0x102 {
                    break;
                }
                let nl = name_len as usize;
                let el = u16_at(buf, pos, 0x1c)? as usize;
                // The per-entry parser reads "sizes and offsets" (§2) —
                // the csize@+0x12 skips the file data so the walk reaches
                // the next structure (the advance formula is the natural
                // completion of the documented field reads; D23).
                let csize = u32_at(buf, pos, 0x12)? as usize;
                Some(pos + 30 + nl + el + csize)
            }
            CD => {
                // CD entry: name len +0x1C, extra len +0x1E, comment len
                // +0x20 (§2); fixed part 46 bytes.
                let nl = u16_at(buf, pos, 0x1c)? as usize;
                let el = u16_at(buf, pos, 0x1e)? as usize;
                let cl = u16_at(buf, pos, 0x20)? as usize;
                let name_start = pos + 46;
                let name_end = name_start + nl;
                if name_end <= buf.len() && nl > 0 {
                    if let Ok(name) = std::str::from_utf8(&buf[name_start..name_end]) {
                        names.push(name.to_string());
                    }
                }
                saw_cd = true;
                Some(pos + 46 + nl + el + cl)
            }
            EOCD => {
                // EOCD: fixed 22 bytes + comment (+0x14 comment length).
                let cl = u16_at(buf, pos, 0x14)? as usize;
                Some(pos + 22 + cl)
            }
            _ => break, // "first non-ZIP structure ends the archive" (§2).
        };
        let Some(next) = entry_end else { break };
        if next > buf.len() {
            // The entry claims bytes past the candidate: the grammar
            // breaks — the walk ends here (the brute-force school's last
            // valid position, §4.9).
            break;
        }
        structures += 1;
        total += (next - pos) as u64;
        pos = next;
    }
    if structures == 0 {
        return None;
    }
    let status = if saw_cd {
        ZipStatus::Full
    } else {
        ZipStatus::Indexless
    };
    let extended_end = padding_extension(buf, total, sector_size);
    Some(ZipCarve {
        exact_size: total,
        status,
        structures,
        names,
        extended_end,
    })
}

/// PST generations (`analyser-granular-batch1--pst-rar-mkv-heic.md` §1,
/// validator FUN_180041eb0).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PstGeneration {
    /// 0x0E — ANSI PST (Outlook 97-2002), size u32 @ +0xA8.
    Ansi,
    /// 0x17 — Unicode PST (Outlook 2003+), size u32 @ +0xB8.
    Unicode,
    /// Any other format byte: accepted with the 1 MiB floor.
    UnknownFloor,
}

/// The PST validation result — type-ID 0x38.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct PstCarve {
    pub size: u64,
    pub generation: PstGeneration,
    pub type_id: u32,
}

/// FilePSTAnalyser's validator: the format byte at header+0x0A selects the
/// generation, and the size field is read from the generation's own
/// offset; unknown versions are floored at 1 MiB (§1).
pub fn validate_pst(buf: &[u8]) -> Option<PstCarve> {
    let ver = *buf.get(0x0a)?;
    let size_at = |off: usize| -> Option<u64> {
        Some(u32::from_le_bytes([
            *buf.get(off)?,
            *buf.get(off + 1)?,
            *buf.get(off + 2)?,
            *buf.get(off + 3)?,
        ]) as u64)
    };
    match ver {
        0x0e => Some(PstCarve {
            size: size_at(0xa8)?,
            generation: PstGeneration::Ansi,
            type_id: super::magic::TYPE_ID_PST,
        }),
        0x17 => Some(PstCarve {
            size: size_at(0xb8)?,
            generation: PstGeneration::Unicode,
            type_id: super::magic::TYPE_ID_PST,
        }),
        _ => Some(PstCarve {
            size: 0x100000, // the 1 MiB floor (§1)
            generation: PstGeneration::UnknownFloor,
            type_id: super::magic::TYPE_ID_PST,
        }),
    }
}

/// The RARRawFileInfo constants the corpus documents (§2): version bounds
/// 7/7, flags 0x40000000, marker u16 0x101.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Rar4Carve {
    pub type_id: u32,
    pub version_bounds: (u8, u8),
    pub flags: u32,
    pub marker: u16,
}

/// RawSpeed::RARAnalyser's RAR4 fast validator (FUN_180012bb0, §2):
/// `u32@0 == "Rar!" AND u16@4 == 0x071A AND buf[6] == 0x00` (RAR 4.x —
/// the version byte 0). RAR5 rides the fallback tables, not this
/// validator ([INFERRED] in the doc).
pub fn validate_rar4(buf: &[u8]) -> Option<Rar4Carve> {
    let magic = u32::from_le_bytes([*buf.first()?, *buf.get(1)?, *buf.get(2)?, *buf.get(3)?]);
    let marker = u16::from_le_bytes([*buf.get(4)?, *buf.get(5)?]);
    let version = *buf.get(6)?;
    if magic == 0x2172_6152 && marker == 0x071a && version == 0x00 {
        return Some(Rar4Carve {
            type_id: super::magic::TYPE_ID_RAR4,
            version_bounds: (7, 7),
            flags: 0x4000_0000,
            marker: 0x0101,
        });
    }
    None
}

/// The EBML vint decode result (FUN_180016c70, §3).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct EbmlCheck {
    /// The vint's length in bytes (its leading-zero count + 1).
    pub vint_len: u32,
    /// The vint's value (marker bit stripped, payload shifted in).
    pub vint_value: u64,
}

/// The webm DocType brand constant, LE u32 (§3: 0x6D626577 "webm").
pub const WEBM_DOCTYPE_KEY: u32 = 0x6d62_6577;
/// The second DocType-discrimination constant the corpus carries
/// (§3: 0x67805318). The corpus does not decode it; the value equals the
/// EBML Segment element ID 0x18538067 read as a LE u32 — recorded as an
/// observation, not ported semantics (D23).
pub const SEGMENT_ELEMENT_KEY: u32 = 0x6780_5318;

/// FileMKVAnalyser's EBML variable-length-integer decoder (FUN_180016c70,
/// §3) — the only analyser with a true vint grammar:
/// 1. length = count leading zero bits from mask 0x80 downward (max 8);
/// 2. value = strip the marker bit, shift in n-1 payload bytes;
/// 3. bounds: `n + value + 4 ≤ 0x200` else reject.
///
/// The vint starts at buf+4 (after the EBML magic).
pub fn validate_ebml(buf: &[u8]) -> Option<EbmlCheck> {
    let first = *buf.get(4)?;
    let mut mask = 0x80u8;
    let mut n: u32 = 1;
    while first & mask == 0 {
        n += 1;
        mask >>= 1;
        if n > 8 {
            return None; // §3: "if n > 8: reject"
        }
    }
    let mut value: u64 = (first & (mask - 1)) as u64;
    for i in 1..n {
        let byte = *buf.get(4 + i as usize)?; // missing bytes: reject
        value = value << 8 | byte as u64;
    }
    if n as u64 + value + 4 > 0x200 {
        return None; // §3: element bounds
    }
    Some(EbmlCheck {
        vint_len: n,
        vint_value: value,
    })
}

/// The MKV/WebM DocType discrimination probe: the two constants the
/// reference's analyser carries (§3) — the "webm" brand window and the
/// Segment element-ID window. Present in the candidate bytes → the
/// corresponding family. The corpus documents the constants' presence in
/// the analyser, not their probe positions — the port is a window
/// presence check over the candidate (D23).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum MkvBrand {
    /// The "webm" DocType window is present.
    Webm,
    /// The Segment element window is present (matroska family).
    Matroska,
    /// Neither discrimination constant is present.
    Unknown,
}

pub fn mkv_brand(buf: &[u8]) -> MkvBrand {
    let webm = WEBM_DOCTYPE_KEY.to_le_bytes();
    if buf.windows(4).any(|w| w == webm) {
        return MkvBrand::Webm;
    }
    let segment = SEGMENT_ELEMENT_KEY.to_le_bytes();
    if buf.windows(4).any(|w| w == segment) {
        return MkvBrand::Matroska;
    }
    MkvBrand::Unknown
}

/// The HEIC/HEIF validator's brand outcome (§4).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct HeicCarve {
    /// L"HEIC" for the heic brand; L"HEIF" for the HEIF family (the label
    /// the analyser normalizes the display to).
    pub label: &'static str,
    pub type_id: u32,
}

/// RawFormat_xjq::HEICAnalyser's validator (~:21278, §4): the ftyp brand
/// at the ftyp position — "heic" (0x68656963) ⇒ HEIC, type-ID 0x7C;
/// HEIF-family brands ⇒ the normalized "HEIF" label. The corpus
/// enumerates mif1/heif and closes the family list with an ellipsis —
/// only the enumerated members port (D23).
pub fn validate_heic(buf: &[u8]) -> Option<HeicCarve> {
    let brand = buf.get(8..12)?;
    match brand {
        b"heic" => Some(HeicCarve {
            label: "HEIC",
            type_id: TYPE_ID_HEIC,
        }),
        b"mif1" | b"heif" => Some(HeicCarve {
            label: "HEIF",
            type_id: TYPE_ID_HEIC,
        }),
        _ => None,
    }
}

/// The PDF probe result: the magic + '-' contract, with the version
/// parse's outcome (rawsearch-carving--deep-dive.md §3, :41230-41233).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct PdfCheck {
    /// The `%PDF-x.y` version digits when the version parses
    /// (FUN_180035e00's version parse — the doc shows the x.y shape).
    pub version: Option<(u32, u32)>,
}

/// The PDF analyser's anchor check (deep-dive §3): first u32 == 0x46445025
/// ("%PDF") with the following byte '-' (the `%PDF-x.y` form), then the
/// version parse. D23 records the byte-4 reading of the doc's
/// `param_2[1] == '-'`.
pub fn validate_pdf(buf: &[u8]) -> Option<PdfCheck> {
    if buf.get(..4)? != b"%PDF" || *buf.get(4)? != b'-' {
        return None;
    }
    // The version parse: digits '.' digits after the dash (bounded scan —
    // at most 3 digits per field).
    let rest = buf.get(5..)?;
    let mut fields: [u32; 2] = [0; 2];
    let mut filled = 0usize;
    let mut idx = 0usize;
    while idx < rest.len() && filled < 2 {
        if !rest[idx].is_ascii_digit() {
            break;
        }
        let mut val: u32 = 0;
        let mut count = 0;
        while idx < rest.len() && rest[idx].is_ascii_digit() && count < 3 {
            val = val * 10 + u32::from(rest[idx] - b'0');
            idx += 1;
            count += 1;
        }
        fields[filled] = val;
        filled += 1;
        if filled == 1 {
            if idx >= rest.len() || rest[idx] != b'.' {
                break;
            }
            idx += 1;
        }
    }
    Some(PdfCheck {
        version: (filled == 2).then(|| (fields[0], fields[1])),
    })
}

/// The JPEG marker walk's SOF0 record (deep-dive §3, :39653).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct JpegCheck {
    /// The SOF0 (0xC0) payload when the walk reached it: precision (the
    /// `pbVar25[4] == 8` check's byte), height, width.
    pub sof0: Option<Sof0>,
    /// True when the walk terminated cleanly (EOI or SOS) rather than
    /// breaking on a truncated/garbled structure.
    pub terminated: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Sof0 {
    pub precision: u8,
    pub height: u16,
    pub width: u16,
}

/// The JPEG marker walk incl. the 0xC0 SOF dimension check with 8-bit
/// precision (`bVar1 == 0xc0 && pbVar25[4] == 8`, :39653): from SOI, walk
/// the marker segments; the SOF0 payload's first byte is the precision
/// (pbVar25[4] counts from the marker's 0xFF). The walk ends at SOS (data
/// follows) or EOI; a structurally broken segment ends it uncleanly.
pub fn validate_jpeg(buf: &[u8]) -> Option<JpegCheck> {
    if buf.get(..2)? != b"\xff\xd8" {
        return None;
    }
    let mut pos = 2usize;
    let mut sof0: Option<Sof0> = None;
    let mut terminated = false;
    while pos < buf.len() {
        if buf[pos] != 0xff {
            return None; // not a marker stream
        }
        // Standalone markers: TEM (0x01) and RST0-7 (0xD0-0xD7) carry no
        // length (the real JPEG grammar; the walk consumes them alone).
        let marker = *buf.get(pos + 1)?;
        match marker {
            0x01 | 0xd0..=0xd7 => {
                pos += 2;
                continue;
            }
            0xd9 => {
                // EOI: the walk completes.
                terminated = true;
                break;
            }
            0xda => {
                // SOS: image data follows — the walk ends here.
                terminated = true;
                break;
            }
            0xc0 => {
                let len = u16::from_be_bytes([*buf.get(pos + 2)?, *buf.get(pos + 3)?]);
                if len < 2 {
                    return None;
                }
                // SOF0 payload: precision(1) height(2) width(2) …
                // pbVar25[4] == 8 counts from the FF: FF C0 len_hi len_lo
                // precision — the precision is payload[0].
                let payload = buf.get(pos + 4..pos + 2 + len as usize)?;
                let precision = *payload.first()?;
                let height = u16::from_be_bytes([*payload.get(1)?, *payload.get(2)?]);
                let width = u16::from_be_bytes([*payload.get(3)?, *payload.get(4)?]);
                sof0 = Some(Sof0 {
                    precision,
                    height,
                    width,
                });
                pos += 2 + len as usize;
            }
            _ => {
                // Length-bearing segment: skip it (bounds-checked). JPEG
                // segment lengths are big-endian (the real grammar; the
                // reference reads byte-wise).
                let len = u16::from_be_bytes([*buf.get(pos + 2)?, *buf.get(pos + 3)?]);
                if len < 2 {
                    return None;
                }
                let next = pos + 2 + len as usize;
                if next > buf.len() {
                    return None;
                }
                pos = next;
            }
        }
    }
    Some(JpegCheck { sof0, terminated })
}

/// The WPG re-validation (census §6.2): the registry magic 0x677077 is
/// re-validated inside the WPG FileInfo constructor and stamps the
/// canonical size 0x45 — defence-in-depth. The on-disk form is
/// "wpg\x00" (the LE u32 of the key).
pub fn validate_wpg(buf: &[u8]) -> Option<u64> {
    if buf.get(..4)? == b"wpg\x00" {
        Some(0x45)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-built minimal ZIP: LFH + data + CD entry + EOCD — the walk
    /// must sum the parsed entries exactly, report Full status with the
    /// inner inventory (§2's status contract 0x48), and the byte layout
    /// matches the fields the walk reads (LFH name/extra at +0x1A/+0x1C;
    /// CD name/extra/comment at +0x1C/+0x1E/+0x20).
    #[test]
    fn zip_walk_sums_entries_and_reports_full() {
        let name = b"hello.txt";
        let data = b"hello zip";
        let mut buf: Vec<u8> = Vec::new();
        // LFH: sig(4) ver(2)@4 flags(2)@6 method(2)@8 time(2)@10 date(2)@12
        // crc(4)@14 csize(4)@18 usize(4)@22 namelen(2)@26 extralen(2)@28.
        buf.extend_from_slice(b"PK\x03\x04");
        buf.extend_from_slice(&[0, 0]); // version needed (any)
        buf.extend_from_slice(&[0, 0]); // flags
        buf.extend_from_slice(&[0, 0]); // method 0 — the u16@+8 sanity ≤ 10
        buf.extend_from_slice(&[0, 0, 0, 0]); // time + date
        buf.extend_from_slice(&[0; 4]); // crc
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes()); // csize
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes()); // usize
        buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
        buf.extend_from_slice(name);
        buf.extend_from_slice(data);
        // CD entry: 46 fixed bytes; namelen@+0x1C, extralen@+0x1E,
        // commentlen@+0x20.
        buf.extend_from_slice(b"PK\x01\x02");
        buf.extend_from_slice(&[0; 24]); // made-by … usize (offsets 4..27)
        buf.extend_from_slice(&(name.len() as u16).to_le_bytes()); // +0x1C
        buf.extend_from_slice(&0u16.to_le_bytes()); // extra +0x1E
        buf.extend_from_slice(&0u16.to_le_bytes()); // comment +0x20
        buf.extend_from_slice(&[0; 12]); // disk, attrs, local offset (46)
        buf.extend_from_slice(name);
        // EOCD: 22 fixed bytes, comment length @+0x14.
        buf.extend_from_slice(b"PK\x05\x06");
        buf.extend_from_slice(&[0; 16]);
        buf.extend_from_slice(&0u16.to_le_bytes()); // comment len
        let out = validate_zip(&buf, 512).unwrap();
        assert_eq!(out.status, ZipStatus::Full);
        assert_eq!(out.names, vec!["hello.txt".to_string()]);
        // LFH 30+9+9(csize) + CD 46+9 + EOCD 22 = the whole archive —
        // the SUM of parsed entries is exact.
        let lfh_size = 30 + name.len() + data.len();
        let cd_size = 46 + name.len();
        let eocd_size = 22;
        assert_eq!(out.exact_size, (lfh_size + cd_size + eocd_size) as u64);
        assert_eq!(buf.len() as u64, out.exact_size);
        assert_eq!(out.structures, 3);
        // No padding after EOCD (buffer ends with the archive): the
        // extension stays at the walk end.
        assert_eq!(out.extended_end, out.exact_size);
    }

    /// An indexless zip (LFH + data + EOCD, no CD): status 0xd (§3's
    /// contract) — the csize read carries the walk over the data.
    #[test]
    fn zip_without_cd_is_indexless() {
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(b"PK\x03\x04");
        buf.extend_from_slice(&[0; 10]); // ver, flags, method, time, date
        buf.extend_from_slice(&[0; 4]); // crc
        buf.extend_from_slice(&4u32.to_le_bytes()); // csize
        buf.extend_from_slice(&4u32.to_le_bytes()); // usize
        buf.extend_from_slice(&4u16.to_le_bytes()); // name len @0x1A
        buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
        buf.extend_from_slice(b"file"); // the name
        buf.extend_from_slice(b"DATA"); // the csize bytes of file data
        buf.extend_from_slice(b"PK\x05\x06");
        buf.extend_from_slice(&[0; 16]);
        buf.extend_from_slice(&0u16.to_le_bytes()); // comment len
        let out = validate_zip(&buf, 512).unwrap();
        assert_eq!(out.status, ZipStatus::Indexless);
        assert_eq!(out.exact_size, (30 + 4 + 4 + 22) as u64);
    }

    /// Non-ZIP first structure → the candidate is rejected outright (§1);
    /// an LFH failing the sanity bounds ends the walk (§1's checks).
    #[test]
    fn zip_rejects_non_zip_anchors_and_failing_sanity() {
        assert!(validate_zip(b"NOT A ZIP AT ALL....", 512).is_none());
        assert!(validate_zip(b"", 512).is_none());
        // Sanity: u16@+8 > 10 → the anchor is invalid → nothing carved.
        let mut bad = vec![0u8; 34];
        bad[0..4].copy_from_slice(b"PK\x03\x04");
        bad[8..10].copy_from_slice(&99u16.to_le_bytes()); // method 99
        assert!(validate_zip(&bad, 512).is_none());
        // Sanity: name len 0 → outside [1, 0x102] → rejected.
        let mut zero_name = vec![0u8; 34];
        zero_name[0..4].copy_from_slice(b"PK\x03\x04");
        assert!(validate_zip(&zero_name, 512).is_none());
    }

    /// The zero-padding extension: whole zero sectors after the archive
    /// extend the carve end; a sector with non-zero LAST 16 BYTES stops
    /// it (§3). The final partial sector is not checkable — the buffer
    /// bounds the extension.
    #[test]
    fn zip_padding_extension() {
        let base = {
            let mut b = Vec::new();
            b.extend_from_slice(b"PK\x05\x06");
            b.extend_from_slice(&[0; 18]);
            b
        };
        // The EOCD ends 22 bytes into sector 0: complete the sector with
        // zeros, one whole zero sector, then a sector whose last 16 bytes
        // carry data.
        let mut padded = base.clone();
        padded.extend_from_slice(&[0u8; 512 - 22]);
        padded.extend_from_slice(&[0u8; 512]);
        padded.extend_from_slice(&[0u8; 512 - 16]);
        padded.extend_from_slice(&[0xABu8; 16]);
        let out = validate_zip(&padded, 512).unwrap();
        assert_eq!(out.exact_size, 22);
        // Sectors 0 and 1 check zero; sector 2's last 16 bytes are
        // non-zero → the extension stops before it.
        assert_eq!(out.extended_end, 1024);
        // All-zero tail: the extension covers every full checkable sector.
        let mut zeros = base;
        zeros.extend_from_slice(&[0u8; 4096]);
        // 22 + 4096 bytes total: the walk end 22 lives in sector 0; every
        // whole checkable sector [0..4096] extends; the final partial
        // sector is not checkable — the buffer bounds the extension.
        let out = validate_zip(&zeros, 512).unwrap();
        assert_eq!(out.extended_end, 4096);
    }

    /// The PST validator's three paths (§1): 0x0E→ANSI size@0xA8,
    /// 0x17→Unicode size@0xB8, other→1 MiB floor.
    #[test]
    fn pst_generations_and_size_offsets() {
        let mut buf = vec![0u8; 0x200];
        buf[0x0a] = 0x0e;
        buf[0xa8..0xac].copy_from_slice(&0x0012_3456u32.to_le_bytes());
        let out = validate_pst(&buf).unwrap();
        assert_eq!(out.generation, PstGeneration::Ansi);
        assert_eq!(out.size, 0x123456);
        assert_eq!(out.type_id, super::super::magic::TYPE_ID_PST);
        buf[0x0a] = 0x17;
        buf[0xb8..0xbc].copy_from_slice(&0x77aa_bbccu32.to_le_bytes());
        let out = validate_pst(&buf).unwrap();
        assert_eq!(out.generation, PstGeneration::Unicode);
        assert_eq!(out.size, 0x77aabbcc);
        buf[0x0a] = 0x42;
        let out = validate_pst(&buf).unwrap();
        assert_eq!(out.generation, PstGeneration::UnknownFloor);
        assert_eq!(out.size, 0x100000);
        // Short buffers: no validation (typed absence, no panic).
        assert!(validate_pst(b"short").is_none());
    }

    /// RAR4: "Rar!" + marker 0x071A + version 0 (§2); anything else
    /// (RAR5's signature, version ≠ 0) is not this validator's hit.
    #[test]
    fn rar4_fast_validator() {
        let out = validate_rar4(b"Rar!\x1a\x07\x00").unwrap();
        assert_eq!(out.type_id, super::super::magic::TYPE_ID_RAR4);
        assert_eq!(out.version_bounds, (7, 7));
        assert_eq!(out.flags, 0x4000_0000);
        assert_eq!(out.marker, 0x0101);
        // RAR5's signature (version byte 1) rides the fallback tables.
        assert!(validate_rar4(b"Rar!\x1a\x07\x01").is_none());
        assert!(validate_rar4(b"Rar!\x1a\x08\x00").is_none());
        assert!(validate_rar4(b"zip!").is_none());
    }

    /// The EBML vint decoder (§3): 1-byte vint, multi-byte vint, the >8
    /// reject, the 0x200 bounds reject.
    #[test]
    fn ebml_vint_grammar() {
        let mk = |vint: &[u8]| {
            let mut b = vec![0x1a, 0x45, 0xdf, 0xa3];
            b.extend_from_slice(vint);
            b
        };
        // 0x80 → n=1, value 0.
        let out = validate_ebml(&mk(&[0x80])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (1, 0));
        // 0x41 → n=2, value = 0x41 & 0x3f = 1, payload 0x10 → 0x110
        // (within the 0x200 bounds).
        let out = validate_ebml(&mk(&[0x41, 0x10])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (2, 0x110));
        // 8-byte vint: 0x01 + 7 payload bytes → value 0x42.
        let out = validate_ebml(&mk(&[0x01, 0, 0, 0, 0, 0, 0, 0x42])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (8, 0x42));
        // n > 8: first byte 0x00 → the descent runs past 8 → reject.
        assert!(validate_ebml(&mk(&[0x00, 0, 0])).is_none());
        // bounds: n + value + 4 > 0x200 rejects — a 2-byte vint with
        // value 0x1fb: 2 + 507 + 4 = 513 > 512.
        assert!(validate_ebml(&mk(&[0x41, 0xfb])).is_none());
        // n=2, value 0x1f0: 2 + 496 + 4 = 502 ≤ 512 → accepted.
        let out = validate_ebml(&mk(&[0x41, 0xf0])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (2, 0x1f0));
        // Short buffer: the vint needs its payload bytes — reject.
        assert!(validate_ebml(&mk(&[0x41])).is_none());
    }

    /// The MKV DocType discrimination constants (§3): the webm brand
    /// window and the Segment element window (the second constant's
    /// Segment-ID correspondence is recorded in D23).
    #[test]
    fn mkv_brand_discrimination() {
        let mut b = vec![0x1a, 0x45, 0xdf, 0xa3, 0x80];
        b.extend_from_slice(b"webm");
        assert_eq!(mkv_brand(&b), MkvBrand::Webm);
        let mut b = vec![0x1a, 0x45, 0xdf, 0xa3, 0x80];
        b.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]); // Segment ID bytes
        assert_eq!(mkv_brand(&b), MkvBrand::Matroska);
        assert_eq!(mkv_brand(&[0; 16]), MkvBrand::Unknown);
    }

    /// HEIC: heic brand → HEIC/0x7C; the enumerated HEIF family (mif1,
    /// heif) → the normalized HEIF label (§4). Beyond the enumerated
    /// members the corpus is silent (D23) — avif is the raw_signs table's
    /// row, not this validator's family.
    #[test]
    fn heic_brand_validation() {
        let mut b = vec![0u8; 12];
        b[4..8].copy_from_slice(b"ftyp");
        b[8..12].copy_from_slice(b"heic");
        let out = validate_heic(&b).unwrap();
        assert_eq!((out.label, out.type_id), ("HEIC", TYPE_ID_HEIC));
        b[8..12].copy_from_slice(b"mif1");
        assert_eq!(validate_heic(&b).unwrap().label, "HEIF");
        b[8..12].copy_from_slice(b"heif");
        assert_eq!(validate_heic(&b).unwrap().label, "HEIF");
        b[8..12].copy_from_slice(b"avif");
        assert!(validate_heic(&b).is_none());
        assert!(validate_heic(b"short").is_none());
    }

    /// PDF: "%PDF" + '-' + the x.y version parse (§3/:41230-41233).
    #[test]
    fn pdf_anchor_and_version() {
        let out = validate_pdf(b"%PDF-1.4\n%created\n").unwrap();
        assert_eq!(out.version, Some((1, 4)));
        let out = validate_pdf(b"%PDF-1.7").unwrap();
        assert_eq!(out.version, Some((1, 7)));
        // Accepted anchor with an unparseable version tail.
        let out = validate_pdf(b"%PDF-x.y").unwrap();
        assert_eq!(out.version, None);
        // No dash: not the analyser's form.
        assert!(validate_pdf(b"%PDF1.4").is_none());
        assert!(validate_pdf(b"PDF-1.4").is_none());
        assert!(validate_pdf(b"%PD").is_none());
    }

    /// JPEG: the marker walk with the SOF0 precision byte (:39653's
    /// `pbVar25[4] == 8` — precision 8 at payload[0]).
    #[test]
    fn jpeg_marker_walk_and_sof0_precision() {
        fn seg(marker: u8, payload: &[u8]) -> Vec<u8> {
            let mut v = vec![0xff, marker];
            v.extend_from_slice(&((payload.len() as u16 + 2).to_be_bytes()));
            v.extend_from_slice(payload);
            v
        }
        let mut jpg = vec![0xff, 0xd8];
        jpg.extend(seg(0xe0, b"JFIF\x00")); // APP0
        jpg.extend(seg(0xdb, &[0x42; 8])); // DQT-ish filler
                                           // SOF0: precision 8, 100x200.
        jpg.extend(seg(
            0xc0,
            &[8, 0, 100, 0, 200, 3, 1, 0x22, 0, 2, 0x11, 1, 1],
        ));
        jpg.extend(seg(0xda, &[3])); // SOS: data follows — clean end
        let out = validate_jpeg(&jpg).unwrap();
        assert!(out.terminated);
        let sof0 = out.sof0.unwrap();
        assert_eq!((sof0.precision, sof0.height, sof0.width), (8, 100, 200));
        // 12-bit precision: the check's byte is exposed as 12.
        let mut exot = vec![0xff, 0xd8];
        exot.extend(seg(
            0xc0,
            &[12, 0, 100, 0, 200, 3, 1, 0x22, 0, 2, 0x11, 1, 1],
        ));
        exot.extend(seg(0xda, &[3]));
        let out = validate_jpeg(&exot).unwrap();
        assert_eq!(out.sof0.unwrap().precision, 12);
        // EOI-terminated walk (no SOS).
        let mut tiny = vec![0xff, 0xd8];
        tiny.extend(seg(0xe0, b"JF"));
        tiny.extend([0xff, 0xd9]);
        let out = validate_jpeg(&tiny).unwrap();
        assert!(out.terminated);
        assert!(out.sof0.is_none());
        // Broken stream: not a marker → None.
        assert!(validate_jpeg(b"\xff\xd8\x00\x00\x00").is_none());
        // Truncated segment (length past the end) → None.
        let trunc = [0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff];
        assert!(validate_jpeg(&trunc).is_none());
        // Not SOI at all.
        assert!(validate_jpeg(b"nope").is_none());
    }

    /// WPG: the registry magic re-validated + the canonical size 0x45
    /// (census §6.2).
    #[test]
    fn wpg_revalidation_stamps_canonical_size() {
        assert_eq!(validate_wpg(b"wpg\x00"), Some(0x45));
        assert_eq!(validate_wpg(b"wpg\x01"), None);
        assert_eq!(validate_wpg(b"wpg"), None);
    }
}
