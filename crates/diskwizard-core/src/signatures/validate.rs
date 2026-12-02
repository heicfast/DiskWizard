//! The grammar validators port — structural checks beyond magic
//! (T17-b, PORT-MATRIX §3b; REF-SIGNATURES §4), reconciled to the
//! code-pinned per-format details (`worklog/T17-SEMANTICS.md` §4 — the
//! parallel session's dig, which corrected several doc-level readings:
//! the ZIP status contract, the padding-extension direction, WPG's 0x45
//! as a type-ID, the PDF anchor window, HEIC's per-brand type-IDs, and
//! the MKV discrimination positions).
//!
//! The generic layer (§4.9) rides on these: the index-first school
//! (walk the internal index for the exact size — ZIP CD walk), the
//! brute-force school (the walk ends at the first grammar break), and
//! the two-generation dual validation (the magic registry's chains carry
//! the modern → legacy analyser pairs).

use super::magic::TYPE_ID_HEIC;

/// The ZIP walk's name-driven type refinements — the per-format type-IDs
/// the per-entry parser stamps (T17-SEMANTICS §4.1: CD names
/// "word/_rels/document.xml.rels" → 0x49, "xl/_rels/workbook.xml.rels" →
/// 0x4A, "ppt/_rels/presentation.xml.rels" → 0x4B, names ≥ 5 starting
/// "word" → 0x49; the LFH "mimetype" ODF sniff → 0x93/0x94/0x95; the
/// 0xd Corel-CDR condition).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ZipKind {
    /// 0x48 — the generic ZIP type-ID the probe stamps (G:18300).
    Generic,
    /// 0x49 — DOCX-shaped (Word OOXML names).
    Docx,
    /// 0x4A — XLSX-shaped.
    Xlsx,
    /// 0x4B — PPTX-shaped.
    Pptx,
    /// 0x93 — ODF presentation (the mimetype sniff).
    OdfPresentation,
    /// 0x94 — ODF spreadsheet.
    OdfSpreadsheet,
    /// 0x95 — ODF text.
    OdfText,
    /// 0xd — Corel CDR-in-ZIP: the first LFH name is
    /// "content/riffData.cdr" and NOT OOXML-ish (G:18454-18456 — the
    /// doc's "indexless zip" reading was an interpretation).
    CorelCdr,
}

/// The ZIP central-directory walk result (§4.1).
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ZipCarve {
    /// The exact carve size: the SUM of the parsed entries — never a guess
    /// (§4.1: the walk accumulates the returned offsets into local_f4).
    pub exact_size: u64,
    /// The name-driven type-ID outcome (0x48 generic through 0xd Corel).
    pub kind: ZipKind,
    /// How many ZIP structures the walk consumed.
    pub structures: usize,
    /// The inner inventory (entry names accumulate — the analyser
    /// returns the complete inner file inventory).
    pub names: Vec<String>,
    /// The carve END after the trailing-sector extension (G:18458-18501).
    pub extended_end: u64,
}

/// The trailing-sector extension cap: 5,242,881 bytes ≈ 5 MB (G:18497).
pub const ZIP_PADDING_CAP: u64 = 0x500001;

/// The OOXML-ish name test (`FUN_180017c40` @ G:18555-18581): the name
/// carries one of the enumerated literals, or contains "doc".
fn is_ooxml_ish(name: &str) -> bool {
    const LITERALS: &[&str] = &[
        "[Content_Types].xml",
        "docProps/app.xml",
        "word/theme/theme1.xml",
        "_rels/.rels",
        "docProps",
        "word/",
        "xl/worksheets/",
        "xl/drawings",
        "xl/workbook",
        "ppt/",
    ];
    LITERALS.iter().any(|l| name.contains(l)) || name.contains("doc")
}

