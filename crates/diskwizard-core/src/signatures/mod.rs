//! The engine's format-identification surface — the reference's
//! three-layer identification ported (T17, PORT-MATRIX §3).
//!
//! Corpus citations (REF-SIGNATURES §2/§3; worklog/T17-SEMANTICS.md §2):
//! - Layer 1 — the u32 4CC magic-key map, consulted FIRST
//!   (`FUN_18000cf60` @ G:9730-9886: first-4-bytes read, the map at
//!   singleton+0x10 built by `FUN_180002a50` @ G:1436).
//! - Layer 2 — the u16 first-2-bytes map, consulted SECOND
//!   (`FUN_18000d3e0` @ G:9932-9959; builder `FUN_180004320` @
//!   G:2517-2913). The dual-registry doc's "u16 first" order claim is an
//!   ERRATUM — the code order is u32 → u16 → analyser list
//!   (T17-SEMANTICS §2).
//! - Layer 2 — the raw_signs.json extension-signature registry
//!   (`FUN_18001ea40` @ :23765-24108): "the JSON drives header/tail
//!   signature scanning ... for formats WITHOUT dedicated C++ analysers,
//!   while the C++ classes handle formats needing structural validation.
//!   The engine consults BOTH: magic-key registry first (C++ chain),
//!   then the JSON signs for unclaimed extensions" (census §5).
//! - Layer 3 — the grammar validators (REF-SIGNATURES §4): the 8
//!   structural checks beyond magic, for the formats whose validators the
//!   corpus documents.
//!
//! The composed [`identify`] walks the layers in the reference's
//! documented consult order (magic first, then the JSON signs) and
//! returns every candidate with its source — the surfaces overlap by
//! design (an APK hits the ZIP magic key AND the apk raw-signs entry;
//! the tail sign is what distinguishes them).
//!
//! Integration: this module IS the engine-side surface the deferred
//! deep-scan/carving work consumes (ROADMAP items 1-2; the corpus's
//! RAWSearchDLL is registered LAST in the advanced-scan engine list,
//! deep-dive §4); `classify::sniff` — the pre-port 4-magic surface — is
//! re-based on the u32 registry dispatch (the ROADMAP T17 entry surface).
//! The 8 validators are available to recovery confidence and the bench's
//! content classification (PORT-MATRIX §3b); the numeric
//! confidence→grade bridge is UNRESOLVED in the corpus (REF-SIGNATURES
//! §9.1) and is NOT invented.

pub mod magic;
pub mod raw_signs;
pub mod validate;

pub use magic::{dispatch_u16, dispatch_u32, Magic16, Magic32};
pub use raw_signs::{identify as identify_by_signs, RawSign, RawSignEntry, SignMatch};
pub use validate::{
    validate_ebml, validate_heic, validate_jpeg, validate_mkv, validate_pdf, validate_pst,
    validate_rar4, validate_wpg, validate_zip, EbmlCheck, HeicCarve, JpegCheck, MkvCarve, PdfCheck,
    PstCarve, Rar4Carve, Sof0, WpgCarve, ZipCarve, ZipKind,
};

/// Which identification layer produced a candidate.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Source {
    /// The u16 first-2-bytes magic registry.
    Magic16,
    /// The u32 4CC magic registry.
    Magic32,
    /// The raw_signs.json extension-signature registry.
    RawSigns,
}

/// One identification candidate.
#[derive(Debug, PartialEq, Clone)]
pub struct Candidate {
    /// The extension key (raw_signs layer) or the format label (magic
    /// layers).
    pub name: &'static str,
    /// The producing layer.
    pub source: Source,
    /// The winning sign's JSON confidence — raw_signs layer only, carried
    /// DATA: the reference parses only the offset/hex CSV fields and never
    /// reads the confidence (T17-SEMANTICS §1.5 — doc-level erratum
    /// resolved by code). Never used for ranking.
    pub confidence: Option<f32>,
    /// The analyser chain (magic layers; the dual-generation
    /// modern → legacy validation chains the census documents).
    pub chain: &'static str,
}

