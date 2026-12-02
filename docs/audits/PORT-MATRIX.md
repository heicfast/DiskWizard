> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/PORT-MATRIX.md`.
> Clean-room port matrix (ADR 0003 companion) — every P0/P1/P2 row ported or precisely deferred; superseded by docs/PARITY-DELTAS.md + docs/ROADMAP.md.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# PORT-MATRIX — the clean-room port plan (gate document)

> Task-13 session consolidation (agent G's role, written by the main agent from the six
> Phase-0 sheets + the sibling Task-14 sheets). Baselines: product 898c1bc (sheets read at
> b4f03b1; engine drift since = 734b0ba noted inline), corpus be0cfe9.
>
> **Nothing in product code changes before this document is pushed.** Every port below
> is a clean-room re-implementation from understanding (ADR 0003, T4); every behavior row
> cites the corpus artifact that establishes it.
> Corpus note (2026-12-02): the corpus was re-uploaded as heicfast/DiskWizard_research @
> 0a2f26a (same content as easeus-drw-research @ be0cfe9, but de-branded file names —
> og-codebase EU*→DW*, BUILDPE/EaseUS-x64→BUILDPE/DiskWizard-x64, e.g. EUUserData now
> DWUserData, md5 unchanged — and re-workspace/artifacts/CORRECTIONS.md absent). All
> Phase-0-sheet corpus citations re-verified this date: 405/413 resolve (365 by cited path
> + 40 via that de-branding rename; 8 unresolved, all the missing CORRECTIONS.md; shipped
> config checksums verified — raw_signs.json bd6aef646edff8eadd62397f5e794c29,
> EUUserData/DWUserData bcc1724be0f8184fe8063d3398dba04d, FileFilter.xml and
> FilterFolder.ini BUILDPE copies byte-identical). Per-sheet counts: each sheet's header
> re-verification line.

## 0. Method

- Inputs: worklog/PRODUCT-STATE.md (current product, every claim path:line),
  REF-NTFS.md (NTFS engine spec, re-verified against the decompilations),
  REF-GRADING.md (recovery-chance model), REF-SIGNATURES.md (signature/category/filter
  tables), REF-LOADERS.md (module/dispatch/validation philosophy),
  REF-INVENTORY.md (component census). Cross-referenced, not restated:
  REF-PARAMETERS.md (136-row constant table), REF-SCAN.md (quick→deep transition),
  REF-BITLOCKER.md, PRODUCT-BEHAVIOR.md (Task-14 sheets).
- Decision vocabulary:
  - **PORT** — replace a current (weaker or divergent) implementation with the
    reference-equivalent behavior.
  - **ADD** — new surface the product does not have.
  - **PRESERVE** — current behavior already matches the reference's observable
    behavior (or the corpus does not document it — see UNRESOLVED); no change, and any
    gap is recorded.
  - **DEFER (P3)** — out of this session's scope; precise scope recorded here and in
    docs/ROADMAP.md (T18).
- No-hallucination rule: any behavior the corpus does not document is
  **UNRESOLVED — corpus does not document** (§5 ledger). It is never invented. Where the
  current product implements something the corpus is silent on, the product's behavior is
  PRESERVE + a PARITY-DELTAS entry.
- Per port: implementation (idiomatic Rust) + data model + integration + unit tests
  against controlled fixtures + fixture/E2E validation; corpus citation in the commit.

## 1. P0 — core NTFS engine (T5–T12)

### 1.1 MFT bootstrap and walk (T5)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | Record-0 sanity via `$MFT` name test: `$STANDARD_INFORMATION` flags bits 4\|2 AND `$FILE_NAME` name equal ([SD] FUN_1800411d0 @ :52109; FUN_180040d70 @ :51895-51940) | `from_boot` parses record 0 for the $DATA runlist only; no name sanity (mft.rs:101-130) | **ADD** the name+flags sanity gate before trusting record 0; fall back to $MFTMirr on failure (b below) |
| b | $MFTMirr fallback: mirror path re-inits from record 1's non-resident $DATA runlist; resident mirror $DATA = hard error ([NL] CNtfsMFT::InitMFT @ :17300-17420, ntfsmft.cpp:0xDA trace) | `read_record_with_mirr` covers records 0..4 only (mft.rs:168-181) | **PORT**: bootstrap falls back to the mirror's own $DATA runlist when record 0 fails the a-gate; per-record mirror fallback for 0..4 PRESERVE |
| c | Fragmented $MFT: record 0 carries $ATTRIBUTE_LIST (probe FUN_180041850(buf,0x20,0) @ :20741) → chain-follower FUN_18001a540 @ :20769-20870 — parse entries (type@+0, len@+4, ref@+0x10 low-48), resolve each ref through the extent map, read 0x1000 buffers, **re-validate+fixup per extension record**, install into the MFT extent map, merge until stable | $ATTRIBUTE_LIST entries parsed only (mft.rs:24-66); a record straddling extents is REFUSED (mft.rs:153-157); no chain following | **PORT** the $MFT-bootstrap chain follow (bounded: visited set + the reference's merge-until-stable loop). General per-file $ATTRIBUTE_LIST following is §5.1 — corpus documents it only for the $MFT |
| d | Chunked MFT walk: ≤0x8000 units per chunk, `vt[0x28]()<<15` buffer, per-chunk cancel ([SD] :17938-17939, :21018-21019; REF-PARAMETERS §A) | Per-record reads, no batching (scan/mod.rs via read_record) | **PRESERVE** — an unmeasured performance change is not a port; recorded as a performance candidate for the measured-reader roadmap item (ROADMAP item 4) |
| e | Boot math gates: sectors-per-record even, <0x11, 0→1; default 8 sectors/cluster if 0 ([SD] :1040-1045, :1025-1029) | Boot parse: pow2 checks, 512..=4096 sectors, signed record-size decode (boot.rs:56-81) | **PRESERVE** — stricter and volume-correct; the reference's gates are looser sanity checks (PARITY-DELTAS note) |

**Integration**: `crates/diskwizard-core/src/ntfs/mft.rs` (`from_boot`, new `MftExtents`
merge) + `ntfs/mod.rs`. **Tests**: unit (synthetic record-0 with $ATTRIBUTE_LIST chain,
name-gate accept/reject, mirror fallback); testkit fixture (fragmented $MFT image where
record 0's $DATA runlist is incomplete and the tail lives in an extension record).

### 1.2 Record parsing — fixup, attribute header, runlist (T6)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | USA fixup: USN compared on **only the first 2 sector tails** (FUN_1800411f0 @ :52129-52134); apply replaces every tail; validate passes **iff the attribute walk passes — a USN mismatch is swallowed** (FUN_180041bb0 @ :52513-52543); restore re-stamps the on-disk form (FUN_180041290) | `apply_fixup` REJECTS on any tail mismatch (`Error::TornRecord`, record.rs:94-97); module doc names ntfs-recover's swallowed bug as the thing not to reproduce (record.rs:3-8) | **PORT** the reference tolerance model: first-2-tail USN check; on mismatch skip apply but accept the record when the attribute walk validates (salvage-over-purity, REF-LOADERS §validation). The strict mode stays available for repair-side use. Rationale + the torn-fixture behavior change in PARITY-DELTAS |
| b | Header-plausibility gate before fixup: magic, usa_count < 0x11, alloc % 0x400 == 0, alloc ≤ 0x1000, alloc/0x200 ≥ usa_count−1, usa_ofs ∈ [0x2A,0x100] (FUN_180046160 @ :55187-55227) | parse_header validations: usa_offset ≥ 48, usa_count ≥ 1, sizes within record (record.rs:31-74) | **PORT** the missing plausibility bounds (alloc multiple/≤0x1000, usa_count<0x11 ratio check); PRESERVE the existing stricter bounds where they overlap |
| c | Attribute walk: cap at offset > 0x3F7, END terminator 0xFFFFFFFF (FUN_180041370 @ :52182) | iterate to used_size with 0xFFFFFFFF stop, min length 0x18 (attribute.rs:76-170) | **PRESERVE** — the 0x3F7 cap is 1-KiB-record-shaped; used_size is record-size-generic. PARITY-DELTAS entry (divergence: reference cap breaks 4-KiB-record volumes) |
| d | Runlist decode: nibble header, LE fields, sign-extension per field size (explicit masks 3/5/6/7-byte @ :41905-41927), sparse = offset-size 0 → LCN −1, terminator 0x00, bounds + field-size ≤ 8 checks (FUN_1800347d0 @ :41853-41970) | decode: LE, generic top-bit sign-extension, sparse=offset-size 0 → `lcn:None`, MAX_RUNS 16_384, terminator + bounds checks (runlist.rs:45-124) | **PRESERVE** — semantically equivalent (generic sign-extension covers the reference's per-size masks); PARITY-DELTAS notes the representation difference (None vs −1 sentinel) as internal |
| e | Resident $DATA becomes one synthetic run-list entry {ptr,len} (FUN_180034660 @ :41782-41797) — uniform interface | `resident: Option<(usize,u32)>` parallel to runs (scan/mod.rs:39-40) | **PRESERVE** (equivalent observable behavior; internal shape idiomatic) |

**Integration**: `ntfs/record.rs` (+`validate_fixup` split: check/apply/restore), `ntfs/attribute.rs`. **Tests**: unit — torn-first-tail-with-valid-walk now lists (the a-port), torn+broken-walk rejects, plausibility bounds; fuzz target `fuzz_mft_record` gains the tolerance path.

### 1.3 $FILE_NAME and parent chain (T7)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | Namespace picker takes the **first two** $FILE_NAME attrs; WIN32 beats POSIX beats DOS; both-POSIX → longer name wins; namespace byte ≥4 clamped to 4 (FUN_1800448b0 @ :54124-54162, FUN_180043330) | `choose` = min over ALL names by (namespace_rank Win32=0, POSIX=1, Win32+DOS=2, DOS=3, unknown=4; empty) (filename.rs:77-91) | **PORT** the first-two + longer-POSIX rule (observable delta exists for dual-POSIX hard links and >2-name records) |
| b | $FILE_NAME gate: record fails the walk if the name contains any of `" * / : < > ? \ |` (FUN_1800434f0 @ :53397-53423, validator FUN_1800433a0) | No invalid-char gate | **PORT** the gate (record dropped when the name is structurally invalid) |
| c | Metafile filter: name-in-15-entry-table + $STD_INFO flags 4\|2 (FUN_180034b20 → FUN_180040ea0/f20 @ :41992-42005, :51960-52014); props filters: flags&4, NULL name, name[0]=='$', plus $Tops/$TxfLog/$RmMetadata/$Repair ([SD] :21186, :5295-5324) | No metafile name filter — metadata records fall out via no-$DATA (Contentless, 734b0ba); `$`-prefixed records with $DATA (e.g. $UsnJrnl) WOULD be listed | **PORT** the metafile filter (name table + hidden+system flags; `$`-prefix filter) so metafiles never surface in results — matches the reference's listing behavior — then **FIXED**: the recycle-bin family (recycle-folder literals FUN_18002e5b0 @ :37388-37403, S- SID pattern FUN_180044490 @ :53987, $I/$R twin files) is exempt, or T7's filters drop $RECYCLE.BIN and recycle recovery disappears (device-e2e 46594623153; PARITY-DELTAS D19 — the corpus's recycle bridge is undocumented) |
| d | Parent reference: low-48 record + high-16 sequence captured; sequence never validated (REF-NTFS §4, gap 6) | `record_number(reference)` low-48 (ntfs/mod.rs:28-32); sequence captured in FileNode | **PRESERVE** (equivalent; no sequence validation in the reference either) |
| e | $STANDARD_INFORMATION timestamps win over $FILE_NAME (FUN_180006db0 @ :5343-5350) | $STD_INFO times override (scan/mod.rs:264-267) | **PRESERVE** (already equal) |

**Integration**: `ntfs/filename.rs` (picker), `scan/mod.rs` `record_outcome` (gate + metafile filter). **Tests**: unit — first-two picker cases, invalid-name rejection, metafile filter; testkit fixture with $UsnJrnl-style record carrying $DATA (must NOT appear).

### 1.4 Deleted-record detection and classification (T8)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | Deleted = in-use bit clear; status byte bit 0x08 + visible marker ([SD] :21152-21275) | `deleted = !hdr.in_use` (scan/mod.rs) | **PRESERVE** (equivalent) |
| b | Viability model (non-folder, props&0x10==0): strict `0x3ff < size` gate — files ≤1023 bytes take the fast path, no bitmap check; **sparse runs (LCN −1) excluded from both counters**; walk every run: `intact++` when the bitmap bit is set OR the secondary map claims it; **destroyed (not listed) only when 0 < total && intact == total** — partially-overwritten files stay listed (FUN_18001acc0 @ :21095-21302, errata #7/#2) | `confidence_for`: resident→High, sparse→Low, no-runs→Medium, no-bitmap→Medium, free==total→High, free*2≥total→Medium, else Low (scan/mod.rs:321-355) — everything listed, bitmap only feeds a heuristic grade | **PORT** the viability model as the listing gate: deleted non-dir files >1023 bytes with runs get the run-walk; all-claimed → dropped (destroyed); ≤1023-byte/resident → listed unconditionally. The bitmap-based band heuristics that remain are re-based on the same walk (see 1.7) |
| c | Extension records skipped (base-record test, erratum #2) | base_record != 0 → Contentless (734b0ba) | **PRESERVE** (equivalent since 734b0ba) |
| d | Secondary claim map (bitmap-obj[0xC] vtable +0x20) consulted alongside $Bitmap (REF-NTFS §5) | No secondary map | **PORT** as the live-extent claim map built from live records' runs during the walk (the reference's built-volume-bitmap analog; REF-NTFS §5 CNTFSBuildVolumeBitmap is doc-only, §11) |

**Integration**: `scan/mod.rs` (viability walk in `record_outcome` or a post-pass with the claim map; `ScanSummary` gains `destroyed`). **Tests**: unit — fixture matrix: ≤1023-byte deleted listed; fully-reallocated deleted dropped; partially-overwritten listed; sparse-run exclusion.

### 1.5 $Bitmap parsing and grading (T9)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | $Bitmap located by metafile name test (flags 4\|2 + name) — survives a damaged/renumbered MFT (FUN_1800410e0/FUN_180040d70 @ :52049-52074, :51895-51940) | Located by record number 6 (+mirr fallback) (bitmap.rs:15-68) | **PORT** name-based location (keep record-6 as the fast path; fall back to a name scan when record 6 is not $Bitmap) — then **FIXED**: real record 6 carries its cluster data as the unnamed non-resident $DATA (0x80), not 0xB0 (mkntfs AT_DATA, kernel ntfs3 $DATA stream, device-e2e 46596188396+); the loader accepts both forms and keeps a structural record-6 fallback (carrier: D15 @ d788437; structural fallback: D18) |
| b | Bit test: re-based scaled index, `buf[pos>>3] & (1<<(pos&7))` (FUN_18002c2e0 @ :35643-35657) | `is_allocated(cluster)` — same bit test (bitmap.rs:76-82) | **PRESERVE** |
| c | Grading of deleted records against bitmap = the 1.4b viability walk | confidence heuristics | covered by 1.4b (P0 T8); this row exists to close the session-prompt's $Bitmap item |

**Integration**: `ntfs/bitmap.rs`. **Tests**: unit — name-based location on an image whose record 6 is not $Bitmap; the real 0x80 form, the legacy 0xB0 form, and the structural fallback (name-signal-corrupt record 6).

### 1.6 Extent reading and validation (T10)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | Extraction budget = real size; resident extracted from the record; non-resident per-run reads | `read_data` budget `node.size` (real_size), resident re-read, per-run `min(run clusters, remaining)` (recover/mod.rs:72-142) | **PRESERVE** (already equal; the reference's 32-bit size windowing @ FUN_180043610/6b0 is decompiler noise, REF-NTFS gap 8) |
| b | Sparse-hole content semantics | Zero-fill on read (recover/mod.rs:131-137) | **PRESERVE** — UNRESOLVED in corpus (§5.2); zero-fill is the NTFS-correct semantic for holes |
| c | Compressed $DATA: no decompression anywhere in the reference engine (verified greps, REF-NTFS §10) | Raw copy, flags surfaced (recover/mod.rs + scan docs) | **PRESERVE** (reference-equal) + PARITY-DELTAS note |
| d | Cross-record extent-claim checks vs another record's first run (FUN_18001bf30 @ :22233-22252) | None | **PORT** as part of the 1.4d claim map (a live record's run claiming a deleted record's cluster ⇒ claimed) |

**Tests**: existing recovery suite stays green; claim-map matrix from 1.4.

### 1.7 Recovery-chance model (T11)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | 3-band ordinal grade (0 Low / 1 Average / 2 High), never a percentage; setter monotonic up-only (grade 0 never overwrites 2) (FUN_140089670/630 @ DRWUI :134188-134207) | Confidence {High, Medium, Low}; IPC maps to good/fair/poor + size==0→poor (results.rs:31-40) | **PORT** the verified inputs (below) + the monotonic up-only rule where grades are re-computed; band shape stays 3-band |
| b | Verified grade inputs: size<1 → Low; small-file fast path size<0x400 → High; same-type parent with valid extent proximity → parent High; ZFS type → High (N/A, NTFS scope) (FUN_14038ac90 @ :605686; FUN_14038b0e0/a470; REF-GRADING §2) | size==0 → "poor" only; bitmap heuristics otherwise | **PORT** the verified rules (size<1→Low; <0x400→High fast path on the fs-probe-true branch); parent propagation High |
| c | Deep-pass device/fs probes (vt[+0xb0]/[+0xb8]/[+0x100]/[+0xe8]) | — | **UNRESOLVED** (§5.3) — probe semantics undocumented; the product's bitmap-verified band assignment (all-free→High / partial→Average / else Low) is PRESERVE + PARITY-DELTAS as the documented stand-in for the undecoded middle |
| d | Display contract: `Recovery Chances: "High"`, Low/Average/High pills, `Waiting...` pre-grade (REF-GRADING §3, shot_26) | Grade pills good/fair/poor; preview Recovery Chances block exists in UI | **PORT** the band labels to the reference's (High/Average/Low) through the connector grade vocabulary; UI copy change is additive at the mapping layer |
| e | Grade persists in the session (.rsf node flag byte +0x73, survives export/import) (REF-GRADING §7) | Confidence serialized in FileNode (.rsf JSON) | **PRESERVE** (equivalent observable behavior: grade survives sessions) |
| f | Telemetry matched/total with the `<100 graded → matched=0` threshold (FUN_1401d6ff0) | None | **ADD** (small): summary counts graded-good/total on the scan summary — no UI dependency |

**Integration**: `scan/mod.rs` (Confidence computation), `ipc/src/results.rs` (band mapping), `dto.rs` grade strings; testkit expectations updated. **Tests**: unit — size rules, monotonicity, parent propagation; bridge test — grade labels.

### 1.8 P0 end-to-end validation (T12)

Seeded-image E2E (Linux `cargo test`) + the windows-e2e machinery (device-e2e.yml) with new
fixture classes for every ported behavior: fragmented-$MFT bootstrap, torn-tolerated record,
metafile filter, viability matrix, name-located $Bitmap, grade labels. Artifacts under
`worklog/VALIDATION/p0/`.

## 2. P1 — reconstruction and filtering (T13–T16)

### 2.1 Directory tree reconstruction (T13)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | Orphan root named **"File Path Lost"** (FUN_180037ea0 @ [SD] :44708-44713); DRWUI groups "File Path Lost" (type 0x18) and "Reconstructed" (type 7), "Unimportant Files" (REF-NTFS §8) | Orphans → `Lost Files/<name>` (scan/mod.rs:379-383) | **PORT** the root label ("File Path Lost") + the two-group model where documentable; "Unimportant Files" group semantics are doc-thin — port only what §8 establishes |
| b | Cycle handling | Cycle break at smallest record number, counted (scan/mod.rs:346-348) | **PRESERVE** — UNRESOLVED in corpus (§5.4); product behavior documented in PARITY-DELTAS |
| c | Live children of deleted parents | Kept under the deleted parent's path | **PRESERVE** — UNRESOLVED in corpus (§5.4) |
| d | USN name/parent backfill (the §7 chain) | None | **DEFER (P3)** — the chain belongs to the complete engine's lost-MFT path (REF-NTFS §11); precise scope in §4. It is the highest-value post-deep-scan port |

### 2.2 Reconstructed-files-with-structure (T14)

The reference result-group model ("Reconstructed" type 7; the reference UI's reconstructed
tree section) — port the group semantics the corpus documents (§8); anything beyond
REF-NTFS §8 / REF-SCAN is UNRESOLVED and not invented. Decision: **PORT what §8 documents
(group identity + which nodes land there: engine-side synthetic-root records), DEFER the rest.**

### 2.3 Filtering predicates and priority ordering (T15)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | Junk filter: FilterFolder.ini verbatim lists — folders (Config.Msi, $Windows.~BT/WS/TMP), files (desktop.ini, .DS_Store, $UsnJrnl, …), localized New-Folder set + System Volume Information, TxtViewFiles preview whitelist, SumaryFileType unification groups (REF-SIGNATURES §6, og-codebase/config/FilterFolder.ini) | `hide_empty_files` only; no junk filter (results.rs:126-202) | **PORT** the junk filter (folder/file name equality) into result listing |
| b | Priority order: PriorityDisplayType.xml 5-tier (Picture, Video, Document, Audio, Archive) + 2-digit within-category sort keys (REF-SIGNATURES §5.4) | Sort fields name/modified/type/size/confidence (results.rs:214-242) | **PORT** the priority ordering as the type-sort order (5-tier + within-category keys) |

### 2.4 Category classifier (T16)

| # | Reference behavior (cited) | Product today (cited) | Decision |
|---|---|---|---|
| a | FileFilter.xml membership: 8 categories (Graphic 320, Document 432, Email 19, Audio 281, Video 217, Archive 219, Bookmarks 1, Other 0) — 1,481 unique extensions, verbatim census in REF-SIGNATURES §5.3 | classify::category — hand-rolled ~30-extension table, 8 output names (classify/mod.rs:5-23) | **PORT** the category membership table (data derived from the corpus config, cited) + the 8 reference category names; the unification groups (2.3a SumaryFileType) feed summary counts |

## 3. P2 — support systems (T17)

> **STATUS (T17 port, e0a347b):** rows a/b/c DONE; **RECONCILED the same
> session** to the code-pinned scan-time semantics (worklog/T17-SEMANTICS.md
> @ 6e64e03, the parallel session's dig): first-match-wins over the
> length-DESC flat array (confidence decorative), KB min/max gates, the
> pinned tail placement [SIZE-(50-O)], the 4CC→u16→list dispatch order, the
> code-pinned u16 table, and the corrected validator details — PARITY-DELTAS
> D24 (amending D20-D23). — `crates/diskwizard-core/src/signatures/`
> (raw_signs.rs + generated raw_signs_data.rs, magic.rs, validate.rs, mod.rs): the 139-entry
> registry with loader/parse semantics and match surface (row a), the dual magic registries
> u32+u16 with dispatch and type-IDs (row c), the 8 grammar validators + generic rules
> (row b). Entry surface: classify::sniff re-based on the registry dispatch. Interpretation
> boundaries and doc-internal inconsistencies recorded in PARITY-DELTAS D20-D23. Row d stays
> PRESERVE (architecture target, not a port target).

| # | Reference behavior (cited) | Product today | Decision |
|---|---|---|---|
| a | Signature registry: raw_signs.json 139 entries — extension, header/tail hex signs, confidence ∈ [0.5,1.0], min/max size; loader semantics: header at offset 0, tail at EOF, size-gated, confidence ranks overlapping candidates (FUN_18001ea40 @ :23765-24108; REF-SIGNATURES §1) | classify::sniff — 4 magics, no registry (classify/mod.rs:27-41) | **PORT** the registry (data table + match semantics) as the engine's format-identification surface |
| b | Grammar validators: ZIP CD walk, PST, RAR4, MKV EBML vint, HEIC, PDF, JPEG SOF precision-8, WPG + generic header/footer/min-max/confidence rules (REF-SIGNATURES §4) | None | **PORT** the 8 validators + generic rules (content validation beyond magic — feeds recovery confidence and the bench's content classification) |
| c | Dual magic registries: u32 4CC (70 keys) + u16 LE first-two-bytes (39 keys) dispatch (FUN_180004320 @ :2517-2918) | None | **PORT** alongside (a) — the analyser dispatch keyed by magic |
| d | Loader/dispatch utilities (MOM module system, engine factory contract, read cache) | Product has its own device/scan architecture | **PRESERVE** — the product's architecture is the integration target (ADR 0001); the reference's loader model is the evidence for behavior, not a port target. The read cache (CStorageDeviceWithCache) is a measured-performance candidate → ROADMAP item 4 |

## 4. P3 — deferred with precise scope (T18 → docs/ROADMAP.md)

1. **Other filesystems** (FAT, exFAT, ext4, HFS+, Btrfs, ZFS, ReFS, LDM): corpus
   documents all 9 engines (REF-INVENTORY; per-engine deep-dives) — port one at a time
   behind the Device/NtfsVolume traits after the NTFS line is validated; each engine's
   EUCreate<FS>Searcher factory contract is the entry citation.
2. **Carving beyond signature detection**: RAWSearchDLL's 106 analyser classes in 6
   families (brance/bruteforce/filegen/rawspeed/special/xjq — REF-SIGNATURES §3);
   the signature registry (P2) is the entry surface; the full carving pipeline needs the
   deep-scan walker first.
3. **USN journal backfill chain** (REF-NTFS §7, all functions cited): $Extend location →
   $UsnJrnl → "$J" stream → USN_RECORD_V2 parse (reason 0x200 delete filter) →
   name+timestamp backfill of deleted/lost refs; depends on the deep-scan/lost-MFT path
   (ROADMAP item 1).
4. **Deep scan** (raw-sector MFT anchoring via $LogFile RSTR pattern, MFT-candidate run
   walker — REF-NTFS §7c/§11): stays ROADMAP item 1; this session's ports are
   quick-scan-side.
5. **Imaging, VSS, BitLocker, repair chain, read-ahead/cache performance**: unchanged
   ROADMAP deferrals; BitLocker research is already scoped in REF-BITLOCKER.

## 5. UNRESOLVED ledger — corpus does not document (never invented)

1. General per-file $ATTRIBUTE_LIST following (documented only for the $MFT bootstrap chain, REF-NTFS §9) — product keeps its ROADMAP item 2 deferral.
2. Sparse-hole read semantics on content reads (§10) — product zero-fills (NTFS-correct).
3. Compressed-$DATA recovery output (§10) — raw stream (reference-equal absence of decompression).
4. Tree-cycle handling + live children of deleted parents (§8) — product behavior preserved.
5. DRWUI deep-pass device/fs probe semantics (REF-GRADING §2) — product's bitmap-based band assignment stands in (PARITY-DELTAS).
6. Grade-1 "Average" numeric identity — inferred from the UI mapping site (REF-GRADING §8.7); ported as the middle band.
7. "Recoverability finish match.." emitting site; RecoveryChancesTipsWidget copy; per-grade QSS colors (REF-GRADING §8) — not ported.
8. Numeric confidence→grade bridge from raw_signs.json (REF-GRADING §6) — none documented; the registry's confidence ranks candidates only.
9. FilterFolder FatFilterName matching scope (exact vs substring) beyond name equality — ported as equality per the doc's stated rule.
10. 0x3F7 attribute-walk cap on >1-KiB records — treated as 1-KiB-shaped; product keeps used_size bound (PARITY-DELTAS).
11. The volume-root record's (5, ".") fate in the reference's result stream — the props filters ([SD] :21186: flags & 4, name[0]=='$') would drop it (it is hidden+system on every real volume), but the corpus documents no root special-case and the reference UI obviously has a tree root. Product: the root record is exempt from the system-flag filter (PRESERVE — structural root), recorded in PARITY-DELTAS D13.

## 6. Ordering and dependencies

```
T5 (MFT bootstrap: 1.1a/b/c)  ──┐
T6 (record parsing: 1.2a/b)   ──┤── T8 needs T5+T6 (walk + fixup tolerance)
T7 ($FILE_NAME: 1.3a/b/c)    ──┤
T9 ($Bitmap: 1.5a)            ──┴── T8 (viability: 1.4b/d, 1.6d) ── T11 (grading: 1.7)
                └─────────────── T12 (P0 E2E) after T5–T11
T13 (tree: 2.1a) ── T14 (2.2) ── T15 (2.3) ── T16 (2.4)   [T16 before T15 final ordering]
T17 (P2 registry/validators) ── feeds T11 confidence surface where documented (none — independent)
T18 (P3 deferrals documented) · T19 (full E2E + CI sweep) · T20 (handoff)
```

## 7. Validation plan (per port)

- Unit tests against hand-built records/buffers (every table row's decision).
- Testkit fixture classes (fragmented $MFT; torn-but-valid record; $UsnJrnl-with-$DATA;
  viability matrix: all-reallocated/partial/all-free; record-6-is-not-$Bitmap;
  dual-POSIX names; FilterFolder junk names).
- `cargo test` (Linux) green per port; `scripts/dev/check-windows.sh` (fmt + clippy +
  windows-target clippy) before every push; device-e2e.yml provides the real-Windows
  leg (standing constraint: this sandbox is Linux; "real Windows" runs through the
  repo's windows-latest CI).
- Artifacts and results under `worklog/VALIDATION/<module>/`; PARITY-DELTAS entries for
  every PRESERVE-where-undocumented or deliberate divergence, each with rationale.

<!-- T17 continuation (2026-12-02): §3a/b/c rows are DONE (e0a347b + the
fidelity-fix commit). The port's match semantics were corrected to the
code-pinned T17-SEMANTICS.md (this repo): KiB gates, (50−O) tail placement,
tail-required-when-present, sign-length ranking (confidence decorative),
u32→u16→signs dispatch order. Remaining audit surface: signatures/validate.rs
and signatures/magic.rs table rows vs T17-SEMANTICS Q3/Q4 (the doc's u16
table has 4 code-corrected rows: 0xFFF8/0xFFF9 absent, 0x4D4D = New3DS not
TIFF, 0x4449 = MP3Analyzer, 0x3939 missing from the doc). -->

<!-- T18 (2026-12-02): the dedicated recycle-flow port is DONE (the D19
follow-up deferral): scan/recycle.rs — the $I parser (FUN_1800365f0 @
:43318-43483), the flip-rule twin pairer (FUN_1800362f0 @ :43170), the
descendant partitioner (FUN_1800369e0 @ :43544 / FUN_18002e5b0 @ :37355),
name restoration + recycled flag (node+0x74 |= 4) + the consuming dedup,
integrated at the bridge's tree-build stage (state.rs). PARITY-DELTAS D26
records the bridge divergence + the not-ported prose-level presentation
contract. DEEPSCAN-SEMANTICS corrected ROADMAP item 1's scope: no vendor
FILE-stride orphan scan exists — the vendor's complete-scan surfaces are
the RSTR-anchored MFT locator (FUN_18000c890 @ :9452-9880), the
candidate-run orphan sweep (FUN_18001a980 @ :20957-21046), and the
$MFTMirr cross-reference; the FILE+fixup stride walk is external OSS prior
art only (ntfs-recover scanner.rs:314-358, mft-rescue). -->
## 8. Port-surface extension — continuation session 2026-12-02 (opened on 7228d75, rebased onto the sibling sessions' chain)

> Rebase context: while this session's six agents extracted, parallel sibling
> sessions closed the SMART line (T10 IPC 215a589, T11 UI 9d11a54, T12-T17
> evidence/matrix/release bbedee5 + CI fixes 0c0ea50/c565875) and ported the
> recycle flow (f0ac815, PARITY-DELTAS D26), and published PORT-MATRIX-2.md
> claiming the queue: USN journal, $ATTRIBUTE_LIST, 'FILE0', hex-datarun,
> RawConfig gates/stats, FAT, exFAT. This §8 is therefore the COMPLEMENT —
> the rows only this session's six sheets cover. Six new sheets (2,772 lines,
> all corpus-cited at FUN-address level): SMART-REMAINING.md, REF-RECYCLE.md,
> REF-NTFSLIB.md, REF-VOLUME-CHECK.md, REF-DEEP-SCAN.md, REF-PARTITION-EXT.md.

| # | Module / algorithm | Evidence sheet | Integration point | Priority / state |
|---|---|---|---|---|
| 8.1 | SMART line completion (providers + IPC + UI + evidence + release) | SMART-REMAINING.md + SMART-PLAN.md | src-tauri commands, dto, contract.ts, health-page.tsx, smart-e2e.yml | **DONE by sibling sessions** (215a589, 9d11a54, bbedee5, 0c0ea50, c565875) — this session's sheet becomes the audit record |
| 8.2 | Recycle-bin flow ($I parser, twin pairer, partitioner, name restoration) | REF-RECYCLE.md ([SD] FUN_1800365f0 @ :43318, FUN_1800362f0, FUN_1800369e0, FUN_18003a2b0) | scan/recycle.rs + bridge tree-build | **DONE by sibling session** (f0ac815; D26) — REF-RECYCLE.md adds the $I +0x08/+0x10 UNRESOLVED confirmation and the group-marker −20210705 evidence |
| 8.3 | $ATTRIBUTE_LIST following | PORT-MATRIX-2 row 8.2 | ntfs | **CLAIMED by sibling queue** — not this session |
| 8.4 | USN journal chain | PORT-MATRIX-2 row 8.1 (REF-USN-JOURNAL.md) + REF-DEEP-SCAN Part 2 (independent confirmation: field set + framing rules agree) | ntfs/usn.rs | **CLAIMED by sibling queue** — REF-DEEP-SCAN Part 2 stands as the cross-check evidence |
| 8.5 | **NTFS attribute decompression — LZNT1 only** (DONE this session — ntfs/lznt1.rs + the recover read-through + testkit fixtures + integration round trip; VALIDATION/lznt1/; PARITY-DELTAS D5-supersede + D27) (chunk total (h&0xFFF)+3, bit15 raw/split, 1 flag byte / 8 tokens LSB-first, len=(t&(0xFFF>>n))+3, disp=t>>(12−n), n=halvings(out_pos−1), disp−1 stored, zero-header unit = stored raw; NO XPRESS/LZX — zero grep hits corpus-wide; encoder mirror FUN_1800012b0 for round-trip proof) | REF-NTFSLIB.md §1 ([NU] FUN_1800213e0 @ :25865, FUN_180020e90 @ :25644; [NL] encoder FUN_1800012b0) | ntfs/lznt1.rs + recover reader compressed-$DATA read-through | **P1 — this session** (resolves §5 item 3: the corpus DOES document decompression, in the .mo line; deliberate improvement over the reference engine copy — PARITY-DELTA to record) |
| 8.6 | **EBR chain walk** (types {0x05,0x0F,0x85}, first-hop absolute then EBR-relative, self-loop guard, 49-EBR cap, ≥2-entry invalid-EBR stop, bad signature → empty table) + **GPT hardening** (CRC32 poly 0xEDB88320 header+entries, entry size == 0x80, 128 clamp, backup GPT; DONE this session — VALIDATION/partitions-ext/, PARITY-DELTAS D28; the GUID→name table + LDM detection stay deferred: no consumer surface) | REF-PARTITION-EXT.md (Partition_decompiled.c FUN_18002de80 @ :32060, FUN_1800078d0) | partitions.rs | **P1 — this session** |
| 8.7 | **NTFS volume validation** (6-step CCheckNTFSVolume with error codes 0x1001/0x1008/0x1009/0x100b; strict DBR validator) + **CheckMFT/IsValidRootDir/GetTotalSectors re-derivations** (DONE this session — ntfs/volume_check.rs + the dryRunRepair IPC upgrade; steps 4/6 UNRESOLVED, the WRITE ops deferred; VALIDATION/volume-check/, PARITY-DELTAS D29) + RawFixer NTFSFixer (CheckMFT $MFT-run walk re-derived from record 0's $DATA; IsValidRootDir; FixFromDBR backup-at-last-sector + mirror-rebuild-from-primary; UpdateDBR template + 13-entry spc table + dual-sector write; 3-target Undo; FixByScanSector 4-state protocol; writability test gating) | REF-VOLUME-CHECK.md (RawFixer FUN_180062bd0 @ :67742, FUN_18005f890, FUN_1800616d0, FUN_180061170; FileSystemCheck 6-step) | partitions/scan validation gate; the connector's dryRunRepair/applyRepair deferred surface | **P2 — this session** |
| 8.8 | Deep scan (engine complete pass) | REF-DEEP-SCAN.md Part 1 + DEEPSCAN-SEMANTICS.md (sibling evidence — scope corrected: RSTR-anchored MFT locator + candidate-run orphan sweep + $MFTMirr cross-ref; no FILE-stride vendor scan) | scan second pass | **P2/P3 — evidence now double-pinned; the port itself stays deferred unless the session's back half allows** |
| 8.9 | **Lost-partition scan scaffold** (OneByOne / WithinSingleCylinder / DependOnGeometry generators, 4-level registry) + **partition-layer FS recognizers** (exFAT full-BPB probe, ReFS, BitLocker "-FVE-FS-", LDM PRIVHEAD) | REF-PARTITION-EXT.md §10-11 | partitions.rs / device layer | **P2/P3 — this session's back half** |

UNRESOLVED ledger additions (from the six sheets):
- $I header +0x08 size / +0x10 FILETIME: corpus code never reads them — the
  landed recycle port's choice stands (REF-RECYCLE §3 confirms the D26 record).
- $LogFile transaction backfill: anchors only — stays UNRESOLVED.
- $EFS decryption: absent — stays UNRESOLVED.
- USN "$Max": zero corpus hits — not ported.
- XPRESS/LZX: zero grep hits corpus-wide — LZNT1 is the entire documented
  surface; the decompression port covers LZNT1 only.

This session's ordering: 8.5 → 8.6 → 8.7 → 8.9 (8.8's evidence contributions
already landed via DEEPSCAN-SEMANTICS; the walk itself is re-scoped P3).
Every port: corpus citation in the commit, behavioral test, integration point,
validation sheet under worklog/VALIDATION/.
