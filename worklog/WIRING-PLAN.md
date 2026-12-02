# WIRING-PLAN — Gate Document (Phase 0, sheet G)

Session: wiring-stable-release (2026-12-02). Status: **PLAN — nothing implemented yet.**
This document gates all code changes (Phase 2+). Inputs: the six Phase 0 sheets at this commit.

- Baselines: pre-session `60d0424`; Phase 0 sheets pushed at `21dde19`.
- Sheets: PRODUCT-STATE (371 L) · MOCK-INVENTORY (78 entries) · CORE-SURFACE (242 L) ·
  UI-EXPECTATIONS (626 L) · REF-DATABASE (110 L) · DOC-INVENTORY (160 L).

## Decision B1 — local database (Phase 3 resolution, corpus-cited)

REF-DATABASE.md (corpus-verified, binary grep across og-codebase): **the reference does NOT
use SQLite** — zero `sqlite3_*`/`CREATE TABLE` hits in ~90 binaries. The reference "database"
is the proprietary `.rsf` Recovery State File: record-decomposition (record 1 session state,
record 2 volume identity + stats, record 3 partition context + boot-sector snapshot, record 4
found-file tree with per-node NTFS datarun extents), GUID record ids, 4 KB-chunked zlib stream
with adaptive stored/deflate fallback, corrupt-chunk→raw-memcpy crash tolerance, per-session
lifecycle, `auto_<volume>_<MM_DD_HH_MM_SS>.rsf` auto-naming in a SaveScan folder, in-memory
worker-thread filtering (no SQL).

Therefore, per the prompt's own rule ("Where the corpus is silent, preserve the current
working design and document the gap"; "No fabrication"):

1. **Do NOT introduce SQLite.** Adding it would be a beyond-reference improvement, not an
   alignment; it would fabricate a "reference match" the corpus does not document.
2. **Align the current JSON `.rsf` to the reference where documented** (T6):
   - naming: `auto_<volume>_<MM_DD_HH_MM_SS>.rsf` convention (current: check state.rs save
     path/naming and align);
   - record separation semantics: keep the JSON structure but ensure it carries the four
     reference record classes semantically — session state/flags, volume identity + stats,
     partition context (incl. boot-sector snapshot if held), result tree with extents;
   - per-session lifecycle + glob enumeration on load (current sessions dir behavior).
3. **Corruption tolerance (T7)**: reference documents corrupt-chunk → raw fallback. JSON has
   no chunking; record as UNRESOLVED-preserved (corpus documents a proprietary chunked
   format; byte-format mimicry is out of scope — semantic alignment only).
4. Anything not listed above → preserve current working design, gap recorded in REF-DATABASE.md
   as "corpus does not document".

## Worklist (from MOCK-INVENTORY.md, 78 entries; UI-EXPECTATIONS §6; CORE-SURFACE §9)

Resolutions: 44 REPLACE-REAL · 11 DISABLE-TRUTHFUL · 5 REMOVE-ENTIRELY · 18 MOVE-TO-TEST-SCOPE.

### Batch order (T9–T14, one surface per batch, test + evidence + push each)

- **T9 Device list + Home**: default connector decision (mock default → real `tauri` default,
  mock demoted to dev/test only); hardcoded fixture volume ids (`vol-sys`, `vol-recycle-bin`,
  `vol-desktop`, `vol-data`, `dev-sd`) → real enumeration; home choose-folder invented
  subfolders (`Users\Documents`, `Projects`) → real path listing or truthful empty; sector
  counts `/512` → use real `sectorSize`.
- **T10 Scan flow**: start→progress→results chain already real via `run_scan` +
  `Channel<ScanProgressEvent>`; fix locally-computed elapsed ticker/ETA if core provides them
  (it does: ETA/throughput in progress events); `beforeunload` mid-scan guard decision;
  scan stop-confirm already real.
- **T11 Results + filters + tree**: server-side filter contract already implemented
  (`query_results` nested `{filter,sort,page}`); fix SmartSelect confidence ranking
  (loaded-pages-only), selected-bytes sum, completed-totals-from-last-page (must come from
  core count query); `PreviewWire` image/pdf/av/office → truthful "preview not available"
  (real engine: hex/text only, 256 KB) — DISABLE-TRUTHFUL, not the mock's fake previews.