/// The ZIP analyser's end-of-archive handling, as the code runs it
/// (T17-SEMANTICS §4.1, G:18454-18501 — the direction the doc prose had
/// inverted): align the walk end DOWN to the sector boundary; start only
/// when the u32 at `sector-4` of the aligned block is NON-ZERO; advance
/// sector-by-sector (cap `ZIP_PADDING_CAP`); break on the read failing,
/// the 4 dwords at `[sector-0x10, sector)` ALL ZERO, or the cap. The
/// extension covers content-bearing sectors and stops where the zeros
/// begin; the buffer bounds the port's world.
fn padding_extension(buf: &[u8], end: u64, sector_size: u64) -> u64 {
    let sector = sector_size as usize;
    if sector == 0 || sector < 16 || end as usize > buf.len() {
        return end;
    }
    // Align DOWN to the sector boundary containing the walk end.
    let p0 = (end as usize / sector) * sector;
    // The start gate: the u32 at sector-4 of the aligned block non-zero.
    if p0 + sector > buf.len() {
        return end;
    }
    if u32::from_le_bytes([
        buf[p0 + sector - 4],
        buf[p0 + sector - 3],
        buf[p0 + sector - 2],
        buf[p0 + sector - 1],
    ]) == 0
    {
        return end;
    }
    let mut p = p0;
    let mut span: u64 = 0;
    while p + sector <= buf.len() && span < ZIP_PADDING_CAP {
        // Break when the 4 dwords at [sector-0x10, sector) are ALL zero.
        if buf[p + sector - 16..p + sector].iter().all(|&b| b == 0) {
            break;
        }
        p += sector;
        span += sector_size;
    }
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

/// The ZIP probe gate (`FUN_1800176b0` @ G:18294): version_needed (u16@+8)
/// ≤ 0x13 (19) or == 0x62 (98) — the analyser's first accept on an
/// LFH-anchored candidate, stamping type 0x48 (G:18300).
fn zip_probe(buf: &[u8]) -> Option<()> {
    let ver = u16_at(buf, 0, 8)?;
    if ver <= 0x13 || ver == 0x62 {
        Some(())
    } else {
        None
    }
}

/// The ZIP central-directory walk (`FUN_1800176e0` @ G:18307, the
/// per-entry parsers `FUN_180046120` CD @ G:53155 / `FUN_180045750` LFH @
/// G:52758 / `FUN_180045690` EOCD @ G:52720; T17-SEMANTICS §4.1).
///
/// All three ZIP structures anchor the carve: PK\x01\x02 CD entry (the
/// preferred anchor), PK\x03\x04 LFH (probe gate + walk sanity:
/// version_needed u16@+8 ≤ 10 AND name-length u16@+0x1A ∈ [1, 0x103]),
/// PK\x05\x06 EOCD. Anything else → the analyser rejects the candidate
/// outright. The walk iterates structures sequentially; the first
/// non-ZIP structure ends the archive; the carve size is the SUM of the
/// parsed entries. The name-driven type refinements and the 0xd Corel
/// condition ride the per-entry parser; the trailing-sector extension
/// covers content and stops at the zeros.
pub fn validate_zip(buf: &[u8], sector_size: u64) -> Option<ZipCarve> {
    const LFH: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
    const CD: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    const EOCD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];

    let head = buf.get(..4)?;
    if head != LFH && head != CD && head != EOCD {
        return None; // "Anything else → no match — rejected outright."
    }
    // The probe gate runs on an LFH-anchored candidate (the analyser's
    // first accept) before the walk's own anchor bounds.
    if head == LFH {
        zip_probe(buf)?;
    }
    let mut pos: usize = 0;
    let mut total: u64 = 0;
    let mut structures = 0usize;
    let mut names: Vec<String> = Vec::new();
    let mut kind = ZipKind::Generic;
    let mut cdr_flag = false;
    let mut ooxml_flag = false;
    let mut first_lfh_name: Option<String> = None;
    while pos + 4 <= buf.len() {
        let magic = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        let entry_end: Option<usize> = match magic {
            LFH => {
                // The walk's LFH anchor bounds (G:18383-18392):
                // version_needed ≤ 10 AND (name_len - 1) ≤ 0x102.
                let ver = u16_at(buf, pos, 8)?;
                let name_len = u16_at(buf, pos, 0x1a)?;
                if ver > 10 || name_len == 0 || name_len > 0x103 {
                    break;
                }
                let nl = name_len as usize;
                let el = u16_at(buf, pos, 0x1c)? as usize;
                // The LFH advance reads comp_size@+0x12 with the
                // 0xFFFFFFFF (zip64 data-descriptor) marker → 0
                // (FUN_180045750 G:52816-52822).
                let mut csize = u32_at(buf, pos, 0x12)? as usize;
                if csize == 0xffff_ffff {
                    csize = 0;
                }
                let name_start = pos + 30;
                let name_end = name_start + nl;
                if name_end <= buf.len() && nl > 0 {
                    if let Ok(name) = std::str::from_utf8(&buf[name_start..name_end]) {
                        if first_lfh_name.is_none() {
                            first_lfh_name = Some(name.to_string());
                        }
                        // Name-driven refinements (FUN_180045750).
                        if name == "mimetype" {
                            // The ODF sniff of the bytes following the name.
                            let sniff = buf.get(name_end..)?;
                            const ODF_PRESENTATION: &str =
                                "application/vnd.oasis.opendocument.presentation";
                            const ODF_SPREADSHEET: &str =
                                "application/vnd.oasis.opendocument.spreadsheet";
                            const ODF_TEXT: &str = "application/vnd.oasis.opendocument.text";
                            if sniff.starts_with(ODF_PRESENTATION.as_bytes()) {
                                kind = ZipKind::OdfPresentation;
                            } else if sniff.starts_with(ODF_SPREADSHEET.as_bytes()) {
                                kind = ZipKind::OdfSpreadsheet;
                            } else if sniff.starts_with(ODF_TEXT.as_bytes()) {
                                kind = ZipKind::OdfText;
                            }
                        } else if name == "meta.xml" || name == "docProps/core.xml" {
                            ooxml_flag = true;
                        } else if name == "word/_rels/document.xml.rels"
                            || name == "word/theme/theme1.xml"
                        {
                            kind = ZipKind::Docx;
                            ooxml_flag = true;
                        } else if name == "xl/drawings/drawing1.xml" {
                            kind = ZipKind::Xlsx;
                            ooxml_flag = true;
                        } else if name == "content/riffData.cdr" {
                            cdr_flag = true;
                        }
                        if is_ooxml_ish(name) {
                            ooxml_flag = true;
                        }
                        names.push(name.to_string());
                    }
                }
                Some(pos + 30 + nl + el + csize)
            }
            CD => {
                // CD entry: name len +0x1C, extra len +0x1E, comment len
                // +0x20; fixed part 46 (0x2e) bytes.
                let nl = u16_at(buf, pos, 0x1c)? as usize;
                let el = u16_at(buf, pos, 0x1e)? as usize;
                let cl = u16_at(buf, pos, 0x20)? as usize;
                let name_start = pos + 0x2e;
                let name_end = name_start + nl;
                if name_end <= buf.len() && nl > 0 {
                    if let Ok(name) = std::str::from_utf8(&buf[name_start..name_end]) {
                        // CD-name refinements (FUN_180046120 G:53176-53191).
                        match name {
                            "word/_rels/document.xml.rels" => kind = ZipKind::Docx,
                            "xl/_rels/workbook.xml.rels" => kind = ZipKind::Xlsx,
                            "ppt/_rels/presentation.xml.rels" => kind = ZipKind::Pptx,
                            _ => {}
                        }
                        if name.len() >= 5 && name.starts_with("word") {
                            kind = ZipKind::Docx;
                        }
                        if name == "content/riffData.cdr" {
                            cdr_flag = true;
                        }
                        if is_ooxml_ish(name) {
                            ooxml_flag = true;
                        }
                        names.push(name.to_string());
                    }
                }
                Some(pos + 0x2e + nl + el + cl)
            }
            EOCD => {
                // EOCD: 22 (0x16) fixed bytes + comment (+0x14 length).
                let cl = u16_at(buf, pos, 0x14)? as usize;
                Some(pos + 0x16 + cl)
            }
            _ => break, // "first non-ZIP structure ends the archive".
        };
        let Some(next) = entry_end else { break };
        if next > buf.len() {
            // The entry claims bytes past the candidate: the grammar
            // breaks — the walk ends here (the brute-force school's last
            // valid position).
            break;
        }
        structures += 1;
        total += (next - pos) as u64;
        pos = next;
    }
    if structures == 0 {
        return None;
    }
    // The 0xd condition (G:18454-18456): the Corel flag set and the
    // OOXML-ish flag clear.
    if cdr_flag && !ooxml_flag {
        kind = ZipKind::CorelCdr;
    }
    let extended_end = padding_extension(buf, total, sector_size);
    Some(ZipCarve {
        exact_size: total,
        kind,
        structures,
        names,
        extended_end,
    })
}

