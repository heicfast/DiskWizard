# PARITY-DELTAS — deliberate divergences from the reference

> Companion to docs/ADR/0003-clean-room-port.md and docs/audits/PORT-MATRIX.md.
> Every entry: the behavior, the reference's documented semantics (corpus
> citation), the product's semantics, the rationale, and a measurement where
> the claim is performance. Two entry kinds:
>
> - **DIVERGENCE** — the product's observable behavior deliberately differs
>   from the reference's documented behavior.
> - **PRESERVE** — the corpus does not document this surface; the product's
>   existing behavior is kept (recorded so "silence" is never mistaken for
>   parity).

## D1 — USA fixup: torn-record tolerance (T6; DIVERGENCE, then ported to parity)

- Reference: USN is compared on **only the first two sector tails**
  (NTFSSearchDLL FUN_1800411f0 @ decompile :52129-52134); apply replaces every
  tail; the record validator accepts the record **iff the attribute walk
  passes** — a USN mismatch is swallowed (FUN_180041bb0 @ :52513-52543).
  Salvage-over-purity (worklog/REF-LOADERS.md §validation philosophy).
- Product before the port: any tail mismatch → `Error::TornRecord` (record.rs;
  the module doc named ntfs-recover's swallowed-mismatch bug as the thing not
  to reproduce — a *different* reference, whose bug swallowed mismatches with
  no structural check at all).
- Delta: ported to the reference model (first-2-tail check; on mismatch skip
  apply but accept when the attribute walk validates). The earlier
  strictness — based on the other reference's bug class — is superseded by
  the corpus's documented tolerance, which is *bounded* by the attribute-walk
  structural gate. Records whose walk fails are still rejected.
- Rationale: PORT-MATRIX §1.2a; the reference is the standard.

## D2 — Attribute-walk bound: used_size vs the 0x3F7 cap (T6; DIVERGENCE)

- Reference: the attribute walk terminates at offset > 0x3F7
  (FUN_180041370 @ :52182) — a 1-KiB-record-shaped cap.
- Product: walks to the record's used_size bound — record-size-generic.
- Delta: kept the product's bound. The reference's cap would truncate
  attribute walks on 4-KiB-record volumes (allowed by its own
  header-plausibility gate, alloc ≤ 0x1000); the product's bound carries the
  same observable behavior on 1-KiB records and correct behavior on 4-KiB
  records.
- Rationale: the cap's provenance is 1-KiB-shaped; carrying it verbatim would
  be a defect on volumes the reference itself accepts.

## D3 — Chunked MFT reads (T5; PRESERVE)

- Reference: batch walk reads ≤ 0x8000 units per chunk through a
  `vt[0x28]()<<15` buffer (REF-PARAMETERS §A).
- Product: per-record reads through the `Device` trait.
- Delta: kept per-record reads. An unmeasured throughput change is not a
  port; batched reads are a measured-performance candidate under the
  ROADMAP item 4 reader work.

## D4 — Sparse-hole read semantics (T10; PRESERVE)

- Reference: sparse runs are skipped in every corpus-documented walk
  (LCN −1); what the content-read path does for a hole is UNRESOLVED —
  corpus does not document (REF-NTFS §10, gap 1).
- Product: sparse runs read as zeros on recovery (the NTFS-correct semantic
  for holes).
- Delta: preserved; recorded so the silence is not misread as parity.

## D5 — Compressed $DATA (T10 PRESERVE → port-surface-ext DECOMPRESS; SUPERSEDED)

- The original record (T10): the ENGINE copy (NTFSSearchDLL) decompresses
  nothing — raw extents copied as-is; preserved — reference-equal.
- SUPERSEDED by this session's port (worklog/REF-NTFSLIB.md §1/§7): the
  corpus's .mo line (NTFSUtil decompress.cpp, FUN_1800213e0 @ :25865 +
  the ntfscopy driver FUN_18005b3b0 @ :70491) documents LZNT1
  decompression at algorithm level — the vendor DOES decompress, in the
  partition-ops product line. The recovery read-through now LZNT1-decodes
  compressed $DATA (ntfs/lznt1.rs + recover::read_compressed): a measured
  improvement over the engine copy's raw stream (a compressed file
  recovered as usable bytes instead of an opaque LZNT1 blob), grounded in
  the corpus's own format library.
- Interpretation boundaries recorded as D27.

## D6 — Tree cycles and live children of deleted parents (T13; PRESERVE)

- Reference: cycle handling and live-children-of-deleted-parents handling are
  UNRESOLVED — corpus does not document (REF-NTFS §8, gaps 3).
- Product: cycles break at the smallest record number and count in
  TreeStats; children of deleted parents keep their parent's path.
- Delta: preserved.

## D7 — Recovery-chance middle band (T11; PRESERVE-where-undocumented)

- Reference: the DRWUI deep pass grades through device/fs probes whose
  semantics are UNRESOLVED (REF-GRADING §2); the verified inputs are
  size<1 → Low, size<0x400 → High on the probe-true branch, same-type-parent
  propagation → High.
- Product: the verified rules are ported; for the undecoded middle the
  product's bitmap-verified band assignment (all-free → High, partial →
  Average, else Low) is kept as the documented stand-in.
- Delta: preserved where the corpus is silent; the verified rules are
  layered on top.

