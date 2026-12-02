> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/CORE-SUPPORT-PLAN.md`.
> Core-support session gate plan — EXECUTED; superseded by the wiring session's worklog/WIRING-PLAN.md.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# DiskWizard — Core Support Plan (gate document)

Session "Core support for the full UI feature set" (worklog.md Task ID 7). Consolidates the six Phase-0 sheets produced by parallel read agents A–F on the tree at b2428d1 (post-845139c): UI-SURFACE.md (supersedes the session-5 sheet), CORE-STATE.md, STREAMING-MODEL.md, DB-SURVEY.md, TREE-REFERENCE.md, FILTER-MODEL.md. The cross-reference below is agent G's mandate, consolidated by the main agent from those sheets; every gap cites its sheet, and the sheets cite file:line. **Nothing in the product tree changes before this plan is committed and pushed.** Implementation phases (session T4–T20) execute against this document in order.

## 0. Decisions

- **D1 — Database: SQLite via rusqlite 0.43.0 (bundled), already pinned.** Paged filtered+sorted pushdown, count-only, totals, partial/generated-column indexes, EXPLAIN QUERY PLAN verification are native SQL; WAL gives single-writer/many-readers exactly matching scan-writes/UI-reads; `user_version` migrations. Runner-up redb (rejected: hand-maintained secondary-index tables for the 5-sort × 8-filter matrix); sled rejected (no release in 2+ years, beta, own README defers to SQLite). [DB-SURVEY.md]
- **D2 — Streaming: batched node delivery over `tauri::ipc::Channel`.** New contract op `onScanNodes` + `ScanNodeBatch {scanId, firstIndex, nodes, done}`; batches of **250 nodes / 200 ms** (whichever first, 512 KiB hard split cap); progress events coalesced cap-1 replace-on-write (snapshot semantics make drops lossless) + bypass on status/stage change; **node batch flushed before any other event**. [STREAMING-MODEL.md]
- **D3 — Tree: the 13-rule set R1–R13** (root=record 5 low-48 parent ref; namespace order Win32+DOS > Win32 > POSIX > DOS — the current rank differs and is fixed; parent-seq match or +1-if-deleted-parent; deleted dirs always kept with per-node flags never inherited; orphan pool with mid-scan re-attach; single synthetic root "Orphaned Files" with reason tags and id-suffixed collisions, never dropped; cycle break at the smallest record number on the cycle, whole cycle flagged; one merged tree where deleted/live is a query filter; lazy path materialization; incremental mid-scan linking with nullable parent_id back-fill; dedup in-use > highest seq > first-seen). [TREE-REFERENCE.md]
- **D4 — Store is the single source of truth.** `query_results`/counts/trees/totals are served from SQL with EXPLAIN-QUERY-PLAN-verified indexed plans; the in-memory `Vec`s on `ScanJobHandle` (`state.rs:589-592`) shrink to a job-state shell. No UI-local recalculation; no client-side filtering over the whole tree. [CORE-STATE.md §5, FILTER-MODEL.md]

## 1. Workstream W1 — Local results database (session Phase 1)

Scope: replace the dead-code SessionStore (`session/mod.rs`, JSON blobs, unused by the product) and the whole-file pretty-JSON `.rsf` snapshots (`state.rs:409-574`) with a real schema store — sessions, nodes (record number, nullable parent id, raw name bytes, path hash, size, timestamps, attributes, deleted flag, confidence grade, category, extension), extents (lcn, length, viability), errors (sector range, class, timestamp), filters (saved definitions), scan_progress (stage, bytes/sectors processed, files found, updated). WAL + tuned pragmas benchmarked (journal_mode, synchronous=NORMAL, cache_size, mmap_size, page_size) with a write-throughput + query-latency benchmark in `worklog/DATABASE.md`; crash resilience tested by kill-mid-scan → resume-from-checkpoint; corrupt DB → clear error or last-valid checkpoint, never silent partial state. Single writer via bounded channel; readers via pool. Session lifecycle: create on scan start, finalize on complete, resumable across app restarts, loadable by id (loaded sessions must be able to preview/recover — today `load_session` never restores `job.volume`, `state.rs:473-495`); delete cleans rows and frees the file. Keep `.rsf` import for old files; DB becomes the session format of record.

## 2. Workstream W2 — Real-time result streaming (session Phase 2)

Today nodes never reach the UI (the engine collects them into unbounded RAM, `state.rs:808-824`; the UI re-polls `queryResults` at ≤10 progress buckets). Build: node emission into a bounded channel from the scan walk → single DB writer batching at the throughput/latency-first-result bound → per-subscriber batching per D2 with per-queue backpressure (node buffer full → block-the-walk flush, never drop nodes; progress → replace; recovery → coalesce 150–200 ms). Priority ordering within batches (graphics > video > document > archive > email, then confidence grade, then size desc) because the store keeps MFT-arrival order (positional ids). Cancellation: stream stops cleanly, partial results committed, tree built on the partial node set (today cancelled scans auto-save without paths → empty path tree, `state.rs:856-859`). Fix the no-op recovery unsubscribe (`tauri-connector.ts:282`). All measurements (batch sizes, cadence, backpressure behavior) captured in `worklog/STREAMING.md`.

## 3. Workstream W3 — Calculations (session Phase 3)

- **bytesScanned is a pseudo-metric today** (records×1024, `state.rs:770,829`) and the HUD divides by 512 and labels it sectors (`scan-progress-page.tsx:120-121`) — replace with real bytes read / real MFT records, unit-labeled to match the UI formatter, from one source. [UI-SURFACE.md G-3]
- Progress: weighted and monotonic across real stage work (volume-analysis/quick-index/tree-build weights derived from actual work, not the 0.84→1.0 tree-build jump, `state.rs:861-882`); ETA from an observed-rate moving window with zero-division and not-yet-measurable guards; speed (bytes/s, files/s) from the same window at the progress cadence.
- Totals (files found, deleted/live, per category, per grade, recovered bytes) maintained incrementally by the DB — never recomputed per page as today (`results.rs:246-292` full clone + filter + sort per query).
- Kill every hardcoded/faked number: `childCount=Some(0)` (`results.rs:89`), recovery `failed_count/skipped_count=0` + `current_file` None (`results.rs:894-919`), `RecoveryReport.verified=true` discarding per-file verification (`results.rs:792`), `processed_total` excluding skipped items, `badSectorMap` always empty. [CORE-STATE.md §4]
- Errors: stop inflating corrupt/torn counts with metadata records that yield no node (`scan/mod.rs:145-158,185-189,254-258`); record error class + sector range in the errors table.
- Every formula documented with inputs/invariants/guards/tests in `worklog/CALCULATIONS.md`, tested against seeded ground truth.

## 4. Workstream W4 — Tree reconstruction (session Phase 4)

Implement R1–R13 (D3) on the DB: parent links with nullable parent_id + back-fill (incremental mid-scan linking — a partial scan yields a partial but correct tree), orphan pool re-attached as parents appear, unresolved orphans under the single synthetic root with reason tags and id-suffixed collision names, cycle break at the smallest record number with the whole cycle flagged (never loop, never panic), deleted parents keep live children browseable, lazy path materialization with a bounded hot-path cache. The path logic the UI browses is the same logic recovery uses to rebuild folder layout (today mid-scan recovery loses folder structure and orphans flatten to `Lost Files/<name>` siblings with no Cycle bucket, `state.rs:814,861-882`). Fixtures from testkit + new seeded cases: deleted-in-live, live-in-deleted, orphans, cycles, deep paths, CJK/Unicode names. Every rule with a test; documented in `worklog/TREE-RECONSTRUCTION.md`.

## 5. Workstream W5 — Filtering (session Phase 5)

Push the 14 filter surfaces down to SQL over indexed columns with EXPLAIN QUERY PLAN verification and latency measurement at 1M nodes (target < 200 ms): search (name+path substring — align the UI placeholder or the semantics), category/extension (email/bookmarks are never produced by the engine today — either emit or honestly disable the options, `classify/mod.rs:5-23` vs `results.rs:20-29`), date/size inclusive ranges, deleted/live toggle, 0 KB hide, tree-node scope, 5 sort keys with a **numeric** id tie-break (today lexicographic `mft-<n>`, `results.rs:234-236`), 200-row pagination, count-only mode, real date conversion (today fixed-length years/months, `results.rs:111-119`). Fix `pathScope` (accepted, ignored — the Select-Folder flow silently scans the whole volume, `state.rs:319`, UI-SURFACE G-4). Saved filters stored per session (preset shape, re-resolved on load — not baked bounds, `filter-store.ts:76-83`). Mid-scan filter change must work without rescan via stream + query consistency (path filters need paths mid-scan → depends on W4 incremental linking). Remove the client-side violations: "Select not-yet-recovered"/"Pick best copy" over loaded rows only, icon view's 120-row cap (`virtual-file-list.tsx:428`, `results-explorer.tsx:163-187,484-493`). Documented in `worklog/FILTERING.md`.

## 6. Workstream W6 — IPC + UI wiring (session Phase 6)

- `docs/IPC-CONTRACT.md`: all 37 commands + channels with shapes, threading contract, error model, backpressure.
- Wire every remaining UI-local fabrication to truthful core surfaces or disable honestly: lost-partition page's hardcoded `RESCUE_DISK_SPECS`, repair page's `SAMPLE_REPAIR_FILES` + local status flips, Home's Select-Folder subfolder rows, the UI-estimated "size to recover", the health score %, the C:\-is-overlap heuristic, `ConfidenceBadge`'s `'f'`-prefix tooltip gate (real ids are `mft-<record>` — G-8, `confidence-badge.tsx:49-52`, `results.rs:70`).
- Fix G-1 (destination dialog defaults `fileRepair: true` but the engine rejects the whole job `not-implemented` — the default real-backend recovery fails at start, `recovery-page.tsx:105-111` vs `results.rs:563-566`).
- Wire the zero-consumer ops (`sessions.getSessionMeta`, `system.openPath` — the "Open Location" item has no onClick) or remove them from the contract honestly.
- `validateDestination` overlap check (`sourceDeviceId` unused, `commands.rs:397`).

## 7. Order and gates

W1 → W2/W3 (parallel after W1) → W4 → W5 → W6, pushing per coherent unit (session T4–T20). Gates: DB (schema+WAL+crash+benchmarks), streaming (measured cadence/backpressure/ordering/cancellation), calculations (ground-truth tests), tree (fixture tests incl. recovery-layout match), filtering (indexed plans + <200 ms @1M + saved filters), IPC (contract doc + no mock), e2e on Windows via CI. Windows-only validation runs through the repo's windows-latest workflows (Linux sandbox limitation, recorded in worklog.md Task ID 7).

## 8. Honest-disable list (never faked)

`getHealth` (health-unavailable), thumbnails (null), image/pdf/av/office preview payloads (no decoders — typed errors), `applyRepair`/`undoRepairs` (not-implemented; dry-run only), `pickDirectory` (null until the dialog plugin conflict is resolved), raw tree mode (empty until deep scan exists). The UI shows the truthful state for each.

## 9. Out of scope (unchanged behavior)

Scan and recovery algorithms; deep scan; $ATTRIBUTE_LIST following; overlapped reader; other filesystems; BitLocker/licensing surfaces (contract has no home for them — decision needed, `docs/ROADMAP.md`); anything on the concurrent benchmarking session's plates (benchmarks, VHDX scenarios, reference-tool comparison) — coordinate via fetch+rebase, never force-push.
