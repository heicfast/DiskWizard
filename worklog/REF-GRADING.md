# REF-GRADING — The exact recovery-chance / grading model (DRW per-file "Recovery Chances")

> Extraction agent F, Phase-0 read. Sources cited as `corpus-path (FUNCTION_NAME)` /
> `corpus-path (FUNCTION_NAME @ decompile-line)` — DRWUI decompile citations use
> FUNCTION address + line number in `DRWUI_decompiled.c` (the doc convention "605660+"
> = decompile line numbers). Cross-checked against CORRECTIONS.md (9 errata; none
> contradict the grading model except #7 and #9, both folded in below).
> Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content; the re-upload de-brands file names — EUUserData now ships as DWUserData, content identical); 11/12 corpus citations resolve (10 by cited path + 1 via that rename; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

## 1. The grade scale and storage (VERIFIED IN CODE)

- Grade is a **3-bit enum stored in the high 3 bits of node byte +0x73**
  (CFileSystemNode; low 5 bits of the byte are other flags, preserved).
  - getter: `DRWUI_decompiled.c (FUN_140089670 @ :134207)` → `return *(byte*)(node+0x73) >> 5`
  - setter: `DRWUI_decompiled.c (FUN_140089630 @ :134188)` — grade only moves UP
    (`(bVar1>>5) < newGrade` → replace); **grade 0 never overwrites an existing grade 2**
    (`if (param_2==0) { if ((bVar1 & 0xe0) != 0x40) clear }` — 0x40 >> 5 = 2).
- **Observed grade values: 0, 1, 2 only.** UI mapping (VERIFIED IN CODE,
  `DRWUI_decompiled.c (grade→label site @ :1162490-:1162545)`):
  - `0 → tr("Low")`, QSS dynamic property `state = "low"`
  - `1 → tr("Average")`, QSS property `state = "ave"`
  - `2 → tr("High")`, QSS property `state = "high"` + one-shot telemetry (FUN_14012a4b0)
  - before grading completes → `tr("Waiting...")`, QSS property `state = "Waiting"`
  - The same site shows the label is only set when `FUN_1401b92b0(mode) ∈ {4,5,7,8}` or
    a `+0xe8` flag (i.e. in results/preview contexts), else the two labels are hidden.
- **No 0-100% per-file score exists.** A 3-band ordinal scale (Low/Average/High;
  the doc's "0 = poor/none, 2 = high" reading is confirmed; 1 = Average is the UI
  middle band, doc-only for its numeric identity). NOT a percentage.
- Separate scales that are NOT the per-file grade (do not conflate):
  - Partition/disk-health JSON `"Recoverability": "Good"/"Bad"` — `DRWUI_decompiled.c (@ :544400-:544440)`, disk-health report only.
  - MOC report `"Recoverability"` = % string + `"frag_rate"` — `DRWUI_decompiled.c (@ :372437-:372455)` (partition-level statistics, from FUN_14036e820/850).

## 2. The grading engine — CRecoverability (per-file)

Entry/lifecycle (artifacts/DRWUI-subsystems--assistant-grading-preview.md §2, VERIFIED):
- `FUN_14038a1d0 (@ :605344+)` sets `+0x160=0`, spawns TWO `_LaunchPad` std::threads:
  body 1 = `FUN_14038b0e0 (@ :605790+)`, body 2 = `&LAB_14038b590`; logs
  `"Recoverability analyze begin."` to `RecoveryAssistant.log` (`@ :605664`).
  Stop/reset = `FUN_14038a330` (sets `+0x160=1` stop flag) and `FUN_14038a060`
  (destructor, zeroes the global counters).

Per-node core, `DRWUI_decompiled.c (FUN_14038ac90 @ :605686, size 1097)`:

```
if node==0 or FUN_1401d0030(node)!=0 or FUN_140088fd0(node)!=0: return   # guards
if FUN_140089170(node) < 1:  grade = 0            # size<1 → Low  [CODE]
else if FUN_140088f00(node)==0xC and grade(node)!=2: grade = 2   # type 0xC (ZFS) → High
else:
    t = FUN_140088770(node)
    if t NOT in {3,10,0xB}:                        # generic FS path [CODE]
        FUN_1403895c0(tmp,node); FUN_140389400(tmp)          # build path/extent info
        if volume-compare (FUN_1401bebe0) == 0:              # node on scanned volume
            dev = FUN_140088570(node)
            off  = dev->vt[+0x30]()
            kind = dev->vt[+0xa0]()
            if kind ∈ {1,4}: off = off − 2                   # device-kind offset [CODE]
            if FUN_1401bb580(node,&start,&count,&extra):     # extent/run info
                pos = start + extra + off*count
                pair-map ops (FUN_140384110/42d0/4a90 @ :606028+) → parent lookup
                if parent exists and same type: grade(parent) = 2   # propagation
            else / after: FUN_14038c470(node, param,0,0)     # deep check (see below)
    # if t ∈ {3,10,0xB} (NTFS/ReFS/Btrfs): handled in thread body FUN_14038b0e0 / FUN_14038ba60, not here
```

Deep pass (thread body), `DRWUI_decompiled.c (FUN_14038b0e0 @ :605790+` and
`FUN_14038ba60 @ :605940+`):
- Walks nodes; only when stop-flag `+0x160==0` and (type==3 gate for the first branch).
- `dev->vt[+0xa0]()` (device kind) **== 3** → probe `vt[+0xb0]()` returns `v`;
  **if −1 < v < 9 → grade = 2** (`FUN_140089630(node,2)`, counter DAT_141be5818++).