## D8 — Grading placement (T11; DIVERGENCE)

- Reference: the grade is computed in the UI layer (DRWUI CRecoverability,
  byte +0x73 on the result node, monotonic up-only setter).
- Product: `Confidence` is computed in the engine core (diskwizard-core
  scan) and mapped to bands at the IPC layer.
- Delta: kept the product's placement — idiomatic to the product's
  ADR-0001 layering (engine computes, bridge maps, shell is thin). Observable
  behavior (band labels, monotonic re-grade semantics, session persistence)
  is the ported surface.

## D9 — Runlist sparse representation (T6; PRESERVE)

- Reference: sparse run = LCN −1 sentinel in the entry table.
- Product: sparse run = `DataRun { lcn: None }`.
- Delta: internal representation only — observable behavior equal (sparse
  extents read as holes in both). Kept.

## D10 — FilterFolder FatFilterName matching scope (T15; PRESERVE)

- Reference: the doc states name-equality matching; whether the shipped
  matcher is equality-only beyond that is UNRESOLVED.
- Product: equality matching (folder/file names), per the documented rule.
- Delta: equality per the corpus's stated rule.

## D11 — Signature-table data provenance (T17; note)

- The 139-entry signature table, the FileFilter.xml extension membership, and
  the FilterFolder lists are reproduced as behavioral data (magic bytes,
  extension lists, junk-name lists) with corpus citations, per ADR 0003
  ("functional data tables"). Not derived from any decompiled text.

## D12 — Boot-geometry validation strictness (T5; DIVERGENCE)

- Reference boot-math gates: sectors-per-record even, < 0x11, 0 → 1; default
  8 sectors/cluster when 0 ([SD] :1025-1045).
- Product: `BootSector::parse` enforces power-of-two sector sizes 256..=4096,
  pow2 sectors-per-cluster, signed record-size decode with pow2 bounds
  512..=65 536 (boot.rs:45-81) — stricter and geometry-correct.
- Delta: kept the product's validation; the reference's gates are looser
  sanity checks. Observable behavior equal on valid volumes; the product
  rejects malformed geometry the reference would tolerate with nonsense
  defaults.

## D13 — The volume-root record in the result stream (T7; PRESERVE)

- Reference listing filters ([SD] FUN_18001acc0 @ :21186: props flags & 4,
  name NULL, name[0] == '$') would drop the volume-root record — it carries
  hidden+system $STANDARD_INFORMATION flags on every real volume. The corpus
  documents no root special-case; the root record's fate in the reference's
  result stream is UNRESOLVED (PORT-MATRIX §5.11).
- Product: the root record (5, ".") is exempt from the system-flag filter —
  it is the results tree's structural root directory node (the IPC surface
  and UI depend on it). Every other metafile/$-prefixed/system-flagged record
  is filtered per the reference.
- Delta: preserved the product's structural root; recorded so the corpus's
  silence is not misread as the root being filtered.

## D14 — $FILE_NAME gate strictness inside the attribute walk (T7; note)

- The reference gates every $FILE_NAME attribute inside the walk
  (FUN_1800434f0 @ :53397-53423): a name that fails to parse or carries any
  of `" * / : < > ? \ |` fails the whole record. Ported as-is into
  attribute::iterate — a record with a corrupt name is rejected (torn),
  not listed under a garbage name. Previously the product silently skipped
  unparseable names and listed the record under the remaining ones.

## D15 — $Bitmap data carrier: unnamed $DATA, not typed 0xB0 (T9 follow-up; real-volume parity fix)

- The reference's $Bitmap loader is name-located (FUN_1800410e0 @ :52049-52074,
  ported at T9) but the corpus's `CNTFSBuildVolumeBitmap` build loop is doc-only
  (REF-NTFS §5, §11) — it does not document which attribute type carries the
  cluster bits. The first port accepted only a typed 0xB0 carrier; real Windows
  volumes store $Bitmap's bits in the record's **unnamed $DATA (0x80)** — proven
  by device-e2e run 46596436834 (phase 1 failed `ClusterBitmap::load` on the
  real 768 MB VHD while the synthetic selfcheck image passed), and corroborated
  by TSK's loader (REF-FORENSIC.md §2.5 `ntfs_load_bmap` @ ntfs.c:3287-3303 —
  walks the $Bitmap record for its $DATA) and the same shape in ntfs-recover
  (REF-NTFS-DEEP.md, unnamed non-resident $DATA convention).
- Fix: `from_record` accepts **either** carrier — typed 0xB0 (the $I30-style
  typed carrier; kept: the synthetic fixtures and any index-typed view) or the
  unnamed non-resident $DATA (the real-volume shape), first matching unnamed
  attribute wins. Worklog CORE-STATE.md G39 flagged exactly this risk before
  the port shipped.
- Tests: `bitmap_loads_from_unnamed_data_real_volume_shape` (seeded_image.rs)
  patches the seeded record 6's 0xB0 type word into 0x80 — the real-volume
  layout — and requires the bitmap to load, grade the deleted file High, and
  surface its on-disk data locations (the device-e2e surgical-delete guard
  requires non-empty `bitmap_data`).

## D16 — Priority tie-break and category-bucket divergence (T15/T16; DIVERGENCE)

