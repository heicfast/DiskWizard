# PARITY-DELTAS — deliberate divergences from the reference

> Companion to docs/ADR/0003-clean-room-port.md and worklog/PORT-MATRIX.md.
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

## D5 — Compressed $DATA (T10; PRESERVE)

- Reference: no decompression exists anywhere in the scan/recovery engine
  (verified greps, REF-NTFS §10).
- Product: raw extents copied as-is; flags surfaced at scan time.
- Delta: preserved — reference-equal.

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