/// PST generations (T17-SEMANTICS §4.2 — the doc verified exactly:
/// `FUN_180041eb0` @ G:50005-50016).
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
/// offset; unknown versions are floored at 1 MiB.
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
            size: 0x100000, // the 1 MiB floor
            generation: PstGeneration::UnknownFloor,
            type_id: super::magic::TYPE_ID_PST,
        }),
    }
}

/// The RARRawFileInfo constants the code stamps (T17-SEMANTICS §4.3's
/// byte-offset conversion of the ctor fields G:14752-14757).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Rar4Carve {
    pub type_id: u32,
    pub version_bounds: (u8, u8),
    pub flags: u32,
    pub marker: u16,
}

/// RawSpeed::RARAnalyser's RAR4 fast validator (`FUN_180012bb0` @
/// G:14730-14731): `u16@4 == 0x071A AND buf[6] == 0` — the version byte
/// 0 (RAR 4.x). The first-4-bytes "Rar!" match happens at the 4CC
/// registry key 0x21726152 in dispatch layer 1 (T17-SEMANTICS §4.3: the
/// doc's "u32@0 == 0x21726152 AND …" conflated the two layers); this
/// validator mirrors both for a self-contained check, with the layer
/// attribution recorded.
pub fn validate_rar4(buf: &[u8]) -> Option<Rar4Carve> {
    let magic = u32::from_le_bytes([*buf.first()?, *buf.get(1)?, *buf.get(2)?, *buf.get(3)?]);
    let marker = u16::from_le_bytes([*buf.get(4)?, *buf.get(5)?]);
    let version = *buf.get(6)?;
    // The 4CC dispatch key (layer 1) + the validator's own two checks.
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

/// The EBML vint decode result (`FUN_180016c70` @ G:17798-17814).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct EbmlCheck {
    /// The vint's length in bytes (its leading-zero count + 1).
    pub vint_len: u32,
    /// The vint's value (marker bit stripped, payload shifted in).
    pub vint_value: u64,
}

/// The webm DocType brand constant, LE u32 (G:17796: 0x6d626577 "webm").
pub const WEBM_DOCTYPE_KEY: u32 = 0x6d62_6577;
/// The Matroska Segment element-ID constant as the code reads it: the
/// LE u32 of the ID bytes 18 53 80 67 (ID 0x18538067) — G:17794,
/// compared at `buf + header_len` (G:17852-17853).
pub const SEGMENT_ELEMENT_KEY: u32 = 0x6780_5318;

/// FileMKVAnalyser's EBML variable-length-integer decoder (§4.4):
///
/// 1. length = count leading zero bits from mask 0x80 downward (max 8);
/// 2. value = strip the marker bit, shift in n-1 payload bytes;
/// 3. bounds: `4 + size_len + size_value ≤ 0x200` else reject.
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
            return None; // "if 8 < iVar10: reject"
        }
    }
    let mut value: u64 = (first & (mask - 1)) as u64;
    for i in 1..n {
        let byte = *buf.get(4 + i as usize)?; // missing bytes: reject
        value = value << 8 | byte as u64;
    }
    if n as u64 + value + 4 > 0x200 {
        return None; // the element bounds
    }
    Some(EbmlCheck {
        vint_len: n,
        vint_value: value,
    })
}

