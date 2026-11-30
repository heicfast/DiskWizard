# DB-SURVEY — embedded database survey for the DiskWizard results store

Agent D, Phase-0 survey. Repo state observed 2026-11-30; all web sources opened 2026-11-30.
Scope: pick the embedded store that backs the required schema (sessions / nodes / extents /
errors / filters / scan_progress) with per-node parent links, name raw bytes, and path hash;
paged filtered+sorted queries pushed down to the store; count-only queries; incremental totals;
millions of rows; Windows desktop deployment with a single scan-pipeline writer (bounded
channel) and concurrent UI readers.

---

## Part 1 — current storage reality

### 1.1 The SQLite session store in diskwizard-core (`crates/diskwizard-core/src/session/mod.rs`)

A rusqlite-backed `SessionStore { conn: Connection }` (session/mod.rs:11-13), opened with
pragmas `journal_mode=WAL` (session/mod.rs:32), `synchronous=NORMAL` (session/mod.rs:33),
`foreign_keys=ON` (session/mod.rs:34).

Schema (session/mod.rs:35-54), created with `CREATE TABLE IF NOT EXISTS` (no `user_version`,
no migration mechanism yet):

- `sessions(id TEXT PRIMARY KEY, device TEXT NOT NULL, created_at INTEGER NOT NULL)`
- `nodes(session_id TEXT NOT NULL, record INTEGER NOT NULL, node_json TEXT NOT NULL, PRIMARY KEY(session_id, record))`
- `scan_state(session_id TEXT PRIMARY KEY, stage TEXT NOT NULL, records_done INTEGER NOT NULL, records_total INTEGER NOT NULL, updated_at INTEGER NOT NULL)`

What it stores: whole `FileNode`s serialized as one JSON `TEXT` blob per MFT record
(session/mod.rs:68-81), plus a stage checkpoint `(stage, records_done, records_total)`
upserted per call (session/mod.rs:83-90). Sessions get UUID v4 ids (session/mod.rs:58-65).

Checkpoint/resume behavior: `save_nodes` is an `INSERT OR REPLACE` per node — the header
comment says "upsert — resumable across re-walks" (session/mod.rs:67); each insert is its own
implicit transaction (no explicit `BEGIN` batch), so a crash loses only the in-flight row.
`load_nodes` re-reads every row for a session, **skips corrupt JSON rows with a warn instead
of failing** (session/mod.rs:100-105), and sorts by `record` (session/mod.rs:107).
`load_checkpoint` returns `(stage, records_done, records_total)` (session/mod.rs:111-127);
`list_sessions` lists from the tiny `sessions` table ordered by `created_at DESC`
(session/mod.rs:129-145).

Gap vs. what is required: it is a prototype — nodes are opaque JSON (no queryable columns, no
parent/path/size/mtime indexes, no pushdown of filter/sort/pagination, no count-only query,
no totals), there are no extents/errors/filters tables, and it is **not wired into the app**:
its only callers are the core integration test (`crates/diskwizard-core/tests/seeded_image.rs:246-256`)
and its own unit test. The workspace already pins `rusqlite = { version = "0.43.0", default-features = false, features = ["bundled"] }`
(Cargo.toml:24; Cargo.lock has `rusqlite 0.43.0` + `libsqlite3-sys 0.40.0`).

### 1.2 The `.rsf` JSON session files in diskwizard-ipc (`crates/diskwizard-ipc/src/state.rs`)

`SessionFile { version: u32, meta: SessionMeta, params: ScanParams, nodes: Vec<FileNode>, paths: BTreeMap<u64, String> }`
(state.rs:567-574). `version` is checked (`!= 1` → "unsupported session version",
state.rs:461-466) — a whole-file, all-or-nothing version check, not a per-schema migration.

- `save_session` (state.rs:409-443): serializes the entire job state with
  `serde_json::to_vec_pretty` (state.rs:438) and a single `std::fs::write` (state.rs:440).
  Default name `auto_{target}_{timestamp}.rsf` under `sessions_dir` (state.rs:411-417); the
  sessions dir comes from the Tauri shell (`src-tauri/src/lib.rs:55`:
  `app.manage(Arc::new(AppState::new(dir.join("sessions"))))`). Auto-saved when a scan
  finishes or is cancelled (`finish_scan` → `app.save_session(&job.scan_id, None)`,
  state.rs:922-925).
