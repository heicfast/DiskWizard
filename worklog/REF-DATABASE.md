# REF-DATABASE — Reference Product (EaseUS Data Recovery Wizard) Local Persistence Design

> Agent E, Phase 0 read-only survey. Corpus: `/home/z/my-project/easeus-drw-research` (decompiled DRW codebase).
> Question: does the reference use SQLite (or any embedded DB) for sessions/results, and what is its persistence design?
> Method: corpus grep + artifact reading, every claim cited. DOCUMENTED vs INFERRED vs NOT-DOCUMENTED is marked per claim.

## 1. VERDICT — the reference does NOT use SQLite as an application database

**DOCUMENTED (negative evidence, verified by binary grep over the whole corpus):**
- `grep -r -l -a -E "sqlite3_open|sqlite3_exec|CREATE TABLE|INSERT INTO" og-codebase/` → **zero matches** in any of the ~90 binaries (DRW.exe, DRWUI.exe, RAWSearchDLL.dll, DRWService.exe, all SearchDLLs, BUILDPE payload).
- No `QSqlDatabase` / QtSql module strings in DRWUI.exe (grep, zero matches).
- The only `sqlite` string hits in the corpus are: `og-codebase/raw_signs.json` (sign entry `"sqlite"` — a carving signature header), `og-codebase/FileFilter.xml` (extension `<Extention>.sqlite</Extention>` for classification), and the RAWSearchDLL analyser registry. All are **carving-target knowledge** (recognizing and recovering .sqlite/.db files of the user's disk), not app-internal storage.
  - Corpus citation: `re-workspace/artifacts/SearchDLL/rawsearchdll--analyser-registry-census.md:67` — "`SQLi` | 0x694c5153 | **SQLite database** (carves .db/.sqlite) | DB chain" — an analyser that *finds* SQLite files on damaged disks.
  - Corpus citation: `re-workspace/artifacts/SearchDLL/rawsearchdll--analyser-registry-census.md:129` — "Database carving exists (SQLite `SQLi` + dBase + Access MDB + Outlook Express Dbx + PST…)".
- No `.db`/`.dat`/`.sav` app-database files ship with the product (only `unins000.dat`, the Inno Setup uninstaller log — third-party installer artifact).

**Conclusion: the reference's "local database" is a proprietary, zlib-chunked, append-record container: the `.rsf` Recovery State File, plus an AES-encrypted config cache `DRWCfg.bin`.** Sessions and results are persisted as serialized in-memory object trees, not as queryable database rows.

## 2. THE SESSION STORE — `.rsf` (Recovery State File)

**DOCUMENTED** — fully reversed and validated by the corpus; primary artifact:
`re-workspace/artifacts/SaveScan/rsf-format--scan-session.md` (494 lines; parser `scripts/rsf_parser.py`, `scripts/rsf_record4_grammar.py` validated on 3 shipped samples to EOF: 36.0/29.9/226.7 MB decompressed, 1,986,806 nodes).

### 2.1 Container (file:line refs = rsf-format--scan-session.md)

- File header 0x84 bytes: magic `EA F4 B3 1B 05 43 B6 4A B4 B8 24 4A 33 D9 13 BB`, then dwords `0x1F43`, `0xD739`, version `1`, zero padding, unit size `0x200`, record count `4` (§2, lines 25–35).
- Then a stream of **records**, each with a 36-byte (0x24) header: 16-byte magic + **16-byte SessionId** + dword `chain` (data size). Writer seeks to EOF, writes header with chain=0, remembers offset, and **re-writes the header with the final size on finalize** (§2.1, lines 37–45; writer FUN_14051af90, reader FUN_14051b0b0).
- Reader scans records by SessionId match, skipping `chain` bytes per record — i.e., **record-level addressing, no index** (§2.1, lines 45–47).

### 2.2 The four records (session schema) — DOCUMENTED (§2.2 lines 55–75, §5 lines 133–240)

| Record | GUID id (in .rdata) | Decompressed content |
|---|---|---|
| 1 — session state | `f144ae6e a75cf849 bd8d7126 d446aaca` | 12 B: entryCount + per-special-partition entries (u64,u64,u32,u8,u64,name) + 4 flag bytes (is-whole-disk etc.) |
| 2 — volume/session info | `2565c07d 8a638c4a b7d16419 641247db` | 147 B: `0x7F` sig + volume name[100] + devtype + SYSTEMTIME + 2 stat qwords + flags |
| 3 — partition context | `16f4f594 17436745 ae4415b3 21ed998` | 7,185 B: 1781 B in-memory partition struct memcpy + 5400 B volume-device blob incl. **512-byte boot-sector snapshot** (disk identity) |
| 4 — result tree | `6cf208d2 8c07344e 9d71d91f 535f7b57` | the **complete found-file tree** (36 MB on the 9 MB sample; 374,091 strings) |

Owner classes (RTTI, decompiled): `IRSData` → `CRSData` → `CRSDataEx` (**0x81178 = 528,632 bytes** object — the in-memory session model), writer `CSaveAndRestoreResult::SaveResult` (DRWUI_decompiled.c lines 440936–441210), tree writer/reader `CFileNodeRS::SaveFileTree`/`RestoreFileTree` (lines 186446–187150).

### 2.3 Node model persisted (the "rows" equivalent) — DOCUMENTED (§5.4, lines 241–300; companion `rsf-record4--tree-node-grammar.md`)

- Two node classes: **`CFileNode` (147 B)** — lightweight, 99.99% of the tree (per-file entries) — and **`CFileSystemNode : CFileNode` (656 B)** — full nodes, roots + volume shortcuts only (17 in sample I_). In-memory layout: parent/first-child/next/prev-sibling pointers at +0x08..+0x20, `IFileProperties*` content at +0x30, type/flags qword at +0x50 (**−0x10 = "hidden", filtered from second root list**), stat blob 0x28 B at +0x98, `std::vector<CHN*>` children at +0x210.
- Each node's content is a per-FS **`IFileProperties`** object — 10 classes with type codes: 3 `CRAWFileProperties`, 4 `CExFatFileProperties`, 5 `HFSPlusFileProperties`, 6 `RefsFileProperties`, 7 `CBtrfsFileProerties` (vendor typo preserved), 8 `CEXT4FileProperties`, 9 `CGenericFileProperties`, 0xC `ZfsFileProperties` (companion md §3 table; type 0xB exists in memory but **is never serialized**).
- Wire format: **BFS walk with a class-selector marker** (0 = CFileNode, 1 = CFileSystemNode, `0xFFFFFFFF` = end-of-children sentinel) — `rsf-record4--tree-node-grammar.md` §2–3.
- **Extents are persisted**: location data uses the **NTFS datarun nibble grammar** (`CNoneResidentNTFSDataRunList` vftable literally reused for ReFS — decompiled line 992855; companion §4). So a node row ≈ name + stats + flags + per-FS body + datarun list (the extents needed to re-read the file's bytes without rescanning).

### 2.4 Chunked compression (the storage engine) — DOCUMENTED (§3, lines 77–107)

- Per-record chunk framing: `u16le header || payload`; bit 15 = 1 → zlib deflate stream, 0 → stored raw; bits 0–11 = `payload_size − 1` (payload ≤ 4096 B). Reader FUN_140519ac0, writer FUN_14051a190, **bidirectionally verified**.
- Compressor `CZlibCompressor` **level 5**, 4 KB input blocks from a 512 KB staging buffer; compressed chunk emitted **only if smaller than raw** (else stored) — per-chunk adaptive.
- Decompressor `czlibdecompressor` is a statically-linked zlib port (`wbits 15`, 32 KB window).
- **Crash-tolerance: on any decompression failure the reader falls back to memcpy of the raw payload** (§3.2) — graceful degradation for a recovery product.

### 2.5 Save/load behavior, file naming, lifecycle — DOCUMENTED (§5.5, lines 443–452; workflow doc)

- Auto-save files: `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf`, enumerated by FUN_140273940 (`auto_*` + `.rsf` in the SaveScan folder). User saves via QFileDialog with filter `Recovery State File(*.rsf)|*.rsf` (FUN @1313528).
- SaveScan folder = module dir + `"SaveScan"` (FUN_1402737f0). Volume-name chars `/ * : ? " < > |` sanitized to `_` (FUN_140286930).
- UI strings: "SaveScanSession", "RestoreScanSession", "(1-Save Scan Result", "(1-Import Scan Result", `LastScanRecordView` (page listing past sessions) — rsf artifact header, lines 9–11.
- Resume = "Load Scan Session" re-materializes the full tree via `CFileNodeRS::RestoreFileTree` **without rescanning**; then recovery reads content through the engine stream abstraction (architecture/04-recovery-workflow.md §7 step 5: "source reads come from the engine/scan-session abstraction (vtable-mediated IFileProperties/IInWindowStream), which for damaged volumes read through EPMNtDrv raw sector IO").
- Architecture/04-recovery-workflow.md:156–165 (§8 SESSION PERSISTENCE): "'Save Scan Session' → .rsf … session flags → volume name+timestamp → scan metadata → the FULL found-file tree … lets the user close the app and resume/recover later without rescanning".

## 3. PERSISTENCE / TRANSACTION BEHAVIOR

- **WAL / journal / pragma / commit batching / checkpoints: NOT-DOCUMENTED and effectively absent** — the corpus documents a single-file append-with-header-rewrite format; no transactional machinery exists in the .rsf design (the "checkpoint" hits in worklog.md are Ghidra CI worklog prose, not product behavior).
- **Crash recovery: DOCUMENTED as graceful-degradation, not transactional** — corrupt-chunk fallback to raw payload (rsf artifact §3.2); the writer's seek-to-EOF + rewrite-header-later sequence (§2.1) implies an interrupted save leaves a trailing record with chain=0/short data, which the id-matching reader would skip; corpus does NOT document an explicit resume-after-crash or "session marked incomplete" flag. **NOT-DOCUMENTED**: auto-save trigger frequency (samples prove auto-saves happen; the timer/trigger condition is not decoded).
- **Per-session vs persistent cache: DOCUMENTED as per-session** — .rsf holds one scan session's tree; multiple auto_*.rsf files accumulate side-by-side in SaveScan/ (3 shipped samples from the same day, one per volume). No cross-session dedup/merge store is documented.
- Progress: save progress bar maps 40% → 65% across the record-4 tree walk (`percent = 0x28 + (processed * 0x32) / (total * 2)`, companion md §5) — useful for DiskWizard's save UX.
- Related persistent store: **`DRWCfg.bin`** — AES-256-CBC, hardcoded key `XZJE151628AED2A6ABF7158809CF4F3C`, IV `XZJ2030405060708`, 0x80-byte padded config blocks (rsf artifact §6, lines 453–461; `re-workspace/artifacts/config-files/drwcfg-bin--aes-config-cache.md`). Config cache only — not results.

## 4. QUERY BEHAVIOR (filter/search/paging)

- **No SQL, no LIMIT/OFFSET, no WHERE pushdown: NOT-DOCUMENTED because absent.** Filtering is documented as **in-memory thread-based passes over the live tree**, not DB queries:
  - architecture/04-recovery-workflow.md:103–110: classification `CSetClassifyThread` (FileFilter.xml, 8 categories), validity `CCheckNodeThread`, filtering `CAdvanceFileFilterMgr` + FilterFolder.ini (extension/size/date advanced filter, `CSetFilterThread`), sorting `CSortNodeThread`, selection `CSelNodeThread`.
  - **Browse-while-scanning is DOCUMENTED at runtime**: `re-workspace/artifacts/UIUX/dynamic-ground-truth--scan-phase-captured.md:57` — "the UI is fully interactive during the scan (tree populated, list browsable, preview panel live) — the incremental-scan architecture (results emitted as found, tree updated via signals)"; and line 105: the "Reconstructed" branch grows live 1→16 during advanced scanning (RAW carving results streaming into the tree). The 3-branch root structure (Windows(C:) / File Path Lost / Reconstructed) = the .rsf record-4 roots, live-verified (lines 43–55).
- **INFERRED** (from the above): results are held as a live in-memory tree and re-filtered by worker threads; the .rsf is the serialized snapshot of that tree. Nothing in the corpus suggests any queryable secondary index.

## 5. SESSION FORMAT SUMMARY (what DiskWizard's .rsf-equivalent must carry)

DOCUMENTED minimal set for a resumable session: (a) session state/flags record; (b) volume identity + timestamp + stats record; (c) partition + disk identity + boot-sector snapshot record; (d) the full result tree — nodes with name, stat blob (counters/sizes/times), type/flags, per-FS properties, and **extent (datarun) lists** so file content can be re-read without rescan.

## 6. Alignment guidance for DiskWizard

DiskWizard today persists whole-file JSON `.rsf` sessions. The corpus supports these alignments:

1. **Do NOT introduce SQLite to match the reference — the reference has none.** Keep/derive a file-based store. Record in Phase 3 as **UNRESOLVED only if DiskWizard *wants* a queryable store**: "corpus does not document a local database; reference uses a proprietary zlib-chunked record container (.rsf)". A SQLite store in DiskWizard would be an improvement beyond the reference, not an alignment.
2. **Adopt the record decomposition** (state / volume-info / partition-context / tree) rather than one opaque blob — it is the reference's documented session schema (rsf artifact §2.2, §5).
3. **Per-node tree serialization with typed nodes + extents**: map DiskWizard's nodes/results onto the two-tier model — structural node (children/order/flags) + content record (per-FS or generic: name, size, times, extents). Extents in the session are what make resume-without-rescan actually work (workflow §7 step 5).
4. **Chunked compression with per-chunk stored-vs-deflate fallback** (4 KB chunks, level-5 zlib, emit compressed only if smaller) and **decompress-failure → raw fallback** for corruption tolerance (rsf artifact §3). DiskWizard's whole-file JSON could adopt chunked framing for large trees.
5. **Auto-save naming + folder convention**: `<dir>/SaveScan/auto_<volume>_<timestamp>.rsf`, sanitized volume names, one session per volume per scan, listable by glob (§5.5).
6. **Save progress mapping** (records 1–3 = first 40%, tree walk 40→65%, compression/finalize the rest — companion §5) maps onto a DiskWizard progress callback.
7. **Filtering stays in-memory/threaded over the live tree** (classify/check/filter/sort threads, workflow doc §7) — if DiskWizard adds SQLite, that is a deviation from the reference, justified only by its own paging/filter needs, and should be labeled as such in the wiring session.
8. **UNRESOLVED (record in Phase 3)**: auto-save trigger frequency; explicit "session incomplete/resumable" marker semantics; any cleanup/rotation policy for accumulating auto_*.rsf files (none documented); stat-qword semantics naming (rsf artifact §8 lists these as soft labels).

## 7. Evidence index (primary citations)

| Claim | Corpus citation |
|---|---|
| No sqlite3 API anywhere | binary grep over og-codebase/ (this survey, zero hits); raw_signs.json:1291 `"sqlite"` = carving sign only |
| SQLite as carving target | re-workspace/artifacts/SearchDLL/rawsearchdll--analyser-registry-census.md:67,129 |
| .rsf container/records/compression | re-workspace/artifacts/SaveScan/rsf-format--scan-session.md §2–§3 (lines 25–107) |
| Record 1–3 schemas, writer | same artifact §5 (lines 133–240), DRWUI_decompiled.c 440936–441210 |
| Record-4 tree grammar, node classes | same artifact §5.4 (lines 241–300); rsf-record4--tree-node-grammar.md §1–§5 |
| IFileProperties type codes / dataruns | rsf-record4--tree-node-grammar.md §3–§4 (type table; NTFS datarun nibble grammar, line 992855) |
| Naming/folder/sanitization | rsf-format--scan-session.md §5.5 (lines 443–452) |
| Session persistence narrative | architecture/04-recovery-workflow.md §8 (lines 156–165) |
| Filter/sort/check threads | architecture/04-recovery-workflow.md §7 (lines 103–110) |
| Browse-while-scanning (live) | re-workspace/artifacts/UIUX/dynamic-ground-truth--scan-phase-captured.md:57,105 |
| DRWCfg.bin AES config cache | rsf-format--scan-session.md §6 (lines 453–461) |
| .rsf fully reversed, corrections (NOT CryptoAPI) | worklog.md:122,128,155; rsf artifact §1 |

## 8. Alignment outcomes (wiring session T6–T8, 2026-12-02)

Implemented per Decision B1 (WIRING-PLAN) — corpus-cited, tested in
`crates/diskwizard-ipc/tests/bridge.rs`:

1. **Naming (T6)** — `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf` with the
   volume label sanitized per FUN_140286930 (`/ * : ? " < > |` → `_`), the
   label itself now the REAL record-3 `$VOLUME_NAME` (new
   `NtfsVolume::volume_label()`, core). Divergence: the stamp clock is UTC
   (the crate's chrono-free civil clock), the reference uses local
   SYSTEMTIME (PARITY-DELTAS D27).
2. **Record decomposition (T6)** — `.rsf` v2 adds `VolumeContext`: source
   path, partition offset/size, sector/cluster size, volume serial, and the
   512-byte boot-sector snapshot = the reference's records 2+3 semantics
   (§2.2); nodes+paths remain the record-4 tree (extents included — FileNode
   carries runs). v1 files load unchanged (serde default context).
3. **Volume re-attach on load (T6, G4 fix)** — `load_session` re-opens the
   source volume **by identity** (boot serial match across the enumerated
   volumes) so preview/recovery work after resume — the reference's
   resume-without-rescan semantics (workflow §7 step 5). A serial mismatch
   attaches nothing (typed refusal at use time), never a wrong-volume read.
   v1 files carry no identity → documented non-attach.
4. **Lifecycle (T7)** — per-session files accumulating side-by-side ✓;
   `list_sessions` enumerates `*.rsf` sorted by savedAt (superset of the
   reference's `auto_*` glob — user-saved files list too) ✓; auto-save on
   completion AND on cancel ✓ (matches the observed auto-save samples);
   `get_session_meta` now resolves bare names like `load_session` (was
   inconsistent).
5. **Crash tolerance (T7)** — reference documents corrupt-chunk → raw
   fallback (§3.2). UNRESOLVED-PRESERVED: the corpus chunked-zlib container
   is a proprietary byte format; DiskWizard's `.rsf` is JSON — semantic
   alignment only, byte-format mimicry out of scope (Decision B1.3). A
   mid-save interruption leaves a partial JSON file which fails
   `session-corrupt` loudly at load — honest, never a partial fake load.
6. **Mid-scan checkpoint (T7)** — the reference documents NO transactional
   checkpoint machinery (§3); ours matches (none). "Resume" = load a
   completed/partial auto-saved tree, as in the reference.
7. **Query behavior (T8)** — in-memory filtering over the live tree IS the
   reference model (§4: CSetClassify/Check/Filter/Sort/SelNode threads over
   the tree, no SQL) — `query_results`/`count_results`/trees serve from the
   in-memory job state with the FilterFolder junk lists and
   PriorityDisplayType ordering ported (both pinned by the
   `junk_filter_and_priority_ordering` bridge test). DiskWizard's paging
   (200-row pages, count-only) is a beyond-reference improvement, labeled as
   such per §6.7 — never presented as a reference match.