/// The MKV/WebM analyse outcome (T17-SEMANTICS §4.4).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct MkvCarve {
    /// 0x8A for WebM; 0x60 for the matroska family.
    pub type_id: u32,
    /// L"WEBM" for the WebM case; empty for matroska.
    pub label: &'static str,
    /// The size the analyser computes: the BE u32 at Segment+4, + 0xC +
    /// the header length, − 5 for the WebM case (G:17888-17896).
    pub size: u64,
}

/// FileMKVAnalyser's full discrimination (§4.4, G:17844-17896):
/// - the "webm" u32 is searched at EVERY byte offset of the first
///   element's payload;
/// - the u32 immediately after the EBML header element (`buf +
///   4 + size_len + size_value`) must equal the Segment element ID
///   constant (LE 0x67805318) — else reject;
/// - WebM → type 0x8A / label L"WEBM"; else type 0x60;
/// - size = BE32@(Segment+4) + 0xC + header_len − (5 if WebM).
pub fn validate_mkv(buf: &[u8]) -> Option<MkvCarve> {
    let vint = validate_ebml(buf)?;
    let header_len = 4 + vint.vint_len as usize + vint.vint_value as usize;
    // The "webm" search over the first element's payload, at every byte
    // offset (G:17844-17849: from uVar11 = iVar10+4 to iVar10+uVar5).
    let payload = buf.get(4 + vint.vint_len as usize..header_len)?;
    let webm = WEBM_DOCTYPE_KEY.to_le_bytes();
    let is_webm = payload.windows(4).any(|w| w == webm);
    // The Segment element gate: the u32 right after the EBML header
    // element must be the Segment ID as the code reads it.
    let segment_pos = header_len;
    let segment_key = u32::from_le_bytes([
        *buf.get(segment_pos)?,
        *buf.get(segment_pos + 1)?,
        *buf.get(segment_pos + 2)?,
        *buf.get(segment_pos + 3)?,
    ]);
    if segment_key != SEGMENT_ELEMENT_KEY {
        return None;
    }
    // The size: the BE u32 at Segment+4 (G:17888-17892).
    let size_field = u32::from_be_bytes([
        *buf.get(segment_pos + 4)?,
        *buf.get(segment_pos + 5)?,
        *buf.get(segment_pos + 6)?,
        *buf.get(segment_pos + 7)?,
    ]) as u64;
    let size = size_field + 0xC + header_len as u64 - u64::from(is_webm) * 5;
    Some(MkvCarve {
        type_id: if is_webm { 0x8a } else { 0x60 },
        label: if is_webm { "WEBM" } else { "" },
        size,
    })
}

/// The HEIC/HEIF validator's brand outcome (T17-SEMANTICS §4.5).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct HeicCarve {
    /// L"HEIC" for the heic brand; L"HEIF" for the mif1 family — the
    /// label the analyser normalizes the display to.
    pub label: &'static str,
    /// 0x7C for heic; **0x7D for mif1** (the sheet's per-brand IDs —
    /// the earlier doc-level reading collapsed both to 0x7C).
    pub type_id: u32,
}

/// RawFormat_xjq::HEICAnalyser's validator (~G:21240-21282): the ftyp box
/// gates (bytes 4..8 == "ftyp"), the brand is read big-endian from
/// +8..+0xC — "mif1" (0x6d696631) → type 0x7D / label L"HEIF";
/// "heic" (0x68656963) → type 0x7C / label L"HEIC".
pub fn validate_heic(buf: &[u8]) -> Option<HeicCarve> {
    if buf.get(4..8)? != b"ftyp" {
        return None;
    }
    let brand = buf.get(8..12)?;
    match brand {
        b"heic" => Some(HeicCarve {
            label: "HEIC",
            type_id: TYPE_ID_HEIC,
        }),
        b"mif1" => Some(HeicCarve {
            label: "HEIF",
            type_id: 0x7d,
        }),
        _ => None,
    }
}

/// The PDF analyser's probe outcome (T17-SEMANTICS §4.6, G:41226-41237):
/// the accept window is exactly "%PDF-" — u32@0 == "%PDF" AND byte@+4 ==
/// '-' (type-ID 0x32); the second branch is the Adobe Illustrator form
/// ("%!PS-Ado" prefix, no " EPSF-", with "Adobe Illustrato") → type-ID 5.
/// No version-digit parse exists at this site (the doc's "%PDF-x.y
/// version parse" is UNRESOLVED beyond the dash byte).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct PdfCheck {
    /// 0x32 (PDF) or 5 (Adobe Illustrator).
    pub type_id: u32,
}

pub fn validate_pdf(buf: &[u8]) -> Option<PdfCheck> {
    if buf.get(..4)? == b"%PDF" && *buf.get(4)? == b'-' {
        return Some(PdfCheck {
            type_id: 0x32, // G:41231
        });
    }
    // The Adobe Illustrator branch: strncmp(buf, "%!PS-Ado", 8) == 0 AND
    // no " EPSF-" AND "Adobe Illustrato" present.
    if buf.starts_with(b"%!PS-Ado")
        && !buf.windows(5).any(|w| w == b" EPSF")
        && buf
            .windows(b"Adobe Illustrato".len())
            .any(|w| w == b"Adobe Illustrato")
    {
        return Some(PdfCheck { type_id: 5 });
    }
    None
}