- Else if `vt[+0xb8]()!=0` OR `vt[+0x100]()==0xa8` → grade 0, skip.
- Else `vt[+0xe8]()` (fs-specific probe): if true → `size = FUN_140089170(node)`;
  **size < 0x400 (1024) → grade 2, else grade 0** (`@ :605920-:605925`).
- Else kind ∈ {1,4} → offset −2, extent math `pos = start + extra + off*count`,
  hands to `FUN_14038ba60` (pair-map deep grader):
  - type==3 (NTFS): insert into map `+0x20` (DAT_141be5840++ = "total"), then
    parent-of-same-type check; **grade(node)=2 when the parent/type check passes**
    (`FUN_140089630(res10,2)` when `FUN_140089670()!=2`), pairs recorded at `+0x168`.
  - counters DAT_141be5828/38 distinguish check-fail variants (statistics only).
- `FUN_14038c470` (referenced `@ :331299`) is the on-demand deep check used by the
  browsing path: `FUN_1401d7110 (@ :340862-:340878)` = per-selection re-grade — re-runs
  `FUN_14038ac90` only when current grade is neither 0 nor 2; `FUN_140089670` result
  is returned to the UI.

Add-node quick pass, `DRWUI_decompiled.c (FUN_14038a470 @ :605430+)`:
- size==0 → grade 0; type 0xC → grade 2 (+counters 30/28); device kind 0xB or 10
  (0xa) → grade 2; otherwise device/extent compare → deep check or "total" counter
  (DAT_141be5820). Counter pairs: DAT_141be5818/28/38 = graded-good variants,
  DAT_141be5820/30/40 = totals.

Telemetry aggregation, `DRWUI_decompiled.c (FUN_1401d6ff0 @ :340824+)`:
```
(m,t) = FUN_14036e900(singleton)                  # quick-scan-side counts
log "Quick scan matched=%d, total=%d"             # @ :340833
if t < m: m = t
m += DAT_141be5838 + DAT_141be5828 + DAT_141be5818  # graded-good
t += DAT_141be5820 + DAT_141be5830 + DAT_141be5840  # totals
if t < 100 and !flag(+0x10): m = 0                # THRESHOLD: <100 graded files → report 0 matched
```
Logged as `"Recovery ability matched=%d, total=%d"` (`@ :338933` and `@ :374469`).
**The runtime string "Recoverability finish match.." is NOT in DRWUI_decompiled.c**
(grepped; only "Recovery ability matched…"/"Quick scan matched…" exist) — UNRESOLVED
which binary emits it (engine side or built via a different format site); the raw
logs show it fires after the matched lines on completion and on Go-to-Recover.

## 3. The display contract (UI ground truth)

- Result-list columns: `Name / [Preview] / Size / Date Modified / Path / Status / Recovery Chances`
  (raw-evidence/ui-interaction-results-interactions/shot_26 + artifacts/UIUX/30-interaction-driver-ground-truth.md §9.1).
- **Preview pane (right pane, double-click on row)**: thumbnail + metadata block with
  `Status: "Existing"` and **`Recovery Chances: "High"` rendered with a circular gauge**
  (UIUX/30-interaction-driver-ground-truth.md §9.1, shot_26; UIUX/35-redesign-reference-atlas.md :264).
- Label construction in code: preview metadata block = `tr("Size")`, `tr("Date Modified")`,
  `tr("Path")`, `tr("Recovery Chances")`, `tr("High")`, `tr("Status")`
  (`DRWUI_decompiled.c @ :1161349-:1161380`); grade→label + QSS `state` property
  ("low"/"ave"/"high") at `@ :1162490-:1162545`.
