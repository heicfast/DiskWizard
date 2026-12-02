# VALIDATION — LZNT1 decompression (port-surface-ext 8.5)

Ported: `crates/diskwizard-core/src/ntfs/lznt1.rs` — the corpus's only
attribute-compression format, at true algorithm level.

## Evidence base

- `worklog/REF-NTFSLIB.md` §1 (Agent C extraction, 2026-12-02):
  - Chunk decoder `[NU] FUN_1800213e0 @ NTFSUtil_decompiled.c
    :25865-26080` (decompress.cpp) — guards :0xE6-:0xE9, uncompressed
    memcpy :25976-25980 (:0x14F bound), 1-flag-byte/8-tokens LSB-first
    :25912-25919, position scale :25930-25932, len/disp split :25933-:25937,
    overlap-safe zero-fill copy :25942-25961 (:0x12B bound).
  - Unit driver `[NU] FUN_180020e90 @ :25644-25768` — zero-header unit =
    stored raw :25710-25712, chunk walk bound :25718, `:0x80` failure,
    next-u16==0 early stop :25731-25735, per-chunk out cap 0x10000 :25729.
  - Encoder mirror `[NL] FUN_1800012b0 @ :143-560` — 8-token descriptors
    :488-504, 9-scale token table :276-300, chunk header 0xB000 |
    ((total−3) & 0xFFF) :567-570, 0x1000 chunk cap :188-190.
- XPRESS/LZX: `rg -i 'xpress|lzx|rtldecompress'` over the .mo decompiles =
  zero hits — LZNT1 is the entire documented surface.

## Test matrix (all green, 12 unit + integration)

Unit (`ntfs::lznt1::tests`):
- uncompressed chunk raw copy; literal-only chunk; hand-built copy token at
  position scale 0; overlap copy (aaaa from disp 1); undersized-history copy
  reading zeros; short-chunk / short-output guards (:0xE9/:0x14F classes);
  encoder-mirror round trip on 5 corpora (repetitive, pseudo-random,
  incompressible, 4096-byte runs, tiny); 1 KiB long-run position-scale
  progression; zero-header unit copied raw; multi-unit stream
  (compressed + raw unit back-to-back); zero-unit refusal (:0x1D);
  chunk-larger-than-unit refusal (:0x80).

Integration (`tests/seeded_image.rs`, via the testkit):
- `specs()` now carries `compressed.txt` (20000 bytes — 3 compression
  units at 8192 = 16 clusters × 512) and `deleted_compressed.docx`
  (deleted, extents intact): the scan lists them at the LOGICAL size; the
  recovery round trip (`recovery_roundtrip_byte_identical`) recovers both
  byte-identically against the manifest SHA-256 of the logical content —
  the read-through decodes the LZNT1 stream staged from the runs.

## Attribute model

`NonResident.compression_unit` (raw +0x22 field — GetCompressionUnitSize
@[NL]:6854-6866) + `FileNode.compressed`/`FileNode.compression_unit` flow
through the scan; `recover::read_compressed` stages the stream (sparse runs
stage zeros — FUN_18005b3b0's memset, :70870) and decodes unit by unit.

## Interpretation boundaries

`docs/PARITY-DELTAS.md` D27 (supersedes D5): the 2^field unit derivation
(the reading that reconciles the corpus's own two unit sites), the
malformed-token stop, the zero-fill guard's 0-based reading, the damaged-
stream failure semantics, and the fixture-encoder's non-reference match
strategy.