- Reference: PriorityDisplayType.xml orders only its 5 display tiers
  (Picture/Video/Document/Audio/Archive, 35 alias extensions) with 2-digit
  within-tier keys (REF-SIGNATURES §5.4). Extensions outside the 35 get no
  documented order.
- Product: the type sort is category-major (the contract's 8 categories),
  priority-minor (tier+key), then extension name as the stable tie-break;
  out-of-table extensions get tier 5 (after every display tier). The
  category-major structure follows the product's IPC contract (8
  FileCategory ids), not the reference's 5-tier display model — recorded
  as a deliberate divergence; observable behavior within each tier matches.
- "no-extension" bucket: the corpus documents no such bucket; the product
  keeps it (files whose name has no extension classify as no-extension,
  carry no category in the DTO).

## D17 — Junk suppression granularity (T15; note)

- The reference suppresses junk FOLDER nodes (FilterFolder.ini FolderName +
  FatFilterName, equality — REF-SIGNATURES §6). The corpus documents node
  suppression, not subtree removal. Product ports it at the results-query
  layer (filter_matches): junk folder/file nodes never appear in results;
  children keep their own paths. Recorded so the granularity is explicit.

## D18 — $Bitmap structural record-6 fallback + native-shape fixture (Task 13 continuation; PRESERVE)

- D15 widened the carrier type; the name test (FUN_180040d70 @ :51895-51940)
  remains the ONLY locator, and run 46796720820 confirmed real record 6 does
  carry the name signals. But a volume whose record 6 has a damaged
  $FILE_NAME (name signal gone) would lose the bitmap entirely: the name
  test fails, and the name scan (also name-gated) finds nothing — a failure
  mode the pre-T9 load (record 6 by number) did not have.
- Product: load() gains a third, STRUCTURAL fallback — record 6 by number,
  no name signals, recognized by a bitmap-sized (real_size within
  ceil(clusters/8) + at most two clusters of slack) unnamed non-resident
  carrier; the pre-T9 working surface, preserved (the corpus does not
  document the BUILD's locator — only the verify-phase name test — so the
  product's pre-port surface stays as the last resort). The carrier walk
  was extracted into carriers_bits shared by both paths.
- The testkit fixture now builds record 6 in the real shape NATIVELY
  (unnamed $DATA; corroborated by mkntfs's record-6 builder
  insert_non_resident_attr_in_mft_record(m, AT_DATA, …) and the kernel
  ntfs3 reader — the $Bitmap inode's unnamed $DATA stream,
  fs/ntfs3/super.c ntfs_iget5+NAME_BITMAP), instead of the typed 0xB0 that
  only ever validated against itself. Tests: the legacy typed form is
  covered by byte-patching the fixture back to 0xB0
  (bitmap_loads_legacy_typed_attribute_form); the structural fallback by
  corrupting record 6's $FILE_NAME name
  (bitmap_structural_fallback_when_record6_name_is_corrupt).

## D19 — The recycle-bin family exemption from the listing filters (Task 13 continuation; DIVERGENCE)

- The reference's walk-side listing filters are unconditional
  (FUN_18001acc0 @ :21186-21189: props flags & 4, NULL name, name[0] ==
  '$'), and the corpus documents a SEPARATE recycle surface: recycle-folder
  recognition (FUN_18002e5b0 @ :37388-37403: directories named Recycler /
  Recycled / $Recycle.Bin / $RECYCLE.BI0, case-insensitive), the SID-pattern
  test (FUN_180044490 @ :53987: names ≥ 4 bytes starting S-/s-), the recycle
  list partitioner (FUN_1800369e0 @ :43544), and the dedicated UI flow
  (IRecycleBinNode2UI → CRecycleBinRecoveryController, including the $I/$R
  info/restore pair — fat-exfat-engine-internals.md:39). How recycle records
  survive the walk's filters to reach that surface is NOT documented (the
  bridge is a corpus gap).
- The T7 port applied the filters without a bridge: $RECYCLE.BIN
  (hidden+system AND '$'-prefixed on every real volume) and its $I/$R twins
  ('$'-prefixed) vanished from results — device-e2e run 46594623153
  ('not-found-in-recycle' on the recycle expectation), the first red of the
  143f466..8a385a6 chain, and the remaining failure layer after D15's
  carrier fix was confirmed (run 46796720820).
- Product: the recycle family — the four recycle-folder literals (directory,
  case-insensitive), S--prefixed names (≥ 4 bytes), and $I/$R twin FILES —
  is exempt from the listing filters and stays reachable in results.
  Everything else is filtered per the reference; "System Volume
  Information" (hidden+system, plain name) is the fixture's control group
  (build_with_recycle_bin: $RECYCLE.BIN/SID/$R+$I/desktop.ini; the $R twin
  byte-identically recoverable).
- Twin grammar refinement (device-e2e run 46798738685, phase 3): a bare
  $R-prefix FILE rule over-matched the `$RmMetadata/$Repair` metafile — a
  FILE on real NTFS — surfacing it as a quick-format phantom under the lost
  root. The twin branch now requires the observed twin name grammar: $R/$I
  plus an extension dot and/or at least six further bytes (real twins:
  `$R`/`$I` + 6-char random segment + the original extension —
  `$RRGKMVX.jpg`, `$RRCPQIL.jpg`). `$Repair` (5 bytes, no dot) stays
  filtered.
