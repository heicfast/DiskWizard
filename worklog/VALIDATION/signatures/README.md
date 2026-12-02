# VALIDATION — T17: the signature registry + dual magic dispatch + grammar validators

Module: `crates/diskwizard-core/src/signatures/` (raw_signs.rs + generated
raw_signs_data.rs, magic.rs, validate.rs, mod.rs; classify::sniff re-based).

## Fixture ground truth

The corpus's shipped `og-codebase/raw_signs.json` (md5
`bd6aef646edff8eadd62397f5e794c29`) IS the fixture: the Rust data table is
machine-generated from it by `/home/z/my-project/scripts/gen_raw_signs.py`,
which — before emitting — verifies the Phase-0 extraction sheet
(`worklog/REF-SIGNATURES.md` §1.4) row-for-row against the JSON (all 139 rows,
header signs, tail signs, min, max — both directions). Session output:

```
sheet verification OK: all 139 rows byte-match the JSON (header, tail, min, max)
wrote .../signatures/raw_signs_data.rs: 139 entries
```

## Corpus-fidelity tests (the fixture comparison)

`signatures::raw_signs::tests`:
- `registry_shape_matches_the_shipped_json` — 139 entries / 199 header
  signs / 62 tail signs / 46 tail blocks / confidence ∈ [0.5, 1.0] (the
  §1.1 documented shape, asserted against the generated table).
- `spot_rows_are_byte_exact` — apk/ifo/sqlite/cpr rows byte-exact against
  the shipped JSON, including the shipped quirk that sqlite's header sign
  is the 11-byte "SQLite form" (not "format") — the data is verbatim,
  quirks included.
- `sign_parser_matches_the_loader_grammar` — FUN_18001e510's grammar:
  <2 fields rejected, decimal offset, hex decode (both cases), 2-field
  forms accepted (the reference consumed fields 0/1 only).

`signatures::magic::tests`:
- `u32_keys_round_trip_their_magic_bytes` — every 4CC key must equal the
  LE u32 of its own magic bytes. This test caught four transcription
  scrambles at port time (BOM key, both WordPerfect keys, MRM key) and
  exposed the census's CUR row key/bytes inconsistency (D22) — it stays
  in the suite as the table's guard.
- `census_spot_rows` — the 4 JPEG keys, the MSCF/mscf case pair, the
  CPT7/8/9 generations, the TIFF family, the documented type-IDs.
- `u16_dispatch_keys_and_ranges` — the exact keys, both MPEG sync ranges
  expanded (FFF2..FFFF = 14 keys, FFE2..FFE7 = 6), the boundary keys
  (FFE1/FFF0 unbound; 0100/0000 bound).
- `u32_dispatch_on_magics` / `type_id_vocabulary` — dispatch on
  PNG/ZIP/PDF/OLE + short-input totality; the 12 documented type-IDs and
  the 6 category rollups verbatim.

## Behavior matrix (unit tests)

- raw_signs: size-gate pass/fail (apk max 51200 prune; cpr min 10240),
  header offsets (itc2 at +2; wrong offset = no hit), tail placement from
  the end (apk EOCD at 28 hit; at 27 = header-only), confidence ranking
  (best hit sign; deterministic ties), tiny-window totality.