- **T12 Recovery**: wire `neededBytes` to core-provided bytes (replace avg-size estimate);
  real per-item states; recovery unsubscribe no-op leak fix; `RecoveryProgressEvent`
  fields `currentFile`/`eta`/`verifying` always None — either fill from core or mark
  truthfully unavailable.
- **T13 Health/SMART + Repair**: SMART real on Windows (per-field provenance); mock's faked
  `'wmi'` provenance dies with mock; repair page: remove instant `status:'repaired'`
  Repair-All fake + canned `umar0` samples → core `dryRunRepair` findings + truthful
  "apply not implemented" (apply_repair returns typed not-implemented — show it honestly);
  lost-partition page canned 3-disk "Scan Completed" → real scan or truthful surface.
- **T14 Sessions + settings**: session save/load/resume real (`.rsf`); mock auto-save parity
  decision; settings persistence honored; rename Settings "Standard recovery engine"
  euphemism → truthful connector name.

### Mock removal mechanics (all batches)

`VITE_CONNECTOR !== 'tauri'` selects MockConnector (connector/index.ts:17-31). Plan: real
connector becomes the default; MockConnector remains ONLY behind explicit dev/test flag
(`VITE_CONNECTOR=mock`) labeled as simulator, excluded from production builds
(bundle-check), never the silent default. Mock's 1,700-line parallel product then lives
only in test scope.

### Defects to fix at root (T15, from wiring sheets)

1. Node-id conventions diverge (`f{idx}` vs `mft-{record}`/`cat:{label}`) → integration
   contract test pinning the real format.
2. Recovery cancel not honored inside `read_data` loop (CORE-SURFACE §4) → cancel hook.
3. `Error::Cancelled` dead variant → construct on real cancel paths.
4. `get_recovery_state` missing `options` (connector substitutes default) → DTO alignment.
5. `pick_directory` → None (rfd/webkit2gtk conflict) → native dialog or truthful disabled.
6. No `beforeunload`/window-close guard mid-scan → decide + implement.
7. `RecordingScanSink/RecoverySink` `lock().unwrap()` in shipped rlib → move to test scope.
8. Dev-panel omits `failing-disk` scenario → parity.
9. Hardcoded aria/i18n bypass strings (home-page.tsx:208 etc.).
10. `Device.serial` always "" → real serial or truthful absence.

### Docs (T4/T16/T19, from DOC-INVENTORY.md)

CREATE-MISSING 10: ARCHITECTURE.md, BUILD.md, TESTING.md, RELEASE.md, SECURITY.md, SCOPE.md,
docs/CAPABILITY-MATRIX.md, docs/IPC-CONTRACT.md (39 commands + 2 channels, error map,
cancellation), docs/OPEN-ITEMS.md, docs/audits/. UPDATE 5: README (line 14 SQLite claim →
`.rsf` JSON), CORE-STATE, DB-SURVEY (mark Part 1 historical), UI-SURFACE, ROADMAP.
MARK-HISTORICAL ~17 → docs/audits/ with headers. DELETE 4 placeholders/duplicates.

### Verification discipline (every batch)

Rust: cargo test (153 core + 802/165/774 integration). UI: vitest (~141), playwright (10,
mock-scope), typecheck, lint, arch-lint, knip, jscpd, bundle-check. CI: 10 workflows incl.
e2e with `VITE_CONNECTOR=tauri`. Each removal: regression test proving the real path handles
the case. Honest stubs stay typed-and-documented, never silent. Sandbox limits (no Windows
desktop, no real disks): Linux-runnable suites here; Windows-only surfaces validated via CI
workflows; anything unexercisable → docs/OPEN-ITEMS.md with precise scope, never faked.

### Gate status

Phase 0 sheets produced and pushed (validation gate 1) ✔. Everything else = pending work
in the order above. Stable release (Phase 6) ships only when gates 2–12 pass.