- Delta: documented divergence — the corpus documents both endpoints (the
  unconditional filters and the recycle surface) but not the bridge between
  them; the port bridges with the minimal exemption that preserves the
  product's recycle recovery surface. A dedicated recycle-flow port ($I
  parsing, original-path restoration, the reference's recycle result group)
  is a separate roadmap item.

## D20 — raw_signs match semantics: tail placement, confidence combination, ranking (T17; INTERPRETATION of UNRESOLVED surfaces)

- Reference: the LOADER is fully documented (FUN_18001ea40 @ :23765-24108:
  whole-file read, per-extension min/max @ :23987/:24040 with int-or-double
  forms :24070-24095, header/tail blocks via FUN_18001f460 @
  :24106/:24108, sign strings "off,HEXBYTES,confidence" split on ',' by
  FUN_18001e510 @ :23522 — fewer than 2 fields rejected, decimal offset
  digit loop :23625-23645, hex decode FUN_18001d930 @ :23675), and the
  shipped data is the ground truth (139 entries, 199 header signs, 62 tail
  signs, 46 tails, md5 bd6aef646edff8eadd62397f5e794c29). But the
  SCAN-TIME consumer is UNRESOLVED (REF-SIGNATURES §9.1/§9.2: the function
  that walks the maps during carving is not pinned; the confidence's
  parse/application site is not pinned) — only the doc-level claims exist:
  "header/tail signature scanning with Header+tail+size-gate confidence
  combination ranking overlapping candidates" and "size bounds (min/max)
  prune absurd candidates".
- Product: `signatures::raw_signs` ports the loader + data + a match
  surface whose UNDOCUMENTED corners are resolved as follows, each recorded
  here: (1) tail placement — the sign's offset counts from the candidate
  END to the magic's FIRST byte (the sheet §1.2 reading "offset from the
  end"), chosen over the alternative (last-byte) reading because it is
  structurally corroborated by the apk row: tail `28,504b050600000000`
  places the EOCD signature + the two disk-number u32s starting 28 bytes
  before EOF = a 22-byte EOCD + a 6-byte comment, exactly the shape an
  APK carries; (2) confidence combination — the match reports the MAXIMUM
  confidence among its hit signs (header and tail hits both carry one;
  no sum/product formula is invented); (3) ranking ties — confidence
  descending, then extension ascending (deterministic); (4) match
  criterion — at least one header sign hits (139/139 entries have header
  signs); a tail hit is reported and feeds the confidence but is not
  required (the exact AND/OR between blocks is undocumented).
- Delta: interpretation of an UNRESOLVED surface, recorded with the
  corroborating evidence; the loader's documented behavior (field counts,
  offset grammar, hex decode, size gates) is ported exactly, and the full
  139-entry table is machine-generated from the shipped JSON (the
  generator re-verifies the Phase-0 sheet row-for-row before emitting).
- The sheet's §1.2 generalization "longer/more specific signs carry
  higher confidence" is contradicted by the shipped data itself (ifo:
  4-byte "DVDV" 0.96 > 9-byte "DVDVIDEO-" 0.90) and is not relied on by
  the port; per-sign confidences are data, not derived.

## D21 — The u16 registry's internal count inconsistency (T17; doc-internal)

- Reference: `raw-dual-registry--u16-magic-keys.md` §2 header claims "39
  entries, decoded" and annotates the 0xFFF2..0xFFFF row "(12 MPEG audio
  syncs)" — but the same doc's enumerated rows expand to 10 singles +
  0xFFF1 + 14 (FFF2..FFFF) + 6 (FFE2..FFE7) + 0xF9FF + 0x0100 + 0x0000 =
  34 keys, and the "(12 syncs)" annotation does not match the 14-key
  range it sits on.
- Product: the ENUMERATION is ported (the per-row decodings are the
  [CODE] artifacts); the count claim is not reconcilable with it and is
  recorded here rather than silently rounded to 39. The two [INFERRED]
  -partial decodings (0x4449 "ID" and 0x0100 structure-code) port with
  their doc labels and no invented semantics.
- Delta: doc-internal inconsistency recorded; enumeration wins.

## D22 — The u32 registry: count reconciliation, consult order, and the sniff surface (T17; doc-internal + DIVERGENCE)

- Reference: the census §3 header claims "70 unique keys". Its enumerated
  rows fully spell 65 attributed keys; the trailing numeric row
  ("0x81, 0x1cd, 0x11c, 0x10000, 0x35f3f, 0xfe12adcf …" — semantics
  unattributed) adds 4 new values (the last two repeat rows above) and
  closes with an ellipsis that cannot be enumerated. 65 + 4 = 69 ported.
- Doc slips found and resolved by the port's round-trip test (every key
  must equal the LE u32 of its own magic bytes): the census's CUR row
  pairs key 0x20000 with a bytes column that does not round-trip it — the
  KEY is ported as the registry value and the bytes as its LE image
  (real CUR files start 00 00 02 00, which matches the ported key; the
  ICO row's 0x100 binding is ported as-is, and the census's own numeric
  row carries 0x10000 — the real-ICO-file key — as an unattributed
  structural key). Three transcription scrambles (BOM key, both
  WordPerfect keys, the MRM key) were caught by the same test at port
  time — the round-trip check stays in the suite as the table's guard.