- validate (each [CODE] rule set):
  - ZIP: full LFH+data+CD+EOCD walk sums entries exactly (125 = the whole
    archive) with Full status + the inner inventory; indexless variant
    (0xd); non-zip anchor outright rejection; sanity-bound failures; the
    zero-padding extension (stops at the first sector with non-zero last
    16 bytes; runs through all-zero sectors; the final partial sector is
    not checkable — the buffer bounds the extension; cap 0x500001 in
    code).
  - PST: 0x0E→ANSI size@0xA8, 0x17→Unicode size@0xB8, unknown→1 MiB
    floor; short-buffer totality.
  - RAR4: "Rar!"+0x071A+version 0 accepts (with the documented
    RawFileInfo constants 7/7, 0x40000000, 0x101); RAR5's signature and
    marker mismatches reject.
  - EBML: 1/2/8-byte vints decode; n>8 rejects; the 0x200 bounds
    rejects a 507-valued vint; short-buffer totality. DocType
    discrimination: webm brand window / Segment element window.
  - HEIC: heic→HEIC/0x7C; mif1/heif→HEIF; avif→None (not the
    validator's enumerated family).
  - PDF: %PDF + '-' anchor; 1.4/1.7 version parse; unparseable version
    → accepted anchor, None version; missing dash rejects.
  - JPEG: marker walk to SOS/EOI with SOF0 precision 8 + dims; 12-bit
    precision exposed; broken/truncated streams reject.
  - WPG: "wpg\0" → canonical size 0x45.
- The composed identify(): the APK overlap reports BOTH layers (ZIP magic
  + apk signs) in the registry-first order; u16-before-u32-before-signs
  ordering; empty-input totality.
- classify::sniff: the four labels through the registry dispatch,
  including each documented observable delta (4-byte PNG key, the four
  JPEG keys, E2 → None — PARITY-DELTAS D22).

## Regression

Full suite green (this session, this commit): 79 core lib tests (+29 for
T17), 16 fragmented_mft/seeded_image integration tests, 9 IPC bridge
tests, testkit; `cargo fmt --check`, `clippy -D warnings`, and
`scripts/dev/check-windows.sh` (x86_64-pc-windows-msvc check + clippy)
clean. No existing test changed its expectation (the one sniff test was
extended, not altered: the 8-byte PNG and "hello"→None cases are pinned
unchanged).

## Real-Windows leg

No engine pipeline surface changed beyond `classify::sniff` (not wired
into scan/recover/IPC paths), so the standing device-e2e chain remains
the regression leg: device-e2e run 61 on the prior push (fc80187) was
green on all phases; this push re-runs it unchanged-expectations (the CI
workflow is the real-Windows harness — the standing constraint that this
sandbox is Linux).

## Reconciliation (the same session, T17-SEMANTICS @ 6e64e03)

The parallel session's code-pinned dig superseded several doc-level
interpretations the first port had weighed. The module was reconciled
immediately; PARITY-DELTAS D24 records every supersession (amending
D20-D23):

- identify() is now **first-match-wins** over the generated flat HEADER
  array (sign-length DESC / offset ASC — the loader's pinned sort); the
  confidence field is decorative data (parsed nowhere in the reference).
- The min/max gates are **KILOBYTES** (`<< 10`): a candidate below
  `min << 10` is rejected; the max mechanics are scan-loop finalization
  and are not applied by the window surface (recorded).
- The tail placement is the pinned arithmetic
  `[SIZE-(50-O), SIZE-(50-O)+L)` (apk's EOCD at EOF-22, uasset's tag as
  the last 4 bytes — the test matrix pins both against the superseded
  readings).
- The dispatch order is **4CC → u16 → raw_signs** (FUN_18000cf60).
- The u16 table is the code-pinned 33-key table (corrected attributions:
  0x4D4D New3DS not TIFF, 0x4449 MP3, 0x0000 MOV, 0x0100 MS-Access,
  0x3939 DXF, 0x2125 PDF-then-EPS, no 0xFFF8/0xFFF9).
- The validators: the ZIP probe gate (≤0x13/==0x62) + the walk's anchor
  bounds + the zip64 csize marker + the name-driven type refinements +
  the Corel 0xd condition + the inverted padding-extension direction; the
  PDF window is exactly "%PDF-" (+ the AI branch); HEIC keeps 0x7C with
  mif1 → 0x7D; validate_mkv's pinned discrimination and size arithmetic;
  WPG's 0x45 as the type-ID.

Re-run after reconciliation: 83 core lib tests green (flat-array sort
fidelity, the pinned tail-placement matrix, the KB gate matrix, the
first-match-wins ladder, the corrected u16 table incl. the absent
0xFFF8/0xFFF9, every validator's corrected accept/reject paths), full
suite + fmt + clippy -D warnings + windows-target clippy all clean.
