# DiskWizard — Core Support for the Full UI Feature Set — Session Prompt

Saved verbatim from the session kickoff, token redacted. Read twice before starting each phase.

```
Senior systems engineer (25+ years), Rust production code, real-time systems, embedded databases, streaming pipelines, NTFS tree reconstruction, UI-core contract design.

Build out the DiskWizard core so that every feature the UI presents is genuinely supported by real engine behavior — no fake values, no hardcoded progress, no mocked data. Specifically: a real local database for sessions and results, real-time result streaming to the UI, accurate calculations (progress, ETA, throughput, totals), original disk tree reconstruction (deleted and live files with full hierarchy), and working filters pushed down to the engine query layer. Production grade, evidence-backed, no compromise.

Repos:
- Product: https://github.com/heicfast/DiskWizard
- GitHub token (env/git config only, never committed): ghp_…REDACTED…

Read the entire repository end to end with parallel agents before changing anything. Read the UI surface to know exactly what the UI expects. Every claim is a captured measurement or a source citation. No hallucination. No shortcuts.

Phase 0 — Parallel read, then plan

Agents (mandatory, before any change):

· A — UI surface inventory: every page, every panel, every interactive element, every displayed value, every filter control, every progress indicator, every state (initial, loading, streaming, paused, cancelled, complete, error). For each, record what it expects from the core: the exact data shape, the update frequency, the calculation source. → worklog/UI-SURFACE.md
· B — Core current state: every scan stage, every result emission path, every progress computation, every session write, every query surface the core exposes, every calculation currently done anywhere in the core. Identify every place a value is computed wrong, hardcoded, or missing. → worklog/CORE-STATE.md
· C — Real-time streaming model: how the Tauri IPC surface can deliver high-frequency events to the UI without jank or overload, current backpressure and batching behavior, throttling cadence, and what the UI expects to receive per update tick. → worklog/STREAMING-MODEL.md
· D — Embedded database survey: evaluate Rust embedded database options for the session/result store (SQLite via rusqlite for durability and tooling, redb for a pure-Rust key-value store, sled as an alternative) against: crash resilience, WAL semantics, paged queries, filter query performance at millions of rows, upgrade path, license, current maintenance. Pick the right one. → worklog/DB-SURVEY.md
· E — NTFS tree reconstruction reference: study the reference implementations (ntfs-recover, mft-rescue, Sleuth Kit fls, halim-recovery) for how they reconstruct the original directory tree from MFT records, handle orphaned files (parent record not found), handle cycles (self- or mutual-parents), handle deleted parents that still have live children, and merge live + deleted entries into the tree the user expects to browse. → worklog/TREE-REFERENCE.md
· F — Filter model: every filter the UI exposes (path, category, extension, size, date, confidence, deleted/live, ...). For each, the semantics, the query shape, and how the reference product applies it (during scan, after scan, or both). → worklog/FILTER-MODEL.md
· G — Cross-reference plan: every UI feature that has a core gap. Every calculation to fix or add. Every stream to build or repair. Every query surface to expose. → worklog/CORE-SUPPORT-PLAN.md

Consolidate → push → then implement. Nothing is changed before the plan is committed and pushed.

Phase 1 — Local database

The session/result store is the backbone. If it is wrong, the UI is wrong.

· Schema (SQLite recommended for durability and tooling unless survey shows otherwise):
  · sessions — id, device identity, filesystem, sector size, scan start/end times, scan mode, stage, status, total bytes, total sectors, files found count, deleted count, live count, error count.
  · nodes — id, session id, record number, parent id (nullable for orphan roots), name (raw bytes preserved for Unicode integrity), path hash (for fast path queries), size, timestamps, attributes, deleted flag, confidence grade, extent list reference, category, extension.
  · extents — node id, lcn, length, viability status.
  · errors — session id, sector range, error class, timestamp.
  · filters — saved filter definitions for the session UI.
  · scan_progress — session id, stage, bytes processed, sectors processed, files found, last update time.
· WAL mode, tuned pragmas: PRAGMA journal_mode=WAL, PRAGMA synchronous=NORMAL, PRAGMA cache_size, PRAGMA mmap_size, PRAGMA page_size. Values justified with a benchmark showing throughput and durability trade-offs.
· Paged, query-driven access: the UI never loads the whole tree. Every read is a paged query that returns a bounded window. Filters and sorts are pushed down to SQL, not applied in memory. Filter latency at millions of nodes measured and documented.
· Crash resilience: atomic writes at checkpoint boundaries, checkpoint frequency justified, resume from the last valid checkpoint after a crash. A corrupt database either recovers to a valid checkpoint or surfaces a clear, actionable error — never a silent partial state that misrepresents results.
· Concurrency: single writer, many readers. The scan pipeline writes through a bounded channel; the UI reads via a connection pool. No lock contention on the read path.
· Session lifecycle: create on scan start, finalize on scan complete, resumable across app restarts, loadable by session id. Delete cleans all rows and frees the file.

Deliverable: worklog/DATABASE.md — schema, pragmas, benchmarks, crash behavior. Push per unit.

Phase 2 — Real-time result streaming

· Emission: every parsed, classified, and graded node goes into a bounded channel between the scan workers and the DB writer. The DB writer batches writes at a bound that trades throughput against latency to first result.
· Delivery to the UI: Tauri Channel<T> per subscriber. Batches of nodes at a cadence that yields smooth UI updates without flooding — measured, tuned, and documented. Small nodes flood; batched nodes at a few hundred per second are smooth at any realistic tree size.
· Backpressure: the channel is bounded; when the UI is slow, the writer keeps up with the scan up to a bound, then the scan slows down. Never dropped nodes. Never unbounded memory growth.
· Ordering: results arrive in a documented order (priority-weighted: image/video/document/archive/email categories first, then confidence grade, then node size) so what the user sees first is what they care about most.
· Cancellation: stream stops cleanly, partial results committed, session marked cancelled with the last committed checkpoint.

Deliverable: worklog/STREAMING.md — emission model, batch sizes, cadence, backpressure, ordering, cancellation — with measurements. Push.

Phase 3 — Calculations (progress, ETA, speed, totals)

Every number the UI displays must be derived from real engine state, correctly.

· Total sectors: from device geometry queried at open (IOCTL_DISK_GET_DRIVE_GEOMETRY_EX). Persisted in the session. Never re-queried mid-scan.
· Total size: from geometry. Same source.
· Progress: weighted and monotonic across stages. Weight is derived from the actual work each stage does (for a quick-scan-only pass, 100% is MFT records processed; for a deep-scan pass, 100% is sectors read; for a two-stage scan, weights reflect the proportion of work each stage represents). Percentage is computed from real progress, never from a fixed formula that jumps.
· ETA: from the observed rate over a bounded window (not from the first few seconds), adjusted for remaining stage weights. Stabilized with a moving window, displayed with the UI's own smoothing. remaining = (total_work - completed_work) / rate. Guarded against division by zero and against a rate that is not yet measurable.
· Speed: bytes per second and files per second, from the same window, refreshed at the same cadence as the progress update. Unit-labeled consistently with the UI's formatter.
· Totals: files found, files recovered candidate, deleted vs live, per category, per confidence — all maintained incrementally by the DB as nodes are written, so a query returns the current total without scanning the tree.
· Consistency: the UI's displayed values always match the DB's actual values. No stale totals, no independent calculations on the UI side that disagree with the core. The core is the single source of truth for every number.

Deliverable: worklog/CALCULATIONS.md — every formula, its inputs, its invariants, its guards, its test. Push.

Phase 4 — Original disk tree reconstruction

The user must see the disk as it was — deleted folders included, deleted files inside their original parents — and be able to browse it.

· Primary reconstruction: walk every MFT record. For each, read its $FILE_NAME parent reference. Build a directed graph from child → parent. The MFT record for the root directory is record 5 (. on NTFS). Every chain that terminates at record 5 is a valid path.
· Orphan handling: a record whose parent is missing (record not found, damaged, or not yet parsed in the current batch) is held in an orphan pool and re-attached when its parent appears. If the parent is never found by the end of the scan, the orphan is placed under a clearly named synthetic root (/_Orphaned) so the user can still see and recover it — never dropped.
· Cycle handling: detect cycles (a record whose parent chain returns to itself, or two records that reference each other). Break the cycle at a documented deterministic point and place the affected subtree under the synthetic root. Never infinite-loop; never panic.
· Deleted parents with live children: the tree must represent this correctly — the folder is marked deleted, the children are not. The user can browse the folder and select the live children. This is not an edge case; it is one of the most common real-world scenarios.
· Live vs deleted marking: every node carries its deleted status. The reconstruction produces the full tree with both; the UI chooses what to display based on filters.
· Path materialization: compute the full path lazily on demand — reconstructing every path eagerly is memory-hostile at scale. Provide a path-building function that walks the parent chain on demand. Cache hot paths bounded.
· Consistency between storage and view: the tree the user browses is the same tree that recovery writes to disk. If the user reconstructs a deleted folder tree and recovers into it, the layout matches. Path reconstruction for the writer uses the same parent chain logic as the display.
· Performance: reconstruction is incremental — as MFT records are parsed, parents and children are linked; the tree is consistent at every point of the scan, not just at the end. A partial scan produces a partial but correct tree.

Deliverable: worklog/TREE-RECONSTRUCTION.md — algorithm, orphan rules, cycle rules, deleted-parent rules, incremental linking, path materialization. Every rule with a test. Push.

Phase 5 — Filtering

Every filter the UI exposes must be backed by a real query surface in the core.

· Filter model: path glob / prefix, category enum, extension set, size range, date range (created / modified / accessed), confidence grade set, deleted/live flag, and any filter the UI actually presents per worklog/FILTER-MODEL.md.
· Pushdown: every filter compiles to a SQL predicate over indexed columns. Verify with EXPLAIN QUERY PLAN that the query uses indexes. Filter latency on a 1M-node session measured and documented; target under 200 ms per query result set on a standard Windows runner.
· Composition: filters AND together. Sort keys compose. Pagination composes. Count-only mode available so the UI can show "N results match" without fetching rows.
· Real-time filter application: the current filter is applied to the stream as nodes arrive, so mid-scan filtering is consistent. Changing the filter mid-scan updates the stream without a full re-scan.
· Saved filters: stored per session in the DB and reloadable. The UI's filter chips, presets, and saved views all resolve to a filter definition the core supports.
· No UI-side filtering over the whole tree: the UI applies filters by asking the core. If a filter the UI offers is not supported by the core, that is a gap; either implement it in the core in this session or disable the UI surface truthfully.

Deliverable: worklog/FILTERING.md — filter model, SQL predicates, indexes, latency measurements, saved-filter schema. Push.

Phase 6 — Wire everything to the UI

· Every UI call site that displays a value, requests a page of results, applies a filter, requests a count, requests a total, or subscribes to progress is wired to a real core surface.
· The Tauri IPC layer exposes:
  · Commands for paginated queries, filter application, count, totals, session metadata, save/load session.
  · Channels for streaming nodes, progress, errors, and stage transitions.
  · Commands for cancel, pause, resume.
· Every command and channel is documented in docs/IPC-CONTRACT.md with its shape, its threading contract, its error model, and its backpressure behavior.
· No mock remains in the UI. Every value the user sees is from the real engine.

Rules

· No fake values. Every displayed number, every progress percentage, every ETA, every speed, every total, every tree node is derived from the real engine state. If the engine cannot yet provide it, the UI shows the truthful state (not yet available / not supported), never a fabricated value.
· Single source of truth. The core is the source of truth for every number, every tree, every filter. The UI does not recalculate independently, does not maintain its own totals, does not apply filters over a materialized tree.
· No memory hostility. Pagination is real. Filter pushdown is real. Path materialization is lazy. Buffer bounds are real. Memory is bounded at any scan size.
· No behavior change beyond support. This session adds the support the UI needs; it does not change the scanning or recovery behavior. Existing results stay identical.
· No regression. Every previously working surface still works.
· No hallucination. Every formula is documented with its inputs. Every performance claim is a measurement. Every reference for the tree reconstruction and filter model is cited.
· No shortcuts. No unwrap() on user input, no unsafe without documented invariants, no unbounded queue, no in-memory filter over a materialized tree.
· Preserve audit trail.
· Token in env/git config only.
· Push after every coherent unit. Never force-push. main green.

Validation gates

1. Local DB: schema created, WAL tuned, crash resilience tested (kill mid-scan, resume from checkpoint, partial results preserved), corrupt DB produces a clear error or recovers to the last valid checkpoint. Benchmarks for write throughput, query latency, filter latency documented.
2. Streaming: nodes arrive in the UI during scan, batched at measured cadence, backpressured correctly, ordered by priority, cancelled cleanly with partial results preserved.
3. Calculations: progress is weighted and monotonic, ETA is stabilized, speed is measured accurately, totals are maintained incrementally — every one tested against seeded scenarios with known ground truth. No jump to 75%, no reset to zero, no stale total.
4. Tree reconstruction: seeded fixtures cover deleted files in live parents, live files in deleted parents, orphans with no parent, cycles, deep paths, and CJK/Unicode names. The reconstructed tree matches the expected tree in every case. Path reconstruction matches the recovery writer's layout.
5. Filtering: every filter the UI exposes compiles to a real SQL predicate with an indexed plan; latency under 200 ms on a 1M-node session; count-only works; saved filters persist and reload; mid-scan filter change does not require a rescan.
6. IPC: docs/IPC-CONTRACT.md documents every command and channel; every UI call site is wired to a real command; no mock remains.
7. End-to-end on Windows: seeded NTFS image, scan, results stream live, tree browsable with deleted folders intact, filters work, session save/load works, recovery layout matches the tree the user saw.
8. Full Windows CI green for the right reason.
9. Docs updated: database, streaming, calculations, tree reconstruction, filtering, IPC contract.

Deliverables

1. Seven Phase 0 context sheets, pushed before any change.
2. worklog/DATABASE.md, STREAMING.md, CALCULATIONS.md, TREE-RECONSTRUCTION.md, FILTERING.md — every feature, algorithm, formula, benchmark, and test.
3. Local database implemented with schema, pragmas, crash resilience, resume.
4. Real-time streaming implemented with bounded channels, backpressure, ordering, cancellation.
5. Calculations implemented with correct formulas, guards, and tests against known ground truth.
6. Tree reconstruction implemented with all edge cases tested and the same path logic for display and recovery.
7. Filtering implemented with SQL pushdown, indexes, verified query plans, latency measurements, saved filters.
8. docs/IPC-CONTRACT.md — every command and channel.
9. UI rewired to the real core; every mock removed.
10. End-to-end validation on Windows with seeded images; captured artifacts in worklog/VALIDATION/.
11. Full Windows CI green.
12. worklog.md — chronological handoff with every SHA, every measurement, every CI link, every open item with precise scope.

TODOs (spawn 20+, complete 19, spawn 20 more)

· T1: Clone, record commit, save prompt (redacted), worklog entry.
· T2: Spawn agents A–G, produce seven Phase 0 sheets, push.
· T3: Consolidate worklog/CORE-SUPPORT-PLAN.md, push as gate document.
· T4: DB survey decision documented; scaffold DB crate; schema created; unit tests; push.
· T5: WAL pragmas, tuned cache, benchmarked; push.
· T6: Crash resilience — checkpoint, resume, corrupt recovery; tests; push.
· T7: Node/attribute/extent/error writers with batching; push.
· T8: Session lifecycle — create, finalize, load, delete; push.
· T9: Totals maintained incrementally per category and confidence; push.
· T10: Streaming — bounded channel, batch cadence measured, ordering, backpressure; push.
· T11: IPC channels wired to Tauri; UI receives real stream; push.
· T12: Calculations — progress weighting, ETA, speed, totals; test against known truth; push.
· T13: Tree reconstruction — primary pass, orphan pool, cycle break, deleted-parent rules, path materialization; unit tests; push.
· T14: Tree reconstruction — incremental linking mid-scan; partial tree correct; push.
· T15: Filter model and SQL predicates; indexes; verified query plans; latency measured; push.
· T16: Real-time filter application; saved filters; push.
· T17: IPC commands for paginated queries, filters, counts, totals, session metadata; push.
· T18: End-to-end validation on Windows; capture artifacts; push.
· T19: Full CI green; docs complete; push.
· T20: Handoff — worklog.md complete with every SHA, every measurement, every CI link, every open item; final push.

Final reminder

· Every UI feature the user sees is backed by a real core surface. No fake values. No fake progress. No fake tree. No fake totals.
· The core is the single source of truth. The UI displays; the core computes.
· The tree the user browses is the tree that recovery writes. Deleted folders appear as folders, deleted files inside their parents, orphans visible, cycles broken, live children of deleted parents recoverable.
· Every number is calculated correctly and tested against known ground truth. No jump to 75%, no ETA that lies, no stale total.
· Filters push down to SQL with indexed plans. Latency measured. No in-memory filter over a materialized tree.
· Local database is durable, crash-resilient, resumable, paged.
· No hallucination. No shortcuts. No memory hostility. No regression. Product
```