- Consult order: "tries the u16 magic-key first (cheap) then falls
  through to the 4CC table and signature DB" — the two tables are [CODE];
  the ORDER is marked [INFERRED] in the dual-registry doc §1. The port
  composes identify() as u16 → u32 → raw_signs and records that order
  here as inferred-then-followed. The registry-first-overall consult
  (census §5) is [CODE]-backed.
- Sniff surface change: `classify::sniff` — the pre-port 4-magic surface
  (PNG 8-byte signature, JPEG 3-byte prefix, PDF, ZIP) — is now resolved
  through the ported u32 registry dispatch, which reads exactly the
  first FOUR bytes. Observable deltas: PNG matches on the 4-byte key
  alone (widened from the 8-byte signature); JPEG narrows to the four
  enumerated keys (0xFFD8FF + E0/E1/DB/EE — variants like E2 now answer
  None); a 3-byte head answers None (the registry needs 4). The four
  labels and the None-for-unknown contract are unchanged; `magic_sniff`
  pins both the preserved cases and each delta.
- Delta: count/derivation slips recorded, not silently corrected in the
  data; sniff's surface change is the registry-equivalent replacement
  PORT-MATRIX §3a sanctioned ("as the engine's format-identification
  surface").

## D23 — The validators' documented-vs-derivable boundary (T17; INTERPRETATION notes)

- ZIP (§4.1): the doc's sanity table names "version_needed ≤ 10 at offset
  +8" and "extradata/flags field at +0x1a in [1, 0x102]" — in the real
  LFH layout +8 is the compression method and +0x1A is the name length.
  The port applies the CHECKS at the documented offsets (the values and
  offsets are [CODE]; the field NAMES are the doc's labels). The walk's
  LFH advance reads csize@+0x12 ("sizes and offsets" are the documented
  field reads) to skip file data — the doc spells the CD-entry advance
  (46 + nl + el + cl) but not the LFH's; the csize completion is the
  natural reading without which no LFH-anchored walk could reach the CD.
  The padding extension follows the §3 prose (last 16 bytes of each
  sector, cap 0x500001) rather than the garbled pseudocode.
- PDF (§4.6): `(*param_2 == 0x46445025) && (param_2[1] == '-')` is ported
  as bytes 0..4 == "%PDF" AND byte 4 == '-' (the decompile's pointer
  arithmetic rendering is ambiguous; the `%PDF-x.y` form is the
  observable contract). The version parse is best-effort after the
  anchor — the doc shows the x.y shape, not the grammar.
- HEIC (§4.5): the HEIF-family list is enumerated as "mif1/heif etc."
  — only mif1 and heif port; brands beyond them (avif rides the
  raw_signs table, not this validator) are not invented.
- EBML (§4.4): the second DocType constant 0x67805318 is carried as a
  named constant with a presence probe; the corpus does not decode it —
  the value equals the EBML Segment element ID 0x18538067 read as a LE
  u32, recorded in the code as an observation, not ported semantics. The
  webm brand constant 0x6D626577 decodes to "webm" and drives the
  discrimination.
- WPG (§4.8): the on-disk form of key 0x677077 is "wpg\x00" (a 4-byte
  u32 read); the FileInfo's canonical size 0x45 ports as the result.
- Delta: every note above is an interpretation boundary between the
  corpus's documented constants/offsets and the real-format layouts they
  describe; the observable checks match the documents, and nothing
  beyond the documented set is invented.

## D24 — T17 signature-engine semantics: the code-pinned corrections (T17 continuation, e78b036; CORRECTION of the pre-dig reading)

The T17 port (e0a347b) was written from REF-SIGNATURES.md's documented claims
before worklog/T17-SEMANTICS.md (6e64e03) pinned the scan-time semantics in
the decompile. Four divergences, all corrected in the fidelity commit (cites
T17-SEMANTICS, the G:line references are ghidra-searchdll/RAWSearchDLL_decompiled.c):

1. **min/max are KiB, not bytes** (§1.4, G:25269/:25318: every gate compares
   `value << 10`; a `max` of 0 = the 500 MiB default cap 0x1f400000, G:25320).
   The old byte-gate pruned every real file above 50 KiB for 46-of-139
   entries — a hard fidelity bug, not a representation choice.
2. **Tail placement**: a tail sign (offset O, length L) lands `(50 − O)`
   bytes before the computed EOF (§1.3, G:25266: `SIZE = span − O + i + 50`),
   verified against the shipped apk/dotx/uasset/lrprev/hxt/resw entries —
   NOT at O bytes from the end.
3. **Tail required when present** (§1.6, G:24941/:25186: the header gates
   candidate creation; an entry with a tail block only reports after its
   tail sign is found).
4. **Confidence is decorative** (§1.5, G:23522 + the 0x48-stride record with
   no field for it): parsed nowhere, stored nowhere, applied nowhere — the
   docs' "confidence combination ranking" is an erratum. Ranking = the
   reference's flat-record sort (header sign length DESC, offset ASC,
   first-match-wins, §1.2, FUN_180024770 @ G:28391). The port keeps the
   JSON confidence as carried data (`SignMatch::confidence`) and never
   ranks by it.
5. **Dispatch order**: u32 4CC map FIRST, then the u16 map, then the analyser
   list (§2, FUN_18000cf60 @ G:9842-9892) — the dual-registry doc's "u16
   first (cheap)" order claim is an erratum; the port's composed identify
   follows the code order.

The D20/D22 entries written by the pre-dig port (tail placement, consult
order as open UNRESOLVED questions) are superseded by this entry's code-pinned
answers. Remaining UNRESOLVED (T17-SEMANTICS §6): the 50-constant's origin,
the `size = max<<10; if (max != 0) size = 0` intent, and the PDF
version-digit window (the anchor is exactly `%PDF-`).

## D25 — The T17 u16-table + validator reconciliation (T17 continuation, this commit; completes D24's audit surface)

D24 (the sibling session's e78b036) corrected the raw_signs match semantics
and the dispatch order; its worklog close-out left the remaining audit
surface precise: "signatures/validate.rs + signatures/magic.rs table rows
vs T17-SEMANTICS Q3/Q4". This entry is that reconciliation:

- **The u16 table is the code-pinned one** (T17-SEMANTICS §3,
  `FUN_180004320` @ G:2517-2913): 33 distinct keys / 34 registrations —
  the sheet's own "32" header is an off-by-one against its 33-row
  enumeration (the doc-level "39 entries" claim of raw-dual-registry §2
  is doubly superseded; D21 amended). The corrected attributions port:
  0x4D4D = RawSpeed::New3DSAnalyser (NOT TIFF — TIFF "MM\0\*" rides the
  4CC key), 0x4449 = BruteForce::MP3Analyzer (not AIFF), 0x0000 =
  BruteForce::MovAnalyzer (not a "fallback chain head"), 0x0100 = the
  MS-Access CMDB/MDB pair, 0x3939 = BruteForce::CDXFAnalyser ("99" —
  absent from the doc entirely), 0x2125 = a PDF-then-EPS chain, and NO
  0xFFF8/0xFFF9 (the doc's FFF2-FFFF range was an erratum; the actual
  F-block is FFF2-FFF7 + FFFA-FFFD + FFFE(×2) + FFFF).
- **The validators** (T17-SEMANTICS §4, each [CODE]): the ZIP probe gate
  joins the walk (version_needed u16@+8 ≤ 0x13 or == 0x62, G:18294); the
  walk's LFH anchor bound is the code's name_len ∈ [1, 0x103] (the
  (x−1) ≤ 0x102 form); the LFH advance's zip64 csize marker
  (0xFFFFFFFF → 0) is now CODE-backed; the name-driven type refinements
  port (0x49 DOCX / 0x4A XLSX / 0x4B PPTX via the CD-name literals and
  the ≥5 "word" prefix; the "mimetype" ODF sniff 0x93/0x94/0x95);
  **status 0xd is the Corel condition** (the first LFH name
  "content/riffData.cdr" AND not OOXML-ish per FUN_180017c40's literal
  list — the doc's "indexless zip" reading was an interpretation;
  ZipKind replaces the port's ZipStatus); **the padding extension's
  direction is INVERTED from the doc prose** (it starts only when the
  u32 at sector−4 of the aligned block is non-zero, continues over
  non-zero-tailed sectors, and breaks on the ALL-ZERO 4 dwords —
  G:18458-18501); the PDF accept window is exactly "%PDF-" with NO
  version-digit parse at the site (the doc's "%PDF-x.y version parse"
  is UNRESOLVED beyond the dash byte — the port's version parser is
  removed) plus the Adobe-Illustrator branch (type 5); HEIC's mif1
  carries type **0x7D** (heic keeps 0x7C) behind the ftyp-box gate;
  validate_mkv ports the pinned discrimination (the "webm" u32
  searched at every byte offset of the first element's payload + the
  Segment-element-ID equality at buf+header_len — the port's earlier
  window-presence probe is superseded by the pinned positions) and the
  size arithmetic (BE32@Segment+4 + 0xC + header_len − 5 for WebM);
  WPG's 0x45 is the TYPE-ID written to result+0x18 (the census doc's
  "→ size 0x45" misread the destination field); the JPEG walk's
  accept range is markers 0xC0..=0xFE with every non-SOI marker reading
  its BE length (the real-JPEG standalone/EOI/SOS special-casing
  removed for the pinned loop shape).
- D20's recorded interpretations are superseded by D24's code-pinned
  answers and by this entry's validator corrections (D23's notes
  likewise); D21/D22's doc-internal count notes stand as historical
  record with the code's counts now the ground truth (33/34 u16; the
  u32 table's 69 fully-spelled keys unchanged — the dig did not
  re-enumerate the 4CC table).