- PreviewFailedWnd (damaged file): `tr("Recovery Chances")` label with QSS object name
  `PreviewFailedRecoverChances` + texts `PreviewFailedExtraText` /
  `PreviewFailedExtra1Text` + `tr("High")` (`DRWUI_decompiled.c @ :1478460-:1478590`);
  copy: "But this file is likely recoverable based on its structure." with a
  "Recovery Chances: High"-style rating (artifacts/UIUX/10-preview-subsystem.md §4 —
  doc quote of the runtime copy).
- `RecoveryChancesTipsWidget` / `recoverLayerTipWnd` family = the "Recovery chances"
  coaching layer on list rows (artifacts/UIUX/03-window-class-map.md :110 — class-map
  only; copy UNRESOLVED).
- Scan-complete celebration modal (standalone 540×380 window): light-blue banner
  **"Great news: Your files are highly recoverable"** — raw-evidence VLM decode,
  UIUX/30-interaction-driver-ground-truth.md §1; tr-string in code
  `DRWUI_decompiled.c (@ :1601603)` "Great news: Your files are highly recoverable";
  related funnel strings "Your files are highly recoverable - unlock full recovery now."
  (`@ :1072691`) and "Good news - some files are recoverable, you can try recovery or
  scan deeper." (post-quick-scan, UIUX/02-string-inventory.md :37; decompile site
  `@ :1287116` "Great news - many files are highly recoverable, start recovery now.").
  The doc's mapping "grade 2 ↔ 'highly recoverable' verdict" is doc-flagged INFERRED
  (DRWUI-subsystems--assistant-grading-preview.md §6): adjacent strings + runtime
  observation, not a direct code link.
- No per-grade color hex values are documented anywhere in the corpus (UNRESOLVED —
  QSS `state` property selectors exist per UIUX/21-qss-property-census.md but no
  grade-color table was extracted).

## 4. Per-source-state grading differences

- **Quick vs advanced scan**: grading runs at scan completion AND re-fires on
  "Go to Recover" and during row selection/browsing (raw logs; UIUX/30 §5 table,
  §9.3). Quick-scan-side counts come from FUN_14036e900; the advanced-side from the
  DAT_141be58xx counters. Same 3-band scale; no separate quick-scan grade semantics
  documented beyond the counter split (any finer split UNRESOLVED).
- **Deleted-but-overwritten vs intact (engine side, NTFS)**: artifacts/SearchDLL/
  ntfs-engine-algorithms-v2--deleted-viability.md §1 (FUN_18001acc0, NTFSSearchDLL):
  deleted-record viability walk applies only to non-folder files with data runs;
  **per CORRECTIONS.md #7 the gate is strict `0x3ff < size`** (doc text `size >= 0x3FF`
  is superseded — files of exactly 1023 bytes take the fast-path, no bitmap check);
  walks every data-run cluster against the $Bitmap pair (+0x40/+0x48 bitmaps,
  FUN_18002c2e0 bit test); **all clusters re-allocated (intact==total) → record
  destroyed (not listed); partially-overwritten → still listed** (accept/destroy
  asymmetry; "file possibly damaged but listed" UX; grading of actual content then
  falls to the RAW analyser + preview validation, doc §1 reading).
- **Resident vs non-resident deleted files**: no explicit resident/non-resident
  grading branch exists in the corpus. The <1 KiB / <0x400 fast paths (engine
  viability gate; DRWUI `size < 0x400 → grade 2` in FUN_14038b0e0) fast-path small
  files (often resident) with no bitmap/extent check — that is the only
  size-consistency signal feeding the grade. Anything finer: UNRESOLVED.
- **Parent folder gone**: FUN_14038ac90 / FUN_14038ba60 propagate grade 2 to the
  SAME-TYPE parent (`*(parent+8)` chain via FUN_1403840f0); conversely the engine
  "File Path Lost" feed exists for orphaned deleted files (v2 doc §1). No distinct
  "orphaned" grade band is documented — UNRESOLVED beyond the parent-propagation code.

## 5. The assistant subsystem interaction