/// The composed identification surface: a candidate described by its head
/// window (the first `MAX_SIGN_REACH`+ bytes), its tail window (the
/// file's LAST bytes in file order), and its total size.
///
/// Order (T17-SEMANTICS §2, code-pinned — reversing the doc's [INFERRED]
/// claim): the u32 4CC key first, then the u16 key, then the raw_signs
/// entries size-gated and sign-matched. Every layer's hit is reported —
/// the surfaces overlap by design (census §5).
pub fn identify(head: &[u8], tail: &[u8], size: u64) -> Vec<Candidate> {
    let mut out = Vec::new();
    if let Some(m) = dispatch_u32(head) {
        out.push(Candidate {
            name: m.format,
            source: Source::Magic32,
            confidence: None,
            chain: m.chain,
        });
    }
    if head.len() >= 2 {
        if let Some(m) = dispatch_u16([head[0], head[1]]) {
            out.push(Candidate {
                name: m.format,
                source: Source::Magic16,
                confidence: None,
                chain: m.chain,
            });
        }
    }
    for hit in identify_by_signs(head, tail, size) {
        out.push(Candidate {
            name: hit.ext,
            source: Source::RawSigns,
            confidence: Some(hit.confidence),
            chain: "",
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The composed consult order on a real overlap: an APK-shaped
    /// candidate — the ZIP magic key fires (census §5: registry first)
    /// AND the apk raw-signs entry (header + tail) reports with its
    /// confidence. The surfaces overlap by design; both report.
    #[test]
    fn identify_reports_both_layers_on_the_apk_overlap() {
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"PK\x03\x04");
        let mut tail = vec![0u8; 64];
        let tpos = tail.len() - 22; // (50 − 28): T17-SEMANTICS §1.3
        tail[tpos..tpos + 8].copy_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
        let out = identify(&head, &tail, 4096);
        // Magic layer: the u32 ZIP key (the u16 layer does not bind
        // "PK\x03" — 0x03_4b is no u16 key).
        let zip = out.iter().find(|c| c.source == Source::Magic32).unwrap();
        assert_eq!(zip.name, "ZIP local header");
        assert_eq!(zip.chain, "FileZIPAnalyser");
        assert!(zip.confidence.is_none());
        // raw_signs layer: apk with the tail confirmation.
        let apk = out.iter().find(|c| c.name == "apk").unwrap();
        assert_eq!(apk.source, Source::RawSigns);
        assert_eq!(apk.confidence, Some(0.59)); // header sign's carried conf (§1.5)
                                                // The magic layer reports first — the registry-first consult
                                                // order (census §5).
        assert!(
            out.iter()
                .position(|c| c.source == Source::Magic32)
                .unwrap()
                < out.iter().position(|c| c.name == "apk").unwrap()
        );
    }

    /// The u32 layer reports BEFORE the u16 layer (T17-SEMANTICS §2:
    /// `FUN_18000cf60` @ G:9842-9886 consults the 4CC map first, the u16
    /// map at G:9891-9892 second — reversing the dual-registry doc's
    /// [INFERRED] order claim).
    #[test]
    fn identify_u32_before_u16_before_signs() {
        // "MM\x00*" — a TIFF big-endian head: hits BOTH magic layers (u32
        // 4CC key 0x2a004d4d and u16 key 0x4D4D) — u32 reports first.
        let out = identify(b"MM\x00*", &[], 4);
        assert!(out.len() >= 2);
        assert_eq!(out[0].source, Source::Magic32);
        assert!(out.iter().any(|c| c.source == Source::Magic16));
        // "BM": u16 BMP key 0x4D42 only ("BM\x00\x00" is no u32 key).
        let head = b"BM\x00\x00";
        let out = identify(head, &[], 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, Source::Magic16);
        assert_eq!(out[0].name, "BMP");
        // A gzip magic: 1F 8B 08 00 — u16 0x8B1F only (0x0008_8b1f is no
        // u32 key).
        let out = identify(b"\x1f\x8b\x08\x00", &[], 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, Source::Magic16);
        // A PNG: only the u32 layer ("\x89P" = 0x5089 is no u16 key).
        let out = identify(b"\x89PNG....", &[], 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, Source::Magic32);
        assert_eq!(out[0].name, "PNG");
        // The signs layer after both: an ifo candidate (no magic keys;
        // ifo min 10240 KiB ⇒ a 20-MiB candidate).
        let mut head = vec![0u8; 64];
        head[0..4].copy_from_slice(b"DVDV");
        let out = identify(&head, &[], 20_000_000);
        assert!(out
            .iter()
            .all(|c| !matches!(c.source, Source::Magic16 | Source::Magic32)));
        assert_eq!(out[0].name, "ifo");
    }

    /// Empty and tiny inputs: total, no panics.
    #[test]
    fn identify_on_empty_is_total() {
        assert!(identify(&[], &[], 0).is_empty());
        assert!(identify(&[0x50], &[0x4b], 2).is_empty());
    }
}