- The sniff surface (D22) is unaffected: the four labels resolve through
  the same u32 registry dispatch.

## D26 — The recycle flow: the walk→surface bridge and the leftovers (T18; the documented core ported)

- The corpus documents both endpoints (the walk's recycle-family exemption, D19; the dedicated recycle surface) but NOT the bridge between them. The port bridges with a scan post-pass on the rebuilt paths (scan/recycle.rs): partition recycle descendants (any path component passing the four-literal folder test FUN_18002e5b0 @ :37355 — the reference walks the parent chain, the port tests the rebuilt path's components, the same ancestry), pair twins (FUN_1800362f0 @ :43170 — char[1] flipped I↔R, case-insensitive full remainder, first-match-wins consuming), parse the $I stream (FUN_1800365f0 @ :43318-43483 — version {1,2}, the ':'+'\\' forward gate, the backward last-backslash scan, the name after it; +8/+0x10 never read), restore the name onto the $R twin (node+0x74 |= 4 @ :43463 → FileNode::recycled + the ResultNode attributes' "recycled"), and drop the consumed $I (the consuming dedup).
- Leftovers: an unpaired twin or a failed $I parse stays listed (the reference's failure path is UNRESOLVED — never invented). Orphans under "File Path Lost" never reach the flow (no resolved path ⇒ no ancestry test; the reference's orphan handling under the recycle surface is UNRESOLVED). The result-group presentation (the "Recycle Bin" group node, the "$Recycle Bin\" display-path insertion @ DRWUI:731226-731231, the empty-state copy @ :1650347-1650520) is prose-level in the corpus — NOT ported; the restored name + recycled flag are the ported surface.
- The bridge divergence: the reference applies the flow inside its engine tree (FUN_1800369e0's tree-walk merge); the port applies it after build_paths — same observable results (the renamed $R, the consumed $I), a different pass structure.

## D27 — LZNT1 decompression: the interpretation boundaries (port-surface-ext, this commit)

- Corpus: REF-NTFSLIB §1 (`[NU] FUN_1800213e0 @ :25865-26080`,
  `FUN_180020e90 @ :25644-25768`, encoder mirror `[NL] FUN_1800012b0 @
  :143-560`); §7 (`FUN_18005b3b0 @ :70491-71000`); §3.1
  (GetCompressionUnitSize @ [NL]:6854-6866).
- Deliberate divergences, each with the corpus reason:
  1. **Compression-unit derivation** — `2^field × bytes-per-cluster` (the
     raw +0x22 field). The corpus's two own sites disagree in form:
     FUN_180064d30 reads `field × bytes-per-cluster` from an item field of
     UNRESOLVED provenance (§1.4); FUN_18005b3b0 pins the canonical 16
     clusters (`getter << 4`). They reconcile ONLY under the exponent
     reading (field 4 → 16 clusters); the port takes that reading. A
     field of 0 on a compressed attribute is the driver's `:0x1D`
     refusal; a field ≥ 64 is an out-of-range parse error (shift bound).
  2. **Malformed token stream stop** — the reference's 8-iteration token
     loop has no documented in-chunk bound (C++ would read past the
     chunk); the port stops at the chunk boundary (typed tolerance, not
     an error).
  3. **Copy zero-fill guard** — the sheet's `(src+i−1 < 1) ? 0` guard is
     the decompile's 1-based pointer form; in 0-based terms the port
     zero-fills only NEGATIVE source indices (the "undersized history"
     tolerance, :25942-25961). The encoder-mirror round-trip pins this
     reading; a literal `< 1` reading would zero valid index-0 reads and
     break the format's own overlap copies.
  4. **Failure semantics on damaged streams** — the reference driver
     returns failure codes; the port returns the typed parse error (the
     honest "the content cannot be materialized" outcome — no partial
     output invention). Sparse extents stage zeros into the stream
     (FUN_18005b3b0's memset, :70870); a pure-zero window is the
     zero-header unit, copied raw (:25710-25712).
- The fixture encoder (`encode_chunk_for_fixtures`/`encode_stream_for_fixtures`)
  uses the corpus's format constants but a greedy match strategy — NOT the
  reference's LZNT1FindMatchStandard hash chain (§1.5); it is fixture/test
  support only, never a recovery path. XPRESS/LZX: zero corpus hits —
  not ported, not claimed.

## D28 — The EBR chain + GPT hardening: interpretation boundaries (port-surface-ext 8.6)

- Corpus: REF-PARTITION-EXT §1-§3 (Agent F): the walk FUN_18002de80 @
  Partition_decompiled.c :32060-32133; IsExtended {0x05, 0x0F, 0x85} @
  :32165-32178; the CExtendMBR rule FUN_18000a110 @ :6457-6508; the
  bad-signature MBR = zeroed entries FUN_180009d40 @ :6332-6361; GPT header
  validation FUN_1800078d0 @ :4805-4856; entries CRC FUN_180007b50 @
  :4861-4878; IsGPTDisk backup detection @ :4166-4234; the 128 clamp
  FUN_180002bd0 @ :1295-1300; the overlap walk FUN_180007720 @ :4727-4771.
- Deliberate divergences / interpretation notes, each with the corpus
  reason:
  1. **Bad MBR signature → empty table, not an error** (FUN_180009d40's
     zeroed-entry path). Previously a typed parse error; the reference's
     observable walk yields nothing. Read failures stay errors.
  2. **The hybrid-MBR BIOS-boot rule is not ported** (IsGPTDisk's firmware
     boot-disk + BCD-hive reads — Windows registry context, no portable
     engine consumer); the portable `sector-count × 2 < diskSectors` half
     IS ported. The GUID→name table and LDM detection are deferred (no
     consumer surface yet).
  3. **Logical-volume indices are 5+** (Windows' own disk-numbering
     convention): the reference's record model {raw entry, container LBA,
     container LBA} carries no global index, but the product's volume ids
     need one — primary slots 0..3, logical volumes 4+n.
  4. **The iteration cap is reconciled to the loop shape**: the reference's
     `iter > 0x31` counts the MBR as iteration 0 (:32099); this port's loop
     starts at EBR1, so the cap fires at iter == 0x31 — both cap the walk
     at 50 MBR/EBR sectors.
  5. **MBR with ≥2 used extended entries is a typed parse error**
     (FUN_1800097d0's verdict — the caller site is not pinned in the
     corpus; the port applies it at the table level). The EBR-side rule
     (≥2 data or ≥2 link entries) stops the chain and KEEPS prior
     emissions — the walk's `< 0` break semantics (:32105-32106).
  6. **Both-GPT-headers-damaged falls back to the MBR walk** and emits
     the protective 0xEE entry as an ordinary entry (IsGPTDisk's "not
     GPT" conclusion @ :4186-4221 + the CMBR walk's no-0xEE-exemption);
     the boot probe filters it — it never becomes a volume.
  7. **GPT strictness raised to the reference's**: entry size == 0x80
     exactly, count clamped to 128, header + entries CRC32 (poly
     0xEDB88320), MyLBA/AlternateLBA pair, usable-LBA bounds, entries
     LBA outside the usable area, backup header at the last LBA. The
     prior 92..1024 entry-size tolerance was looser than the reference.

## D29 — The volume-validation port: interpretation boundaries (port-surface-ext 8.7)

- Corpus: REF-VOLUME-CHECK.md (Agent D): strict DBR FUN_1800637c0 @
  R :68170-68246; the loose recognizer CNtfsVolume::IsNtfsPartition @
  L :19182-19192; the 6-step CCheckNTFSVolume FUN_1800045a0 @ F
  :2758-3049; CheckMFT FUN_180062bd0 @ R :67742-67966; IsValidRootDir
  FUN_180063480 @ R :68035-68125; GetTotalSectors FUN_180063410 @
  R :68011-68030.
- Deliberate divergences / interpretation notes, each with the corpus
  reason:
  1. **6-step steps 4 and 6 are NOT ported** — GetNTFSVersion's extraction
     (:2997) and CollectTheLocationOfData (:3018) are not decoded in the
     corpus; the port runs steps 1/2/3/5 only, with the reference's error
     codes (0x1001/0x1008/0x1009/0x100b) preserved as typed variants.
  2. **The $FILE_NAME gates go through the filename parser** — the corpus's
     byte-level test (len@0x40 == 4 ∧ u64@0x42 == 0x540046004d0024 ∧
     u16@0x4a == 0, :2909-2912) and `name == "$MFT"` are the same
     semantics; the parser is the product's equivalent surface.
  3. **GetTotalSectors' combine op** — the reference combines the
     $Bitmap-derived size with the partition size via an UNRESOLVED op
     (:67726); the port takes the conservative `min` when both are
     non-zero, else the partition size as fallback.
  4. **The dry-run mapping to the contract kinds** — the corpus's numeric
     codes map onto the TS `RepairFindingKind` union (0x1001 →
     boot-sector-mismatch; 0x1008/0x1009/$Bitmap/root → mft-record-error;
     the backup probe → backup-dbr-stale); the union is product-side and
     no new kind was invented.
  5. **The dry-run never errors on a damaged volume** — a broken BPB
     (strict fail) or bootstrap fail reports the finding and returns; the
     reference's CheckDBR damaged verdict short-circuits the same way
     (FUN_180062330 @ R :67391-67504). The WRITE ops (FixFromDBR /
     UpdateDBR / Undo / the mirror sync) stay deferred: the Device trait
     is read-only by design; `canApply` stays false with the precise scope
     in docs/ROADMAP.md.
  6. **The CheckMFT re-derivation rides the product's bootstrap** — the
     corpus reads record 0 fresh at MFT_LCN × spc and re-derives the LCN
     from its own $DATA runs; the product's MFT bootstrap (T5) performs
     the identical validation at open, and the assessment reads the
     run[0] LCNs from the records themselves (mft_lcn/mirr_lcn).

## D27 — .rsf session alignment (wiring session T6, 2026-12-02)

Aligned to the corpus-documented reference design (rsf-format--scan-session.md):
record decomposition (v2 `VolumeContext` = records 2+3 incl. the boot snapshot),
`auto_<volume>_<MM_DD_HH_MM_SS>.rsf` naming with the FUN_140286930 sanitizer and
the real `$VOLUME_NAME` label, identity-verified volume re-attach on load.
Divergences, all deliberate and evidence-based:

1. **Stamp clock is UTC, not local time** — the reference embeds local
   SYSTEMTIME in the file name; DiskWizard's chrono-free civil clock is UTC.
   Presentation-only: `list_sessions` sorts by the embedded `savedAt` meta
   timestamp, not the file name.
2. **Store location** — `app_data_dir/sessions` (platform-correct) instead of
   the reference's module-dir `SaveScan` folder. Same semantics: per-session
   files, glob enumeration, auto-save accumulation.
3. **Container format** — pretty JSON, not the reference's 4 KB-chunked
   zlib with per-chunk stored/deflate fallback and corrupt-chunk → raw
   tolerance. UNRESOLVED-preserved per Decision B1.3: byte-format mimicry of
   a proprietary container is out of scope; a corrupt file fails loudly
   (`session-corrupt`), never partially loads.
4. **v1 sessions** — no volume identity → no auto-attach (preview/recovery
   refuse with their typed errors). The alternative — attaching by
   enumeration index — risks a silent wrong-volume read; forbidden.