- `list_sessions` (state.rs:512-533): **reads and fully parses every `.rsf` file in the
  directory on every call** just to extract `SessionMeta` — O(all sessions × all nodes) per
  list, then sorts by `saved_at`.
- `load_session` (state.rs:445-510): full-file parse, rebuilds `dtos`, `index`, and `paths`
  in memory, marks the job `completed`/`done` immediately (state.rs:496-497).
- `get_session_meta` (state.rs:535-545). `SessionMeta` fields (dto.rs:225-235): id,
  file_name, saved_at, target_label, files_found, data_found_bytes, completed.

How they differ from the SQLite store: the `.rsf` file is a whole-file snapshot —
meta + params + engine nodes + reconstructed paths in one document — but has **no stage
checkpoint and no partial-crash tolerance** (a torn write kills the file; the SQLite store
survives per-row and skips torn rows). The SQLite store has incremental per-record upserts
and a checkpoint but no params/paths/meta and no listing-friendly shape (nodes are JSON
blobs). Neither today supports resuming a scan from the IPC layer.

### 1.3 How scan results are held today (`diskwizard-ipc` state + results)

`ScanJobHandle` (state.rs:578-599) keeps everything in memory, mutex-guarded, per scan:
`nodes: Mutex<Vec<FileNode>>` (engine truth), `dtos: Mutex<Vec<ResultNode>>` (parallel UI
vector), `paths: Mutex<BTreeMap<u64, String>>` (record → path), `index: Mutex<BTreeMap<String, usize>>`
(node id → dto position), plus `volume` and `summary`. During the MFT walk the `on_node`
callback locks four mutexes per record and pushes to both vectors (state.rs:808-824) — this
is the single-writer side; the UI is the reader side.

Every query is a full materialization in Rust (`crates/diskwizard-ipc/src/results.rs`):

- `query_results` (results.rs:246-280): **clones the entire `dtos` vector**
  (results.rs:253-257), filters with `filter_matches` (results.rs:126-202: node-id scope
  `dir:`/`cat:`, hide-empty, name+path substring search, categories, extensions, origins,
  size min/max, day-granularity date range), sorts with `sort_nodes` (results.rs:214-242:
  name lowercase, modified, type = category+extension, size, confidence, id tiebreak), sums
  `total` and `total_bytes` over all matches, then `skip(offset).take(limit)`. O(N) clone +
  O(N log N) sort per page.
- `count_results` (results.rs:282-292): clone-everything + filter + count — a count-only
  query pays the full materialization cost today.
- Trees (`path_tree` results.rs:363-432, `type_tree` results.rs:434-463) iterate all dtos
  per call, capped at 500 children; node detail/preview/recovery resolve ids through the
  `index` map (results.rs:100-107, 294-337).

What must move into a database: the node/dto/paths/index data (currently duplicated as
`FileNode` + `ResultNode` + map), the filter/sort/pagination logic (pushdown), count-only
queries, totals maintenance, scan checkpoints/progress, and session listing metadata — with
the scan pipeline as the single writer and UI queries as concurrent readers.

---

## Part 2 — survey (all sources observed 2026-11-30)

### Comparison table