- **RecoveryAssistant** (post-scan statistics analyzer, `DRWUI_decompiled.c @ :330800-:330960`,
  logs "RecoveryAssistant analyze begin./finish." to RecoveryAssistant.log): partitions
  found nodes by type-ID (FUN_14008b040): IDs 0x24-0x37 one bucket, type 7 kept aside,
  others second bucket; processes them in passes (pass marker 0/1/2) via FUN_1401caf80
  with cancel checks; computes/log TotalFileCount, rawCount,
  lostPartitionExistFileCount, lostPartitionDeleteFileCount, QuickScanExist/
  DeleteFileCount, DeepScanFileCount, QuickScanDeleteExtend, per-category counts
  (Graphics=5, Document=6, Archive=7, Video=8, Audio=9, Other=0xB — same ID space as
  IFileProperties +0x60), elapsed via GetTickCount64 → +0x38.
- **CRecoverability** runs as a SECOND background thread of the same start function
  (`@ :605664-:605680`): the two subsystems are independent halves of one
  post-scan analysis pipeline. CCheckNodeThread (ctor FUN_140ad1100,
  `QThread::start(t,7)` = TimeCriticalPriority, sigFinished→onCheckFinished) is the
  results-phase re-grading pass (UIUX/31-filterbar-family-decode.md :105).
- **Does grading change after preview/repair?** The preview pane re-runs the grader
  per selection (FUN_1401d7110) with the grade-0/2 short-circuit (an existing High is
  not recomputed; grade 1 triggers re-analysis). PreviewFailedWnd independently
  displays a High-style rating for header-damaged files (UIUX/10-preview-subsystem.md
  §4). No corpus evidence of grades being re-written BY the preview/repair outcome
  itself (beyond the re-run on selection) — UNRESOLVED if repair mutates the stored grade.

## 6. Carving/signature confidence → user-visible grade

- raw_signs.json carries per-signature `confidence` floats (e.g. ifo `0,44564456,0.96`);
  "Header+tail+size-gate confidence combination ranks overlapping candidates"
  (artifacts/SearchDLL/rawsearch-carving--deep-dive.md §3, :54-:68). This confidence
  **selects/ranks carved candidates**; the corpus does NOT document any numeric
  merge of a carving confidence into the 3-band per-file grade. UNRESOLVED — no
  numeric bridge confidence→grade is documented.
- Per CORRECTIONS.md #9: `GetRawUserInfoMap` is the per-scan carve-STATISTICS map
  (insert-or-increment from ~70 analyser detection paths, FUN_18000ed00 :11376-11525;
  cleared at searcher init FUN_18000beb0 :9044-9051; read one-way post-scan by
  DRWUI's "Trigger_Raw"/"FileSystem" report builder :227538-:227625) — scan OUTPUT for
  reports, never scan input. EUUserData signature checks serve the CHK repair chain
  (CHKRepairFileSign), not the RAW engine, and not the grade.
- The engine-side viability + preview validation ("the RAW analyser and preview
  validation then grade actual content", ntfs-engine-algorithms-v2--deleted-viability.md
  §1) is doc-only for how content validation maps onto grade bands.

## 7. SaveScan/session persistence

- The grade lives in CFileSystemNode byte +0x73 (high 3 bits); .rsf session
  serialization carries `+0x72/+0x73/+0x74 flag bytes` on the wire
  (artifacts/SaveScan/rsf-format--scan-session.md :264, CFileSystemNode layout
  from ctor FUN_140089840 @134381) — i.e. **the grade byte is part of the persisted
  node state and survives session export/import** (record-4 tree-node grammar;
  remap note: +0x71 is an enum remapped 2↔5 on the wire — a different field, the
  grade at +0x73 is not documented as remapped). Explicit statement that +0x73's
  high bits round-trip through import: UNRESOLVED (byte-level persistence is
  documented; bit-field-level confirmation is not).
- Auto-save on scan completion: `auto_<Volume>_<MM_DD_HH_MM_SS>.rsf`
  (UIUX/30-interaction-driver-ground-truth.md §5; runtime log SaveResultPath).

## 8. Unresolved / not documented

1. The emitting site of the runtime string "Recoverability finish match.." (not in
   DRWUI_decompiled.c).
2. Exact QSS color hex values per grade state ("low"/"ave"/"high").
3. Copy of the `RecoveryChancesTipsWidget` coaching layer (class map only).
4. Numeric confidence→grade bridge from raw_signs.json / carving (none documented).
5. Whether repair flows write back a new grade (no evidence; preview only re-runs).
6. Exact semantics of the guard predicates FUN_1401d0030 / FUN_140088fd0 /
   FUN_1401c5d80 / FUN_1401c5da0 (is-folder / is-system / is-hidden class of checks —
   inferred, not decoded).
7. Middle band ("Average", grade 1) numeric identity — inferred from the 3-value UI
   mapping site (label chosen when `FUN_1401d7110` returns 1); the artifacts
   describe only grades 0 and 2.