/// The JPEG marker walk's SOF0 record (T17-SEMANTICS §4.7, G:39653-39676).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct JpegCheck {
    /// The SOF0 (0xC0) payload when the walk reaches it: precision (the
    /// `pbVar25[4] == 8` check's byte), height, width (both BE).
    pub sof0: Option<Sof0>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Sof0 {
    pub precision: u8,
    pub height: u16,
    pub width: u16,
}

/// The JPEG marker walk as the code runs it (§4.7): from SOI, each step
/// requires the cursor byte to be 0xFF and the marker (cursor+1) inside
/// the accept range ((marker + 0x40) ≤ 0x3e as a byte — markers 0xC0
/// through 0xFE); SOF0 (0xC0) with the precision byte at +4 == 8 records
/// the dimensions (first occurrence only); every marker except SOI
/// (0xD8) reads its BE u16 length at +2 and advances `length + 2`; the
/// walk breaks on a non-FF byte, an out-of-range marker, or the block
/// end. The analyser's own accept criteria beyond the walk's bookkeeping
/// are not in the cited excerpt — the port reports the walk's findings
/// (None only for a non-SOI-led candidate).
pub fn validate_jpeg(buf: &[u8]) -> Option<JpegCheck> {
    if buf.get(..2)? != b"\xff\xd8" {
        return None;
    }
    let mut pos = 2usize;
    let mut sof0: Option<Sof0> = None;
    while pos + 1 < buf.len() {
        if buf[pos] != 0xff {
            break; // not a marker stream at this position
        }
        let marker = buf[pos + 1];
        // The accept range: (marker + 0x40) as a byte > 0x3e rejects.
        if marker.wrapping_add(0x40) > 0x3e {
            break;
        }
        if marker == 0xc0 {
            // The SOF0 check: the precision byte at +4 == 8, first
            // occurrence only (the height>400 pixel bookkeeping is
            // analyser-internal and not ported).
            if *buf.get(pos + 4)? == 8 && sof0.is_none() {
                let height = u16::from_be_bytes([*buf.get(pos + 5)?, *buf.get(pos + 6)?]);
                let width = u16::from_be_bytes([*buf.get(pos + 7)?, *buf.get(pos + 8)?]);
                sof0 = Some(Sof0 {
                    precision: 8,
                    height,
                    width,
                });
            }
        }
        if marker != 0xd8 {
            // Length-bearing segment (SOI alone skips the read).
            let len = u16::from_be_bytes([*buf.get(pos + 2)?, *buf.get(pos + 3)?]);
            let next = pos + 2 + len as usize;
            if next > buf.len() {
                break;
            }
            pos = next;
        } else {
            pos += 2;
        }
    }
    Some(JpegCheck { sof0 })
}

/// The WPG re-validation (T17-SEMANTICS §4.8 — `FUN_180014030` @
/// G:15676-15679): the registry magic 0x677077 ("wpg\0") re-validated,
/// stamping **the WPG TYPE-ID 0x45** at result+0x18 — the census doc's
/// "→ size 0x45" misread the destination field (every other validator
/// writes the same slot).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct WpgCarve {
    pub type_id: u32,
}