| Criterion | rusqlite (SQLite) | redb | sled |
|---|---|---|---|
| Latest version (crates.io, 2026-11-30) | 0.43.0 (2026-11-15) | 5.0.0 (2026-11-18) | 1.0.0-alpha.124 (2024-10-11); stable 0.34.7 (2021-09-12) |
| License | MIT (bundled SQLite public domain) | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| Maintenance | Very active: 0.43.0/0.42.0/0.41.1 within 4 weeks; ~172M downloads | Active: 5.0.0, 4.6.0, 4.5.0 within 6 weeks; ~17.8M downloads | No release of any kind since 2024-10-11; no stable release in >5 years; repo last pushed 2026-04-04 |
| Model | Relational SQL, tables + indexes + DDL | Pure-Rust ACID KV, sorted BTreeMap-like tables | Pure-Rust transactional KV, trees |
| Secondary / paged sorted queries | Native: `ORDER BY … LIMIT/OFFSET` on secondary indexes; verified via `EXPLAIN QUERY PLAN` | Hand-maintained index tables + hand-encoded composite sort keys; double-ended `Range` iterators | Same as redb: hand-maintained |
| Count-only queries | `SELECT COUNT(*)` with pushed-down WHERE (indexed) | `len()` on a table is metadata-cheap (0 ms in redb's own bench); range-count unverified | `len()` on tree (unverified cost at millions of rows) |
| Concurrency | WAL: many readers + 1 writer, no blocking | MVCC: concurrent readers & writer without blocking | Read/write trees; beta concurrency semantics |
| Crash resilience | WAL + `synchronous=NORMAL`: no corruption, last tx may roll back after power loss; auto-recovery on reopen | "Crash-safe by default", ACID | "ACID" claimed, but README says "if reliability is your primary constraint, use SQLite. sled is beta"; default fsync only every 500 ms |
| Format stability / migrations | 20+ year stable file format; `user_version` pragma for schema migrations | "The file format is stable" + promised upgrade path; `Legacy` type hints at cross-version handling | "on-disk format is going to change … require manual migrations before the 1.0.0 release!" |
| Windows desktop fit | `bundled` feature compiles SQLite via `cc`; already a workspace dep | Pure Rust, no C toolchain | Pure Rust |
| Independent large-scale evidence | VLDB 2022 paper: 1M-record OLTP benchmark, WAL stable regardless of DB size | Author benchmarks only (Ryzen 9950X3D) | None found; beta |

### rusqlite (SQLite) — https://crates.io/api/v1/crates/rusqlite (opened 2026-11-30)

- **Version/maintenance/license**: latest 0.43.0 published 2026-11-15 (MSRV Rust 1.89,
  edition 2024; repo pins 1.100.1, fine). Recent line: 0.42.0 (2026-11-11), 0.41.1
  (2026-10-28), 0.41.0 (2026-10-24), 0.40.2 (2026-08-08). MIT; ~172M downloads; publisher
  gwenn. Actively maintained — three releases in the four weeks before observation.
- **Bundled SQLite version**: libsqlite3-sys 0.40.0 embeds **SQLite 3.54.1**
  ("currently SQLite 3.54.1 (as of rusqlite 0.42.0 / libsqlite3-sys 0.40.0)" —
  https://docs.rs/crate/libsqlite3-sys/latest, opened 2026-11-30). This is exactly the pair
  in our Cargo.lock. Bundled SQLite itself is public domain; min supported external SQLite
  is 3.45.3.
- **WAL semantics** (https://www.sqlite.org/wal.html, opened 2026-11-30): "readers do not
  block writers and a writer does not block readers… there can only be one writer at a
  time" — precisely our scan-writer/UI-readers shape. Read transactions get snapshot
  isolation via WAL end-marks. Checkpointing: automatic PASSIVE checkpoint when the WAL
  reaches **1000 pages** (~4 MB at 4 KB pages) or when the last connection closes; FULL /
  RESTART / TRUNCATE variants force completion; continuous readers can starve checkpoints
  and grow the WAL (our UI polls — a `wal_autocheckpoint` tune or periodic idle checkpoint
  belongs in the plan). WAL requires shared memory, i.e. same-machine access — a non-issue
  for a desktop app, but it rules out putting the DB on a network share.
- **Synchronous levels** (https://www.sqlite.org/pragma.html#pragma_user_version, opened
  2026-11-30): OFF / NORMAL / FULL / EXTRA. With `synchronous=NORMAL` in WAL mode
  ("the best balance between performance and safety for most applications"), commits skip
  the WAL fsync and only checkpoints sync — "Transactions are no longer durable and might
  rollback following a power failure or hard reset", but the DB does not corrupt. Our scan
  checkpoints are idempotent resumable batches, so NORMAL (already set at
  session/mod.rs:33) is the right risk trade; FULL costs one fsync per commit if we ever
  need per-batch durability.
- **Crash resilience**: automatic crash recovery on the next open; documented WAL-reset bug
  affected 3.7.0–3.51.2 and was fixed in 3.51.3 (bundled 3.54.1 includes the fix).
- **SQL query power**: paged sorts (`ORDER BY … LIMIT ? OFFSET ?`) over secondary indexes;
  `EXPLAIN QUERY PLAN` reports SCAN vs SEARCH, `USING COVERING INDEX`, and
  `USE TEMP B-TREE FOR ORDER BY` so every paged query can be verified to hit an index
  (https://www.sqlite.org/eqp.html, opened 2026-11-30). Partial indexes supported since
  3.8.0 — e.g. index only `deleted = 1` rows or only directories
  (https://www.sqlite.org/partialindex.html, opened 2026-11-30). Generated columns since
  3.31.0, VIRTUAL or STORED, and they can be indexed — e.g. a path-hash or lowercase-name
  column computed by the engine (https://www.sqlite.org/gencol.html, opened 2026-11-30).
- **Millions of rows**: SQLite's own limits — max DB ~281 TB (4,294,967,294 pages × 64 KB
  page size; ~17.5 TB at the default 4 KB page), theoretical max rows 2^64, practical cap
  ~2e13 rows, max row/BLOB 1 GB (https://www.sqlite.org/limits.html, opened 2026-11-30).
  Independent evidence: the VLDB 2022 paper "SQLite: Past, Present, and Future" (Gaffney et
  al., PVLDB vol. 15, https://www.vldb.org/pvldb/vol15/p3535-gaffney.pdf, opened 2026-11-30)
  runs TATP with **1 million subscriber records** and reports SQLite-WAL at 10,000 TPS on
  their cloud server with "generally consistent performance regardless of database size",
  and confirms readers proceed concurrently with the one writer. Caveat it also documents:
  a single-writer commit path (our single scan writer fits) and WAL's shared-memory
  constraint. No independent large-scale benchmark of multi-million-row *result-set
  pagination* workloads (our exact shape) was found — the 1M-row TATP result plus the
  limits page are the closest citable evidence; per-page cost must be validated with
  `EXPLAIN QUERY PLAN` in our own integration tests.
- **Migration/upgrade path**: `user_version` — "an integer… available to applications to
  use however they want" at header offset 60 (same pragma page as above) — is the standard
  schema-version vehicle; rusqlite ships no built-in migrator, so migrations are a small
  hand-rolled step list guarded by `user_version` (pattern: read version → apply DDL →
  bump). The current store does not set `user_version` yet (schema is `IF NOT EXISTS` —
  additive-only today).
- **Concurrency model**: single writer, many readers, WAL — matches the pipeline
  (one scan thread writes through a bounded channel; UI reads concurrently).
- **Windows deployment**: the `bundled` feature compiles the SQLite amalgamation with `cc`;
  it is already a workspace dependency building in this repo's CI matrix (BUILD-PLAN §5/§6),
  so no new toolchain requirement. Trade-off: a C translation unit in the build (longer cold
  build; exact binary-size delta unverified — not measured here, no invented number).

### redb — https://crates.io/api/v1/crates/redb, https://docs.rs/redb/latest/redb/, https://github.com/cberner/redb (all opened 2026-11-30)

- **Version/maintenance/license**: latest 5.0.0 published 2026-11-18 (MSRV Rust 1.90,
  edition 2024); 4.6.0 (2026-11-13), 4.5.0 (2026-11-05), 4.4.0 (2026-10-13), with a
  parallel 2.6.4 (2026-10-02). MIT OR Apache-2.0; ~17.8M downloads; author Christopher
  Berner; first published 2018. Actively maintained.
- **Guarantees**: "simple, portable, high-performance, ACID, embedded key-value store";
  "Fully ACID-compliant transactions", "Crash-safe by default", "MVCC support for
  concurrent readers & writer, without blocking", savepoints/rollbacks, multi-process
  access with one or several writer processes (docs.rs + README). Concurrency model is a
  genuine match for single-writer/many-readers.
- **Table/range-scan model**: `TableDefinition<K, V>` BTreeMap-like tables sorted by key;
  `range()` returns a **double-ended iterator** in key order; `MultimapTable` for
  one-to-many (parent → children fits naturally); `Cursor` for positioned scans
  (https://docs.rs/redb/latest/redb/, opened 2026-11-30).
- **Paged secondary-index sorts and count-only queries**: this is where the cost lands.
  Every secondary access path (by parent, by path hash, by size, by mtime, by category, by
  origin) must be a second table the writer maintains in the same transaction, with keys
  encoded so tuple order equals the desired sort order (e.g. `(size, record_id)` for
  size-descending pages). Paged queries then become `range((k, offset_sentinel)..)` scans —
  expressible, but pagination by offset is not direct (skip-N within a range), and each new
  sort/filter axis is more hand-maintained code. Count-only: table-level `len()` exists
  (`fn len(&self) -> Result<u64>` — "the number of entries in the table",
  https://docs.rs/redb/latest/redb/trait.ReadableTableMetadata.html, opened 2026-11-30) and
  redb's own benchmark lists len() at 0 ms; a *filtered* count (our real shape) has no
  pushdown — it is either a maintained counter table (hand-updated in the write
  transaction) or a full range iteration (cost at millions of rows: not found / unverified).
- **Binary format stability/migrations**: README says "Stable and maintained… The file
  format is stable" and "a reasonable effort will be made to provide an upgrade path if
  there are any future changes to it". Caveats observed today: a very fast major-version
  line (4.x → 5.0 within weeks, parallel 2.6.4 release in between — the 2.x line got an
  update in Oct 2026 while 4.x/5.0 moved ahead), and a `Legacy` helper documented as
  "T without the niche it declares: opens a table of Option<T> written before version
  5.0" — i.e. real cross-version format/type churn to handle in code. No SQL-level schema
  migration story; schema evolution is code-defined types + those helpers.
- **Performance at millions of rows**: only author-run benchmarks found (README, Ryzen
  9950X3D + Samsung 9100 PRO NVMe): bulk load 608K key/s, individual writes 1.11K txn/s,
  small batch writes 79.2K key/s, len() 0 ms, random reads 1.18M key/s (same table, SQLite:
  386K / 142 txn/s / 37.6K / 25 ms / 370K). No independent large-scale benchmark found —
  numbers above are the author's own and hardware-specific.
- **Windows deployment**: pure Rust — the strongest pure-Rust argument in this survey: no
  C toolchain in the build at all.

### sled — https://crates.io/api/v1/crates/sled, https://api.github.com/repos/spacejam/sled, https://raw.githubusercontent.com/spacejam/sled/main/README.md (all opened 2026-11-30)

- **Version/maintenance status — be honest**: the newest crates.io release is
  **1.0.0-alpha.124 from 2024-10-11** — a pre-release, and nothing has been published since
  (over two years at observation date). The newest **stable** release is **0.34.7 from
  2021-09-12** — no stable release in more than five years. The GitHub repo is not
  archived and was last pushed 2026-04-04 (172 open issues), so there is slow background
  activity, but the shipping artifact is stale relative to the main branch, which the
  README itself flags: "This README is out of sync with the main branch which contains a
  large in-progress rewrite". Verdict: stale + beta; disqualified for production use.
- **Crash-safety claims vs. documented issues**: the README claims "serializable (ACID)
  transactions", but its own "known issues, warnings" section steers reliability-critical
  users away: **"if reliability is your primary constraint, use SQLite. sled is beta."**
  It also warns it is "quite young, should be considered unstable for the time being",
  recommends RocksDB if storage price performance matters ("sled uses too much space
  sometimes") and LMDB for multi-process reads. Durability is interval-based, not
  per-commit: "sled automatically fsyncs every 500ms by default" (tunable via
  `flush_every_ms`) — by default up to ~500 ms of acknowledged writes can vanish on power
  loss. For a forensic tool whose checkpoints must survive a crash, that default is weaker
  than either alternative.
- **Format stability**: "the on-disk format is going to change in ways that require manual
  migrations before the `1.0.0` release!" — session files written by 0.34.x can be
  invalidated by upgrades.
- **Model fit**: trees + transactions (KV, prefix iteration, subscriptions). Same
  hand-maintained-secondary-index problem as redb, on top of the status issues. No
  independent benchmarks at millions of rows found.

---

## Part 3 — decision

### Pick: **SQLite via rusqlite** (keep `rusqlite = "0.43.0", features = ["bundled"]`)

The session plan's expectation holds; the survey confirms it on every axis that matters for
the required schema.

Decisive reasons:

1. **Query-shape match — pushdown is native.** The required schema (sessions / nodes /
   extents / errors / filters / scan_progress, with per-node `parent_record` link, name raw
   bytes as `BLOB`, and path hash) plus "paged filtered+sorted queries pushed down to the
   store" is exactly a relational table with secondary indexes: `WHERE … ORDER BY … LIMIT ?
   OFFSET ?` on `(size)`, `(mtime)`, `(parent_record)`, `(path_hash)`, `(category)`,
   `(origin)` indexes; partial indexes for the deleted-only or directories-only access
   paths (supported since 3.8.0 — sqlite.org/partialindex.html); generated columns for
   path-hash/lower(name) (since 3.31.0 — sqlite.org/gencol.html); every plan verifiable
   with `EXPLAIN QUERY PLAN` (sqlite.org/eqp.html). Today's `query_results` clones and
   sorts the entire result vector per page (results.rs:246-280) — with SQLite all of that
   becomes an indexed statement. In redb/sled, each sort/filter axis is a hand-maintained
   secondary table plus a composite sort-key encoding; the sort/filter matrix of this app
   (5 sort fields × 8 filter fields) makes that a large, bug-prone surface.
2. **Count-only queries and totals.** `SELECT COUNT(*), SUM(size)` with a pushed-down
   WHERE replaces today's full-clone count (results.rs:282-292); incremental totals can be
   maintained transactionally during ingest. redb's metadata `len()` is O(1) for a whole
   table but a *filtered* count has no pushdown (counter tables or full range scans —
   cost at millions of rows unverified).
3. **Concurrency model matches the pipeline exactly.** WAL gives "readers do not block
   writers and a writer does not block readers… only one writer at a time"
   (sqlite.org/wal.html) — one scan-pipeline writer through a bounded channel, many UI
   readers, snapshot-isolated reads. redb's MVCC matches too; sled's does as well but is
   moot given its status.
4. **Crash resilience is right for a recovery tool.** WAL + `synchronous=NORMAL`
   (already set at session/mod.rs:33) never corrupts; the last in-flight batch may roll
   back after power loss (sqlite.org/pragma.html), and our `INSERT OR REPLACE` batch
   checkpoints make redone work idempotent (session/mod.rs:67-81). Auto-recovery on
   reopen; the only known WAL data race was fixed in SQLite 3.51.3 and bundled 3.54.1
   includes it. sled by contrast defaults to 500 ms-interval fsyncs and its own README
   says "if reliability is your primary constraint, use SQLite. sled is beta."
5. **Millions of rows and migrations.** SQLite's documented envelope (281 TB, ~2e13
   practical rows — sqlite.org/limits.html) plus independent VLDB 2022 evidence at 1M
   records with WAL throughput stable regardless of DB size (vldb.org/pvldb/vol15/p3535-gaffney.pdf).
   Schema evolution via `user_version` + a small hand-rolled step list. redb's format is
   "stable" per its README, but the rapid 4.x→5.0 major line and the `Legacy`
   before-5.0 type helper show real churn; sled's format explicitly requires manual
   migrations before 1.0.
6. **It is already the plan of record and already building.** rusqlite 0.43.0 (bundled,
   SQLite 3.54.1) is pinned in the workspace (Cargo.toml:24), `SessionStore` exists with
   WAL pragmas, and BUILD-PLAN §5 designates "session/ rusqlite WAL store: nodes,
   scan_state (checkpoints), session metadata". The IPC side has never needed a C
   toolchain beyond what CI already exercises.

Honest trade-offs:

- **Bundle/build**: `bundled` compiles the SQLite amalgamation via `cc` — adds a C
  translation unit to the build and some MBs to the binary (exact delta not measured — no
  number invented here). This is the price of a 20-year-old, battle-tested engine.
- **Pure-Rust appeal**: redb is a genuinely attractive pure-Rust ACID KV with MVCC and an
  O(1)-ish table `len()`, and no C toolchain at all. If DiskWizard needed only
  record-ordered access and point lookups, it would be the pick.
- **Single-writer**: WAL allows exactly one writer — fine for one scan at a time; parallel
  multi-volume scans would have to serialize their writes through one connection (the
  bounded-channel writer already implies this).
- **WAL housekeeping**: continuous UI readers can starve checkpoints (WAL growth); the
  implementation should tune `wal_autocheckpoint` or run periodic idle checkpoints, and
  keep the DB local (no network shares — WAL needs shared memory).
- **Unverified area**: no independent multi-million-row *pagination* benchmark was found
  for any of the three; SQLite's 1M-row TATP evidence is the best available, and per-query
  cost must be checked with `EXPLAIN QUERY PLAN` in our own integration tests rather than
  assumed.

**Runner-up: redb** (5.0.0, MIT/Apache-2.0, active, "file format is stable" with a promised
upgrade path). It would become the preferred choice if: (a) the store's access patterns
collapsed to a single natural order plus point lookups (no ad-hoc filter/sort matrix), so
hand-maintained secondary indexes were unnecessary; (b) the C toolchain/binary-size cost
of bundled SQLite became a hard blocker on Windows; and (c) we accepted author-run
benchmarks as the only performance evidence at scale. None of those hold today: the UI
contract demands arbitrary paged sorted+filtered queries and count-only queries over
millions of rows, which SQLite serves directly and redb only serves through significant
hand-built machinery.

**sled is rejected** on maintenance and safety grounds: no release since 2024-10-11 (alpha)
and no stable release since 2021-09-12, a self-described beta that steers
reliability-critical users to SQLite, 500 ms-interval default durability, and an on-disk
format that will require manual migrations before 1.0.

### Sources opened (2026-11-30)

- https://crates.io/api/v1/crates/rusqlite — 0.43.0 (2026-11-15), MIT, MSRV 1.89, history
- https://docs.rs/crate/libsqlite3-sys/latest — 0.40.0, bundled SQLite 3.54.1, min 3.45.3
- https://www.sqlite.org/wal.html — WAL concurrency, 1000-page auto-checkpoint, modes, NORMAL semantics
- https://www.sqlite.org/pragma.html#pragma_user_version — synchronous matrix; user_version
- https://www.sqlite.org/limits.html — 281 TB, ~2e13 rows, 1 GB row/BLOB
- https://www.sqlite.org/partialindex.html — partial indexes since 3.8.0
- https://www.sqlite.org/gencol.html — generated columns since 3.31.0, indexable
- https://www.sqlite.org/eqp.html — EXPLAIN QUERY PLAN SCAN/SEARCH/covering
- https://www.vldb.org/pvldb/vol15/p3535-gaffney.pdf — Gaffney et al., VLDB 2022: TATP 1M records, WAL 10k TPS, single-writer analysis
- https://crates.io/api/v1/crates/redb — 5.0.0 (2026-11-18), MIT/Apache-2.0, MSRV 1.90, history
- https://docs.rs/redb/latest/redb/ — ACID/MVCC features, TableDefinition, Range (double-ended), MultimapTable
- https://docs.rs/redb/latest/redb/trait.ReadableTableMetadata.html — `len() -> Result<u64>`
- https://docs.rs/redb/latest/redb/trait.ReadableTable.html — get/range/first/last/lower_bound signatures
- https://github.com/cberner/redb and https://raw.githubusercontent.com/cberner/redb/master/README.md — "file format is stable", benchmarks (Ryzen 9950X3D)
- https://crates.io/api/v1/crates/sled — 1.0.0-alpha.124 (2024-10-11), stable 0.34.7 (2021-09-12)
- https://api.github.com/repos/spacejam/sled — pushed_at 2026-04-04, not archived, 172 open issues
- https://raw.githubusercontent.com/spacejam/sled/main/README.md — beta status quotes, 500 ms fsync default, manual-migrations warning