pub fn validate_wpg(buf: &[u8]) -> Option<WpgCarve> {
    if buf.get(..4)? == b"wpg\x00" {
        Some(WpgCarve { type_id: 0x45 })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-built minimal ZIP: LFH + data + CD entry + EOCD — the walk
    /// must sum the parsed entries exactly and report the generic 0x48
    /// kind with the inner inventory.
    #[test]
    fn zip_walk_sums_entries_and_reports_generic() {
        let name = b"hello.txt";
        let data = b"hello zip";
        let mut buf: Vec<u8> = Vec::new();
        // LFH: sig(4) ver(2)@4 flags(2)@6 method(2)@8 time(2)@10 date(2)@12
        // crc(4)@14 csize(4)@18 usize(4)@22 namelen(2)@26 extralen(2)@28.
        buf.extend_from_slice(b"PK\x03\x04");
        buf.extend_from_slice(&[0, 0]); // version needed 0 (probe + anchor ok)
        buf.extend_from_slice(&[0, 0]); // flags
        buf.extend_from_slice(&[0, 0]); // method 0 — the probe/anchor field @+8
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
        assert_eq!(out.kind, ZipKind::Generic);
        // Both parsers contribute their name (the LFH and the CD entry
        // of the same file) — the inventory accumulates every parsed
        // structure's name.
        assert_eq!(
            out.names,
            vec!["hello.txt".to_string(), "hello.txt".to_string()]
        );
        let lfh_size = 30 + name.len() + data.len();
        let cd_size = 46 + name.len();
        let eocd_size = 22;
        assert_eq!(out.exact_size, (lfh_size + cd_size + eocd_size) as u64);
        assert_eq!(buf.len() as u64, out.exact_size);
        assert_eq!(out.structures, 3);
        // The extension start gate: the u32 at sector-4 of the aligned
        // block (zeros here) → no extension.
        assert_eq!(out.extended_end, out.exact_size);
    }

    /// The name-driven type refinements (T17-SEMANTICS §4.1): the CD-name
    /// literals, the "word" ≥ 5 prefix, the mimetype ODF sniff, and the
    /// Corel 0xd condition.
    #[test]
    fn zip_name_driven_type_refinements() {
        fn lfh(buf: &mut Vec<u8>, name: &str, data: &[u8]) {
            buf.extend_from_slice(b"PK\x03\x04");
            buf.extend_from_slice(&[0; 10]); // ver, flags, method, time, date
            buf.extend_from_slice(&[0; 4]); // crc
            buf.extend_from_slice(&(data.len() as u32).to_le_bytes()); // csize
            buf.extend_from_slice(&[0; 4]); // usize
            buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes()); // extra
            buf.extend_from_slice(name.as_bytes());
            buf.extend_from_slice(data);
        }
        fn eocd(buf: &mut Vec<u8>) {
            buf.extend_from_slice(b"PK\x05\x06");
            buf.extend_from_slice(&[0; 18]);
            // no comment: 4+16+2 = 22
        }
        // A DOCX-shaped zip: the CD carries word/_rels/document.xml.rels.
        let mut docx = Vec::new();
        lfh(&mut docx, "x", b"d");
        docx.extend_from_slice(b"PK\x01\x02");
        docx.extend_from_slice(&[0; 24]);
        docx.extend_from_slice(&29u16.to_le_bytes()); // name len ("word/_rels/document.xml.rels")
        docx.extend_from_slice(&0u16.to_le_bytes());
        docx.extend_from_slice(&0u16.to_le_bytes());
        docx.extend_from_slice(&[0; 12]);
        docx.extend_from_slice(b"word/_rels/document.xml.rels");
        eocd(&mut docx);
        assert_eq!(validate_zip(&docx, 512).unwrap().kind, ZipKind::Docx);

        // An ODP: the first LFH is "mimetype" + the ODF presentation mime.
        let mut odp = Vec::new();
        lfh(
            &mut odp,
            "mimetype",
            b"application/vnd.oasis.opendocument.presentation",
        );
        eocd(&mut odp);
        assert_eq!(
            validate_zip(&odp, 512).unwrap().kind,
            ZipKind::OdfPresentation
        );

        // Corel CDR: the first LFH name is content/riffData.cdr and no
        // OOXML-ish name appears → 0xd.
        let mut cdr = Vec::new();
        lfh(&mut cdr, "content/riffData.cdr", b"corel");
        eocd(&mut cdr);
        assert_eq!(validate_zip(&cdr, 512).unwrap().kind, ZipKind::CorelCdr);
        // The same CDR name WITH an OOXML-ish name (docProps in a second
        // entry) stays the refined kind, not 0xd.
        let mut mixed = Vec::new();
        lfh(&mut mixed, "content/riffData.cdr", b"corel");
        lfh(&mut mixed, "docProps/app.xml", b"x");
        eocd(&mut mixed);
        assert_eq!(validate_zip(&mixed, 512).unwrap().kind, ZipKind::Generic);
    }

    /// Non-ZIP first structure → the candidate is rejected outright; the
    /// probe gate (ver ≤ 0x13 or == 0x62) and the walk's anchor bounds
    /// (ver ≤ 10, name_len ∈ [1, 0x103]) each reject their failures.
    #[test]
    fn zip_rejects_non_zip_anchors_and_failing_gates() {
        assert!(validate_zip(b"NOT A ZIP AT ALL....", 512).is_none());
        assert!(validate_zip(b"", 512).is_none());
        // The probe gate: version_needed u16@8 > 0x13 and ≠ 0x62 → the
        // analyser does not accept the candidate at all.
        let mut probe_bad = vec![0u8; 34];
        probe_bad[0..4].copy_from_slice(b"PK\x03\x04");
        probe_bad[8..10].copy_from_slice(&0x14u16.to_le_bytes()); // 20 > 19
        assert!(validate_zip(&probe_bad, 512).is_none());
        // Probe-passing exotic: 0x62 passes the probe but fails the walk
        // anchor (0x62 > 10) — the walk ends at the anchor.
        let mut anchor_bad = vec![0u8; 34];
        anchor_bad[0..4].copy_from_slice(b"PK\x03\x04");
        anchor_bad[8..10].copy_from_slice(&0x62u16.to_le_bytes());
        assert!(validate_zip(&anchor_bad, 512).is_none());
        // Name length 0 → outside [1, 0x103] → rejected.
        let mut zero_name = vec![0u8; 34];
        zero_name[0..4].copy_from_slice(b"PK\x03\x04");
        assert!(validate_zip(&zero_name, 512).is_none());
    }

    /// The trailing-sector extension as the code runs it (the inverted
    /// direction): the start gate (u32@sector-4 non-zero), the break on
    /// the ALL-ZERO 4 dwords, the content-covering walk, and the cap.
    #[test]
    fn zip_trailing_sector_extension() {
        // EOCD(22) + content to the sector end + an all-zero sector:
        // the extension covers the content sector and stops at the zeros.
        let mut base: Vec<u8> = Vec::new();
        base.extend_from_slice(b"PK\x05\x06");
        base.extend_from_slice(&[0; 18]);
        let mut padded = base.clone();
        padded.extend_from_slice(&[0x41u8; 512 - 22]); // content fills sector 0
        padded.extend_from_slice(&[0u8; 512]); // an all-zero sector stops it
        let out = validate_zip(&padded, 512).unwrap();
        assert_eq!(out.exact_size, 22);
        assert_eq!(out.extended_end, 512);
        // The start gate fails when the aligned block's last u32 is zero
        // (the archive ends in zero padding): no extension.
        let mut zeros = base.clone();
        zeros.extend_from_slice(&[0u8; 512]);
        let out = validate_zip(&zeros, 512).unwrap();
        assert_eq!(out.extended_end, out.exact_size);
    }

    /// An indexless-shaped zip (LFH + data + EOCD, no CD): still walked,
    /// the kind stays generic — the doc's "0xd = indexless" reading is
    /// superseded (the code condition is the Corel/OOXML flag pair).
    #[test]
    fn zip_without_cd_walks_with_generic_kind() {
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
        assert_eq!(out.kind, ZipKind::Generic);
        assert_eq!(out.exact_size, (30 + 4 + 4 + 22) as u64);
    }

    /// The zip64 data-descriptor marker: csize 0xFFFFFFFF advances as 0
    /// (FUN_180045750 G:52816-52822).
    #[test]
    fn zip_lfh_zip64_csize_marker_reads_as_zero() {
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(b"PK\x03\x04");
        buf.extend_from_slice(&[0; 10]); // ver, flags, method, time, date
        buf.extend_from_slice(&[0; 4]); // crc
        buf.extend_from_slice(&0xffff_ffffu32.to_le_bytes()); // csize marker
        buf.extend_from_slice(&[0; 4]); // usize
        buf.extend_from_slice(&4u16.to_le_bytes()); // name len
        buf.extend_from_slice(&0u16.to_le_bytes()); // extra
        buf.extend_from_slice(b"file");
        buf.extend_from_slice(b"PK\x05\x06");
        buf.extend_from_slice(&[0; 18]);
        let out = validate_zip(&buf, 512).unwrap();
        // The advance: 30 + 4 + 0 (marker→0) = 34 → the EOCD follows the
        // name directly.
        assert_eq!(out.exact_size, (30 + 4 + 22) as u64);
    }

    /// The PST validator's three paths (§4.2 — verified exactly):
    /// 0x0E→ANSI size@0xA8, 0x17→Unicode size@0xB8, other→1 MiB floor.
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
        assert!(validate_pst(b"short").is_none());
    }

    /// RAR4: "Rar!" (the 4CC dispatch key) + the validator's own
    /// u16@4 == 0x071A + version 0 (§4.3); anything else (RAR5's
    /// signature, version ≠ 0) is not this validator's hit.
    #[test]
    fn rar4_fast_validator() {
        let out = validate_rar4(b"Rar!\x1a\x07\x00").unwrap();
        assert_eq!(out.type_id, super::super::magic::TYPE_ID_RAR4);
        assert_eq!(out.version_bounds, (7, 7));
        assert_eq!(out.flags, 0x4000_0000);
        assert_eq!(out.marker, 0x0101);
        assert!(validate_rar4(b"Rar!\x1a\x07\x01").is_none());
        assert!(validate_rar4(b"Rar!\x1a\x08\x00").is_none());
        assert!(validate_rar4(b"zip!").is_none());
    }

    /// The EBML vint decoder (§4.4): 1/2/8-byte vints decode; n>8
    /// rejects; the 0x200 bounds rejects; short buffers are total.
    #[test]
    fn ebml_vint_grammar() {
        let mk = |vint: &[u8]| {
            let mut b = vec![0x1a, 0x45, 0xdf, 0xa3];
            b.extend_from_slice(vint);
            b
        };
        let out = validate_ebml(&mk(&[0x80])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (1, 0));
        let out = validate_ebml(&mk(&[0x41, 0x10])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (2, 0x110));
        let out = validate_ebml(&mk(&[0x01, 0, 0, 0, 0, 0, 0, 0x42])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (8, 0x42));
        assert!(validate_ebml(&mk(&[0x00, 0, 0])).is_none());
        assert!(validate_ebml(&mk(&[0x41, 0xfb])).is_none());
        let out = validate_ebml(&mk(&[0x41, 0xf0])).unwrap();
        assert_eq!((out.vint_len, out.vint_value), (2, 0x1f0));
        assert!(validate_ebml(&mk(&[0x41])).is_none());
    }

    /// The MKV discrimination (§4.4): the "webm" search over the first
    /// element's payload, the Segment element gate, the type-IDs and the
    /// size arithmetic (−5 for WebM).
    #[test]
    fn mkv_brand_and_size() {
        // A WebM-shaped header: EBML magic + a 2-byte size vint (value
        // 0x110) whose payload carries "webm", then the Segment element.
        let mut webm = vec![0x1a, 0x45, 0xdf, 0xa3, 0x40, 0x10];
        webm.extend_from_slice(b"webm");
        // Pad the payload to the declared size (0x10 bytes): 4 so far.
        webm.extend_from_slice(&[0u8; 0x10 - 4]);
        // The Segment element ID (18 53 80 67) + a BE size field.
        webm.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
        webm.extend_from_slice(&0x0000_1234u32.to_be_bytes());
        let out = validate_mkv(&webm).unwrap();
        assert_eq!(out.type_id, 0x8a);
        assert_eq!(out.label, "WEBM");
        // size = 0x1234 + 0xC + header_len(4+2+16) - 5.
        assert_eq!(out.size, 0x1234 + 0xC + 22 - 5);
        // The same shape without "webm": matroska (0x60), no −5.
        let mut mkv = vec![0x1a, 0x45, 0xdf, 0xa3, 0x40, 0x10];
        mkv.extend_from_slice(b"mkv ");
        mkv.extend_from_slice(&[0u8; 0x10 - 4]);
        mkv.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
        mkv.extend_from_slice(&0x0000_1234u32.to_be_bytes());
        let out = validate_mkv(&mkv).unwrap();
        assert_eq!(out.type_id, 0x60);
        assert_eq!(out.size, 0x1234 + 0xC + 22);
        // A wrong element after the header (not the Segment ID): reject.
        let mut bad = vec![0x1a, 0x45, 0xdf, 0xa3, 0x40, 0x10];
        bad.extend_from_slice(&[0u8; 0x10]);
        bad.extend_from_slice(&[0, 0, 0, 0]); // not the Segment ID
        assert!(validate_mkv(&bad).is_none());
    }

    /// HEIC: the ftyp gate + the per-brand type-IDs — heic → 0x7C
    /// L"HEIC"; mif1 → **0x7D** L"HEIF" (the sheet's per-brand IDs).
    #[test]
    fn heic_brand_validation() {
        let mut b = vec![0u8; 12];
        b[4..8].copy_from_slice(b"ftyp");
        b[8..12].copy_from_slice(b"heic");
        let out = validate_heic(&b).unwrap();
        assert_eq!((out.label, out.type_id), ("HEIC", 0x7c));
        b[8..12].copy_from_slice(b"mif1");
        let out = validate_heic(&b).unwrap();
        assert_eq!((out.label, out.type_id), ("HEIF", 0x7d));
        // No ftyp box: not this validator's candidate.
        let mut no_ftyp = vec![0u8; 12];
        no_ftyp[8..12].copy_from_slice(b"heic");
        assert!(validate_heic(&no_ftyp).is_none());
        b[8..12].copy_from_slice(b"avif");
        assert!(validate_heic(&b).is_none());
        assert!(validate_heic(b"short").is_none());
    }

    /// PDF: the accept window is exactly "%PDF-" (§4.6) — type 0x32; the
    /// Adobe Illustrator branch ("%!PS-Ado", no " EPSF-", with "Adobe
    /// Illustrato") → type 5; no version-digit parse exists at the site.
    #[test]
    fn pdf_anchor_window() {
        assert_eq!(validate_pdf(b"%PDF-1.4\n%created\n").unwrap().type_id, 0x32);
        assert_eq!(validate_pdf(b"%PDF-x.y").unwrap().type_id, 0x32);
        assert_eq!(validate_pdf(b"%PDF-").unwrap().type_id, 0x32);
        // No dash byte: not the accept window.
        assert!(validate_pdf(b"%PDF1.4").is_none());
        assert!(validate_pdf(b"PDF-1.4").is_none());
        assert!(validate_pdf(b"%PD").is_none());
        // The Adobe Illustrator branch.
        let ai = b"%!PS-Adobe Illustrator (R)\n%Adobe Illustrato data";
        assert_eq!(validate_pdf(ai).unwrap().type_id, 5);
        // With an EPSF marker: not the AI branch.
        let eps = b"%!PS-Adobe-3.0 EPSF-3.0\n%%Adobe Illustrato";
        assert!(validate_pdf(eps).is_none());
    }

    /// JPEG: the pinned walk — markers 0xC0..0xFE accepted, SOF0 with the
    /// precision byte at +4 == 8 records the dimensions, every non-SOI
    /// marker reads its BE length, and the walk breaks on non-FF.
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
                                           // SOF0: precision 8, 100x200 — height BE@(cursor+5), width BE@+7.
        jpg.extend(seg(
            0xc0,
            &[8, 0, 100, 0, 200, 3, 1, 0x22, 0, 2, 0x11, 1, 1],
        ));
        jpg.extend(seg(0xda, &[3])); // SOS — a length-bearing segment here
        let out = validate_jpeg(&jpg).unwrap();
        let sof0 = out.sof0.unwrap();
        assert_eq!((sof0.precision, sof0.height, sof0.width), (8, 100, 200));
        // 12-bit precision: not the == 8 case — the walk still runs, no
        // SOF0 record (the first-occurrence gate needs the 8).
        let mut exot = vec![0xff, 0xd8];
        exot.extend(seg(
            0xc0,
            &[12, 0, 100, 0, 200, 3, 1, 0x22, 0, 2, 0x11, 1, 1],
        ));
        exot.extend(seg(0xda, &[3]));
        let out = validate_jpeg(&exot).unwrap();
        assert!(out.sof0.is_none());
        // The walk breaks on a non-FF byte (the findings stand).
        let out = validate_jpeg(b"\xff\xd8\x00\x00\x00").unwrap();
        assert!(out.sof0.is_none());
        // Not SOI-led at all: None.
        assert!(validate_jpeg(b"nope").is_none());
        assert!(validate_jpeg(b"\xff\xd8").is_some());
    }

    /// WPG: the registry magic re-validated → the WPG TYPE-ID 0x45
    /// (§4.8 — the census doc's "size" reading of the destination field
    /// is corrected).
    #[test]
    fn wpg_revalidation_stamps_the_type_id() {
        let out = validate_wpg(b"wpg\x00").unwrap();
        assert_eq!(out.type_id, 0x45);
        assert!(validate_wpg(b"wpg\x01").is_none());
        assert!(validate_wpg(b"wpg").is_none());
    }
}
