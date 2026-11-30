# STREAMING-MODEL — real-time streaming model for DiskWizard (Phase-0, agent C)

Scope: how scan progress / status / stage / node events flow today (code-cited), what Tauri 2
`tauri::ipc::Channel` actually gives us (docs + pinned-version source), and the streaming model
to implement: emission points, batching, backpressure, ordering, cancellation, and per-tick payload
shapes. Companion sheets: `worklog/REF-UX-STREAMING.md` (session-5 reference research — still
accurate where cited below), `worklog/UI-SURFACE.md`, `worklog/BUILD-PLAN.md`.

---

## Part 1 — Current state (every hop cited)

### 1.1 The pipeline today

```
quick_scan (engine, crates/diskwizard-core/src/scan/mod.rs)
  └─ synchronous FnMut callbacks, called inline on the scan thread
     → ScanJobHandle job state (crates/diskwizard-ipc/src/state.rs, run_scan thread)
        → broadcast_progress(): snapshot clone → Vec<Weak<ScanProgressSink>>
           → ChannelScanSink (src-tauri/src/commands.rs) → tauri::ipc::Channel<ScanProgressEvent>
              → webview (eval or fetch, per Tauri source)
                 → tauri-connector.ts onScanProgress (new Channel; onmessage = cb)
                    → per-scanId external store (ui/src/queries/scan.ts getScanStore)
                       → useSyncExternalStore re-render + throttled react-query invalidations
```

**Hop 1 — engine (`crates/diskwizard-core/src/scan/mod.rs`).**
- `quick_scan` walks every MFT record `0..total` (`:112-173`). For each parseable record it calls
  `(cb.on_node)(node)` inline (`:164`); `on_progress` fires every **128 records** plus once at the
  end: `if n % PROGRESS_INTERVAL_RECORDS == 0 || n + 1 == total` (`PROGRESS_INTERVAL_RECORDS: u64 =
  128` at `:23`, check at `:165-172`). There is **no time-based throttle** at this layer by design
  — the module doc says "this library layer streams every node through the callback; the IPC
  boundary applies the batching" (`:4-6`).
- Callbacks are `&mut dyn FnMut` executed synchronously on the scan thread (`ScanCallbacks`,
  `:91-94`) — no queue, no channel, no buffering. Whatever the callback does blocks the walk.
- Pause/cancel are cooperative atomics: the loop sleeps 25 ms while paused unless cancel is set
  ("cancellation always wins", `:115-121`); cancel breaks the loop within one record (`:118-121`).
- `ScanProgress` is a 4-field value `{stage, records_done, records_total, fraction}` (`:57-63`).
  Path reconstruction (`build_paths`) is a **whole-set post-pass** over all nodes (`:352-390`),
  possible only after the walk ends (it sorts output by path, `:388`).

**Hop 2 — diskwizard-ipc job machinery (`crates/diskwizard-ipc/src/state.rs`).**
- `start_scan` spawns a plain `std::thread` (`:336-338`); the thread runs `run_scan` (`:763-884`).
- **`on_node` closure (`:808-824`):** takes **four mutexes per node** (dtos, nodes, index,
  progress), pushes a `FileNode` clone and a `ResultNode` DTO into **unbounded `Vec`s**
  (`job.nodes`, `job.dtos` — they hold the entire result set by design; sessions persist them,
  `:435-436`), inserts `id → position` into a `BTreeMap` index (`:815`), bumps `files_found`,
  `data_found_bytes`, sets `current_path = Some(node.name)` (the "Searching: …" ticker value,
  `:820`), and recomputes throughput (`:821-822`). **It does NOT broadcast** — nodes never leave
  the process; the UI only sees their counters.
- **`on_progress` closure (`:825-837`):** maps engine fraction → `stage_progress`,
  `overall_progress = (0.04 + 0.80 * fraction).clamp(0.0, 0.84)` (stage weights comment at
  `:803-805`), `bytes_scanned = records_done * 1024` (`record_size_hint = 1024`, `:770`), ETA
  `= (elapsed / fraction) * remaining` guarded by `elapsed > 0.05 && fraction > 0.02`
  (`:830-834`), then calls **`job.broadcast_progress()` on every engine tick** — there is no
  time throttle anywhere in the crate (the only time constants are the ETA guard; a
  `from_millis` grep finds only the engine's 25 ms pause sleep and none in diskwizard-ipc).
  Effective UI cadence = one event per 128 MFT records — unbounded events/sec if the walk is
  fast, e.g. a warm image device.
- `broadcast_progress` (`:688-699`): clones the snapshot once, upgrades the `Weak` sink list,
  drops dead sinks, sends to each live sink.
- **Stage/status events** ride the same snapshot: `set_status`/`set_stage` mutate the snapshot's
  fields (`:657-674`) and the explicit `broadcast_progress()` calls after them are the actual
  emissions (`:776-778` running/volume-analysis, `:800-801` quick-index, `:862-863` tree-build,
  `:895-899` failed, `:907-921` finish). Failure details live in `ScanState.failure`, not in the
  event (`:739-750`, `dto.rs:85-103`).
- **Pause/resume/cancel (`:350-386`):** pause sets `control.pause=true`, `status="paused"`,
  broadcasts; resume mirrors it; cancel sets `cancel=true` **and clears pause** (`:383-384`). The
  engine observes both per record, so pause takes effect within one record + 25 ms sleep tick,
  cancel within one record.
- **Cancel path (`:856-859`):** if cancel is set, `run_scan` returns **before tree-build** and
  calls `finish_scan(state, job, "cancelled", ntfs)` — a cancelled scan has `dtos` with
  `path: None` (see 1.3), then `finish_scan` sets `stage_progress=1.0, overall_progress=1.0`,
  `eta=None`, `current_path=None`, records `completed_at`, sets the status, broadcasts
  (`:902-926`), and **auto-saves the partial session** regardless of completed/cancelled
  (`:922-925`).
- **Subscriptions (`:393-405`):** `subscribe_scan` adds a sink and primes it with the current
  snapshot (a late subscriber does not miss the latest state); `unsubscribe_scan` **clears ALL
  sinks** — with more than one subscriber per scan this would sever them all (today the UI keeps
  exactly one per scanId, see 1.5).

**Hop 3 — Tauri shell (`src-tauri/src/commands.rs`, registered in `src-tauri/src/lib.rs:58-96`, 37 commands).**
- `ChannelScanSink(pub Channel<ScanProgressEvent>)` implements the sink by **ignoring send
  errors**: `let _ = self.0.send(event.clone());` with the comment "Channel errors surface as
  dropped events for this subscriber; the command surface (getScanState polling) stays
  authoritative" (`:26-33`). Same for recovery (`:35-40`).
- `subscribe_scan_progress` (`:102-109`) registers the sink + prime-broadcast (delegated to
  `state.rs:393-399`); `unsubscribe_scan_progress` (`:111-117`) clears all sinks.
- `start_scan` is called with `extra_sink: None` (`:69`) — the UI subscribes *after* the scan
  starts; the priming snapshot on subscribe plus the UI's 500 ms state poll (1.5) covers the gap.
- `AppError` serializes as `{kind, code, message}` (`src-tauri/src/lib.rs:19-43`) — command
  errors, not stream errors.

**Hop 4 — UI adapter (`ui/src/connector/tauri/tauri-connector.ts`).**
- `onScanProgress(scanId, cb)` (`:186-193`): `const channel = new Channel<ScanProgressEvent>();
  channel.onmessage = cb; void invoke('subscribe_scan_progress', {scanId, channel})`; the
  returned disposer invokes `unsubscribe_scan_progress`. No throttling, no buffering here.
- `onRecoveryProgress` (`:278-283`): same pattern, but **the disposer is a no-op**
  (`return () => undefined`) — unsubscribe is never actually sent for recovery.

**Hop 5 — UI stores/components.**
- `getScanStore` (`ui/src/queries/scan.ts:21-83`): one external store per `scanId`; every channel
  event sets `current = event` and `emit()`s all listeners — **every event re-renders subscribed
  components; no client-side throttle on the tick itself** (the hook's own comment: "Live
  progress via the connector event stream (external store — no polling, no setState-in-effect).
  The 100–250 ms mock ticks render directly", `:111-114`).
- The store *does* throttle react-query refetches: tree/results/count queries are invalidated
  only when the 10 % progress bucket advances — `const bucket = Math.floor(event.overallProgress
  * 10); … else if (event.status === 'running' && bucket > lastBucket)` (`:36-55`) — i.e. at
  most ~10 mid-scan refetch rounds, plus a full invalidation on terminal status change
  (`completed|cancelled|failed` also invalidates sessions, `:40-49`).
- `useScanState` **polls** `get_scan_state` every **500 ms** while `running|starting`
  (`:99-109`) — the belt-and-braces counterpart to the channel that the shell comment
  (`commands.rs:29-31`) designates as authoritative.
- `scan-progress-page.tsx` subscribes to the whole store (`useScanProgress(scanId)`, `:65`);
  per tick it updates the gauge (`overallProgress`), files-found + bytes line
  (`filesFound`/`dataFoundBytes`, `:179-184`), errors badge (`:185-192`), ETA + "Reading sector
  X/Y" (`sectorsScanned/Total` from `bytesScanned/bytesTotal / 512`, `:120-121, 242-258`), and the
  full-width `currentPath` ticker (`:144-153`). A local 1 s interval re-renders elapsed time
  (`:102-107`). The live results surface is `ResultsExplorer liveMode` (`:135-139`).
- The **mock connector** the UI was tuned against ticks at **55/80/105 ms** for scans
  (`setInterval(() => this.scanTick(rt), 55 + (scanId.length % 3) * 25)`,
  `ui/src/connector/mock/mock-connector.ts:412, 434`) and **150 ms** for recovery (`:458`), with
  the header contract "progress ticks 100–250 ms; cancel responds within 300 ms" (`:6`).

### 1.2 Actual emission cadence (the tick code)

There is exactly one cadence knob in the real pipeline: the engine's record-count interval
`PROGRESS_INTERVAL_RECORDS = 128` (`scan/mod.rs:23`), surfaced un-throttled by
`state.rs:825-837`. Everything else is event-driven (stage transitions at
`state.rs:776/800/862/895/907`, pause/resume at `:356-359/:367-370`, per-recovered-file at
`results.rs:768` and final at `:799`). So the wire rate is **one `ScanProgressEvent` per 128 MFT
records, of unbounded count per second**, each a full snapshot clone. On a seeded test image this
is modest; on a real warm volume an MFT walk can produce thousands of records/sec → tens of
channel messages/sec, each triggering a full page re-render in the UI. The mock's 55–105 ms cadence
is what the UI was designed for; the real bridge does not meet that contract today.

### 1.3 Do nodes stream to the UI? — No

- The `on_node` callback only accumulates in-process state (`state.rs:808-824`); the only
  node-derived fields on the wire are the counters `filesFound`, `dataFoundBytes`, `currentPath`
  inside `ScanProgressEvent` (`dto.rs:75-76, 82`).
- The UI obtains nodes exclusively via after-the-fact paged queries: `queryResults` with
  `RESULTS_PAGE_SIZE = 200` (`ui/src/queries/results.ts:11`, `useInfiniteQuery` `:41-55`),
  re-fetched when the progress store invalidates them at 10 % buckets (`queries/scan.ts:50-55`)
  and at terminal status (`:40-49`).
- While the scan runs, `ResultNode.path` is `None` — `node_dto`'s doc: "path is attached after
  tree reconstruction (None while the scan runs — never a guess)" (`results.rs:48-50`) — so the
  path-mode tree is **empty during the scan** (`path_tree` filters `n.path.is_some()`,
  `results.rs:374`); only the type tree is populated live (`:434-463`).
- Cost note for the live path: `query_results` **clones the entire `dtos` Vec on every call**
  then filters and sorts it (`results.rs:252-262`) — O(N) per page request, repeated up to ~11
  times per scan (buckets + terminal).

### 1.4 Backpressure today — there is none

- **No bounded queue exists at any hop.** Producer = the scan thread; each engine tick locks the
  job mutexes, clones a snapshot, and calls `Channel.send` (which for our sub-8 KB JSON payloads
  is a `webview.eval` dispatch — Part 2). Sends are fire-and-forget from the producer's
  perspective; the scan thread does not wait for the UI to process anything.
- **Drops:** dead sinks are dropped (`Weak` upgrade failure, `state.rs:691-697`); `Channel.send`
  errors are swallowed (`commands.rs:31`); `subscribe_scan_progress`'s priming broadcast can race
  a fast scan's early events (no lock is held across send, `state.rs:688-699`). The UI heals via
  the 500 ms `getScanState` poll (`queries/scan.ts:104-107`).
- **If the UI is slow:** messages buffer in the webview's JS task queue (we add nothing); the UI
  main thread serially runs each `eval`'d callback → re-render per event with no coalescing
  (`queries/scan.ts:31-57`). A stalled UI thread falls behind without any signal to the
  producer; the scan keeps emitting at record speed. There is no drop policy, no block policy,
  no overflow accounting.
- **Memory:** `job.nodes` + `job.dtos` + `job.index` grow to the full result set (unbounded but
  intentional — they *are* the session payload, `state.rs:568-574`); the recovery stream keeps
  per-item lists bounded at `REPORT_ITEM_CAP = 500` (`results.rs:17`, `:813-818`) — the only
  existing bound of this kind.

### 1.5 What the UI expects per tick (contract view)

`ui/src/connector/contract.ts`:
- `onScanProgress(scanId, cb): (event: ScanProgressEvent) => void` — returns unsubscribe
  (`:221-222`); `ScanProgressEvent` is a 17-field snapshot (`:175-196`): scanId, status, stage,
  stageProgress, overallProgress (doc: "monotonic — never regresses"), bytesScanned, bytesTotal,
  filesFound, dataFoundBytes, errors, badSectorMap, etaSeconds, throughputBytesPerSecond,
  recoverableDuringScan, deviceConnected, currentPath (doc: "the item currently being examined —
  the live 'Searching: …' ticker").
- `onRecoveryProgress(jobId, cb)` — `RecoveryProgressEvent` 12 fields (`:435-448, 487`).
- **There is no node-batch subscription anywhere in the contract** — no op streams result nodes
  (`ResultsDomain` `:308-322` is query/pull only). Any node-streaming model needs a new contract
  op + DTO.
- Statuses/stages the UI can render: `ScanStatus` `idle…failed` (`:143-153`), `ScanStage`
  `volume-analysis|quick-index|deep-walk|carve|tree-build|done` (`:155-156`) — note the engine
  today only ever emits `volume-analysis`, `quick-index`, `tree-build`, `done`
  (`state.rs:806, 800, 862, 908`).

---

## Part 2 — Tauri 2 `tauri::ipc::Channel<T>` research

All pages opened 2026-11-30. The repo pins `tauri 2.13.0` (`DiskWizard/Cargo.lock:3112-3114`), so
source claims cite the `tauri-v2.13.0` tag.

**Official docs — v2.tauri.app/develop/calling-rust/**
- "The Tauri channel is the recommended mechanism for streaming data such as streamed HTTP
  responses to the frontend." The worked example streams a file in 4096-byte chunks with
  `Channel<&[u8]>` + `reader.send(&chunk)` per chunk.
- "For ordered, high-throughput data delivery, consider using Channels instead of the event
  system."
- On large returns in general: serializing to JSON "can slow down your application if you try to
  return a large data such as a file" — that guidance is about command *returns* (use
  `tauri::ipc::Response`), but the same JSON cost applies per channel message.

**Official docs — v2.tauri.app/develop/calling-frontend/**
- Channels "are designed to be fast and deliver ordered data"; "They are used internally for
  streaming operations such as download progress, child process output and WebSocket messages."
- The event system "is not designed for low latency or high throughput situations" and "directly
  evaluates JavaScript code so it might not be suitable to sending a large amount of data" —
  confirming the shell's choice of channels over `emit` (`src-tauri/src/lib.rs:7-10`).
- **Limits: neither page states any numeric rate, message-size, or queue limit for channels.**
  Recorded verbatim status: no official numbers exist.

**Implementation source — raw.githubusercontent.com/tauri-apps/tauri/tauri-v2.13.0/crates/tauri/src/ipc/channel.rs**
(what the docs leave vague, the pinned source states exactly):
- `send()` is `(self.inner.on_message)(data.body()?)` — one call per message, no internal
  batching, no rate limiting. "Any `serde::Serialize` value is sent as JSON"; "`Vec<u8>` is
  `Serialize`, so it is sent as a JSON array of numbers" (this is why our hex preview arrives as
  a number array and is rebuilt into `Uint8Array` in `tauri-connector.ts:125-128`).
- Two delivery paths with explicit thresholds:
  `MAX_JSON_DIRECT_EXECUTE_THRESHOLD = 8192` and `MAX_RAW_DIRECT_EXECUTE_THRESHOLD = 1024`, with
  the measured comments "8192 byte JSON payload runs roughly 2x faster through eval than through
  fetch on WebView2 v135" and "1024 byte payload runs roughly 30% faster through eval than
  through fetch on macOS". JSON payloads **< 8 KiB** go straight through `webview.eval` with the
  message inlined; payloads at/above it are stored in a server-side queue
  (`ChannelDataIpcQueue`) and the webview fetches them via the internal
  `plugin:__TAURI_CHANNEL__|fetch` command with a `Tauri-Channel-Id` header — i.e. **one extra
  IPC round trip per large message**.
- **Ordering:** every message carries a monotonically increasing index
  (`counter.fetch_add(1, Ordering::Relaxed)`); the JS side buffers out-of-order messages until
  the missing one arrives. Delivery order = send order.
- **Failure semantics:** `eval` errors propagate into `send`'s `Result` (our sink ignores them,
  `commands.rs:31`); a dead/closed webview on the fetch path is detected and returns `Ok(())`
  silently — messages to a closed window are dropped. On the Rust-side `Channel` being dropped,
  an `{end: true, index}` message tells the JS side no more messages will arrive.

**JS side — raw.githubusercontent.com/tauri-apps/tauri/tauri-v2.13.0/packages/api/src/core.ts**
- `Channel` registers one callback; incoming `{message, index}` frames are delivered only when
  `index == #nextMessageIndex`, with early frames parked in a sparse `#pendingMessages` array.
  "Messages are delivered in the order they were sent, even when they arrive out of order."
- A throwing `onmessage` handler does not stall the channel — the error is re-thrown via
  `queueMicrotask` ("A throwing handler must not stall the channel") — so a UI exception cannot
  back-propagate to the producer.
- `toJSON()` of a Channel is `__CHANNEL__:<id>`, which is how the channel reference crosses the
  invoke boundary.
- No JS-side queue bound or drop policy is documented; buffering is per out-of-order window,
  which in practice is tiny because eval-path messages are FIFO.

**Channels vs events vs polling (for this app).**
- Channels: ordered, single-subscriber (the `Channel` instance), no capability/event-name
  fan-out, two-tier transport, per-message cost ≈ one `eval` (< 8 KiB) or one queued fetch.
- Events (`emit`): unordered under async listeners, documented as not for high throughput —
  rejected by the shell's own doc comment (`src-tauri/src/lib.rs:7-10`) and Part 2 quotes.
- Polling (`invoke`): costs a full command round trip + our `query_results` O(N) clone
  (`results.rs:252-257`); fine as a low-frequency authority/fallback (the existing 500 ms
  `getScanState` poll), wasteful as the node transport.
- Guidance for streaming large batches: the docs give **no** batching example beyond
  chunked bytes (4096) and no numeric limits; the only measured numbers are the 8 KiB / 1 KiB
  eval-vs-fetch thresholds above. **Do not extrapolate other limits.**

---

## Part 3 — The model to implement

Guiding invariants (from the session plan + code reality):
1. **Never dropped nodes; never unbounded memory.** (Node loss breaks "browse while scanning"
   and recover-from-live; unbounded queues break the "smooth at any realistic tree size" goal.)
2. The server-side index (`query_results`) stays the source of truth; the node stream is a live
   feed optimization — the UI must remain correct with the stream alone, the polls alone, or both.
3. Ordering rule (sectorforge's, still applicable): **flush any pending node batch before any
   progress/status/stage event** so a later event can never overtake earlier nodes
   (REF-UX-STREAMING.md §2.2, `gui/src-tauri/src/lib.rs:84-87` in that reference).

### 3.1 Emission points

| # | Point (code today) | Stream | New behavior |
|---|---|---|---|
| 1 | `on_node` closure, `state.rs:808-824` | nodes | after building the DTO, push into the **node batcher** (3.2) in addition to `job.dtos` |
| 2 | `on_progress` closure, `state.rs:825-837` | progress | route through the **progress coalescer** (3.2); drop the direct `broadcast_progress()` |
| 3 | Stage/status transitions — the explicit `broadcast_progress()` calls at `state.rs:776-778, 800-801, 862-863, 895-899, 907-921` and pause/resume `:356-359, 367-370` | progress (bypass) | flush node batch first, then send immediately (no coalescing for state changes) |
| 4 | `scan_failed`, `state.rs:886-900` | progress (bypass) | flush nodes, then the failed event (terminal) |
| 5 | Recovery per-file `broadcast_recovery`, `results.rs:768` and final `:799` | recovery | coalesce the per-file events (same design as 3.2); final bypasses; fill `current_file` (always `None` today, `results.rs:904`) |

Engine stays unthrottled (`scan/mod.rs:4-6` says the IPC boundary owns batching) — the only
engine-side constants that remain are `PROGRESS_INTERVAL_RECORDS = 128` and the 25 ms pause sleep.

### 3.2 Node batching and cadence

Two independent bounds per flush, whichever fires first (the sectorforge pattern
`len >= BATCH_MAX || last_flush.elapsed() >= BATCH_EVERY`, REF-UX-STREAMING.md §2.2):

- **`NODE_BATCH_MAX = 250` nodes** — count bound.
- **`NODE_FLUSH_EVERY = 200 ms`** — time bound (matches the reference engine layer's 200 ms and
  the UI's design cadence; the mock ticks 55–105 ms, `mock-connector.ts:412`).
- Hard payload cap: if the serialized batch would exceed **512 KiB** (very long paths), split it
  — keeps every UI-side `JSON.parse` short.

Reconciling the references with Tauri reality:
- sectorforge's 2000 rows / 80 ms moved data between **processes over NDJSON stdout** — near-zero
  per-message cost. A Tauri channel message is not free: < 8 KiB JSON is one `eval`; ≥ 8 KiB is a
  queued fetch round trip (Part 2). A `ResultNode` serializes to roughly 300–500 bytes (estimate
  from `dto.rs:107-125` with the attributes map — not measured; verify at implementation), so a
  250-node batch is ~75–125 KiB → **fetch path**. That is acceptable — it is the path Tauri
  itself uses for download/child-process streaming — but it means "many small messages" and
  "few huge messages" are both wrong: the 250/200 ms pair yields at most ~5 messages/s at full
  walk speed, satisfying "a few hundred nodes per second are smooth": when the walk produces
  < 1250 nodes/s the time bound dominates and each flush carries whatever accumulated; when the
  walk is faster, the count bound caps per-message parse cost.
- The UI then re-renders at ≤ ~5 node ticks + ≤ 5 progress ticks per second — inside the
  reference's 200 ms redraw ceiling (REF-UX-STREAMING.md §2.2, `FILES_REDRAW_MS = 200`).

### 3.3 Backpressure design — per queue

| Queue | Location | Bound | When full | Rationale |
|---|---|---|---|---|
| Q1 node batch buffer | inside `ScanJobHandle` (scan thread) | `NODE_BATCH_MAX = 250` slots | **block the walk**: flush synchronously on the scan thread (`Channel.send` is a bounded, quick dispatch) | nodes must never be dropped; a blocked producer is backpressure by construction; the walk is I/O-bound so a sub-millisecond flush is invisible |
| Q2 progress coalescer | next to `job.progress` | capacity **1**, replace-on-write | newest snapshot **replaces** the pending one | `ScanProgressEvent` is a full monotonic snapshot (`state.rs:701-722`), so a superseded-but-unsent snapshot carries zero unique information — "dropping" it is lossless; status/stage transitions bypass Q2 entirely |
| Q3 Tauri channel | webview transport | no user queue | — (rate-limited by 3.2 instead) | the 250/200 ms cadence bounds the message rate to what the webview absorbs; the existing 500 ms `getScanState` poll (`queries/scan.ts:104-107`, authoritative per `commands.rs:29-31`) already heals dropped events |
| Q4 recovery coalescer | `RecoveryJobHandle` | capacity 1, replace-on-write + per-item cap | newest replaces pending | per-item lists are already bounded at `REPORT_ITEM_CAP = 500` (`results.rs:17`); coalesce only the progress snapshot at 150–200 ms (mock uses 150 ms, `mock-connector.ts:458`) |

Invariant check: nodes are never dropped (Q1 blocks; channel send errors on Q1 flushes must be
**logged**, unlike today's silent `let _ =` — a failed node batch means the live view must fall
back to `query_results`, which stays authoritative); memory is bounded in the streaming path
(250-node buffer; the full `dtos` accumulation is the *session store*, not the stream).

### 3.4 Ordering — priority-weighted emission

Concrete ordering key for **within-batch** sorting (applied by the batcher before each flush):

```text
(category_rank, confidence_rank, -size_bytes, arrival_index)
category_rank   : graphics=0, video=1, document=2, archive=3, email=4,
                  audio=5, bookmarks=6, other=7        (contract FileCategoryId
                  set, ui/src/connector/contract.ts:22-23, in the session's stated priority)
confidence_rank  : excellent=0, good=1, fair=2, poor=3, unknown=4
                  (mirrors confidence_rank, results.rs:204-212)
arrival_index    : MFT push order (stable tiebreak)
```

- **Within-batch only.** The backing store must keep MFT-arrival order: `job.nodes` and
  `job.dtos` are parallel vectors zipped by push order (`state.rs:874-877`, comment "dtos and
  nodes are parallel vectors (same push order in the walk)"), the index maps id→position
  (`state.rs:815`), and node ids are positional `mft-<record>` (`results.rs:70`). Reordering the
  store would break recovery lookups and session save (`state.rs:435-436`). Batch-internal
  sorting gives "the high-value files appear first in the live feed" without any global
  reordering; the effect is purely time-to-first-seen, because the list the user browses is
  re-sorted server-side on every `query_results` (`sort_nodes`, `results.rs:214-242`).
- **Interaction with MFT-arrival order:** MFT record order is arbitrary (record-number order,
  no parent-before-child guarantee — parents usually have lower record numbers but NTFS does not
  promise it), so the walk already delivers a non-semantic order; priority-within-batch strictly
  improves the odds that the first images/videos/documents the user cares about show up early.
- **Interaction with DB write order:** there is no separate database; the `.rsf` session writes
  `nodes` + `paths` with `build_paths` sorting by path (`scan/mod.rs:388`), independent of the
  stream order. Stream order is presentation-only.
- **Client side:** batches carry `firstIndex` (the arrival index of the first node) so the UI can
  merge batches into an arrival-ordered live list and/or display a priority-ordered "top finds"
  strip without trusting batch-internal order for identity.

### 3.5 Cancellation and pause — exact stream semantics

**Cancel.** `cancel_scan` sets `cancel` and clears `pause` (`state.rs:373-386`); the engine breaks
within one record (`scan/mod.rs:118-121`). What the UI must receive, in order:
1. **Final node-batch flush** (all nodes seen so far) — emitted before any terminal event
   (ordering rule 3.0.3). This is what makes "partial results are committed" visible live.
2. Terminal `ScanProgressEvent` with `status: "cancelled"`, final `filesFound` /
   `dataFoundBytes` / `bytesScanned`, `stage: "done"`, `overallProgress` 1.0 (all already
   produced by `finish_scan`, `state.rs:902-921`).
3. A terminal node-stream message `{done: true, nodes: []}` so the UI knows the node stream
   ended without waiting for the Channel drop signal (which only fires if the Rust side drops the
   Channel, Part 2).
4. Partial commit: today the cancelled scan auto-saves a `.rsf` (`state.rs:922-925`) **without
   paths** because `run_scan` returns before tree-build on cancel (`:856-859`) → `paths` map is
   empty → `path_tree` renders nothing for a cancelled session (`results.rs:374`). Fix in this
   model: run `build_paths` on the partial node set inside `finish_scan` for cancelled scans
   (it handles any subset; broken parent chains already land in `Lost Files/…`,
   `scan/mod.rs:349-390`). Surfacing: the session `filesFound`/`completed: false` in `SessionMeta`
   (`dto.rs:227-235`) + the toast on the stop confirmation path
   (`scan-progress-page.tsx:359-365`) stay as-is; a missed terminal channel event is healed by
   the 500 ms poll + the store's status-change invalidation (`queries/scan.ts:37-49`).

**Pause.** Pause emits `status: "paused"` and then **silence** (the engine loop sleeps 25 ms per
tick without consuming records, `scan/mod.rs:115-117`); the subscription stays open; resume emits
`status: "running"` with the same snapshot fields (`state.rs:362-371`). Device-lost detection
(`deviceConnected === false && status === 'paused'`, `scan-progress-page.tsx:78`) is unaffected.

### 3.6 What the UI receives per tick — payload shapes

**A. Progress stream (existing DTO, cadence changes to 200 ms coalesced + bypass on state
change).** `ScanProgressEvent` (`dto.rs:66-83` → camelCase wire, `contract.ts:175-196`):
`scanId, status, stage, stageProgress, overallProgress, bytesScanned, bytesTotal, filesFound,
dataFoundBytes, errors, badSectorMap[], etaSeconds|null, throughputBytesPerSecond,
recoverableDuringScan, deviceConnected, currentPath|null`.

**B. Node-batch stream (new op; needs a contract addition — nothing exists today,
`contract.ts:308-322`).** Subscribe alongside progress, same channel pattern:

```ts
onScanNodes(scanId: string, cb: (batch: ScanNodeBatch) => void): () => void;

interface ScanNodeBatch {
  readonly scanId: string;
  /** arrival index of nodes[0] in the server's stable index (merge key) */
  readonly firstIndex: number;
  /** ≤ 250 nodes, priority-ordered within the batch (3.4) */
  readonly nodes: readonly ResultNode[];
  /** true on the final flush (scan end or cancel) — ends the stream */
  readonly done: boolean;
}
```

`ResultNode` exactly as today (`dto.rs:107-125` / `contract.ts:233-249`) — including
`path: null` while the scan runs (paths only exist after tree-build, `results.rs:48-50`); the
live path tree stays empty and the type tree populates live (`results.rs:434-463`). With 3.5's
cancelled-scan tree-build, terminal state carries paths as usual.

**C. Stage transitions.** Carried by the progress snapshot's `status`/`stage` fields (bypass
emission). No separate stage DTO — the UI already derives phase labels from `stage`
(`scanPhaseOf`, `contract.ts:161-165`). Failures ride `ScanState.failure` via the poll/invalidate
path (`dto.rs:85-103`; `queries/scan.ts:37-49`).

**D. Recovery stream (existing DTO, coalesced).** `RecoveryProgressEvent`
(`dto.rs:272-287`): `jobId, status, overallProgress, currentFile, currentFileProgress,
completedCount, failedCount, skippedCount, totalCount, throughputBytesPerSecond, verifying,
etaSeconds`. Changes: fill `currentFile` (today hardcoded `None`, `results.rs:904`), coalesce at
150–200 ms, and make the adapter's unsubscribe real (today `() => undefined`,
`tauri-connector.ts:282`).

### 3.7 Migration notes (implementation order, smallest-risk first)

1. Add the progress coalescer (Q2) inside `ScanJobHandle` — pure win, no contract change; the
   bridge test `scan_streams_monotonic_progress_and_completes`
   (`crates/diskwizard-ipc/tests/bridge.rs:52-82`) keeps passing (it asserts ≥ 2 events and
   monotonicity, both preserved; cadence assertions may be added).
2. Log (not swallow) channel send errors in `ChannelScanSink` (`commands.rs:26-33`).
3. Add `onScanNodes` + `ScanNodeBatch` to the contract and mock first (mock already batches
   conceptually — recovery "batches", `mock-connector.ts:980-983`), then the IPC batcher (Q1)
   and the tauri command; wire the UI store to merge by `firstIndex` and throttle live re-render
   to 200 ms (the reference's `FILES_REDRAW_MS`, REF-UX-STREAMING.md §2.2).
4. Cancel-path tree-build for partial sessions (3.5.4).
5. Recovery coalescer + `currentFile` + real unsubscribe.

---

### Appendix — claim provenance

- Code claims: `file:line` as cited; tree at commit `b2428d1` (files added in `49d18b4`).
- Tauri claims: v2.tauri.app pages + `tauri-v2.13.0` source (matches `Cargo.lock:3112-3114`),
  all fetched 2026-11-30; the docs state **no** numeric channel limits — the only numbers
  (8192 / 1024 thresholds, "2x"/"30%" throughput comments) are source comments, quoted as such.
- Estimates (flagged, verify at implementation): ResultNode serialized size 300–500 B;
  flush cost characterization of `Channel.send`.
- Carried over from REF-UX-STREAMING.md (session-5; reference repos not in this checkout, cited
  as the worklog's findings): sectorforge 200 ms engine throttle, 2000 rows/80 ms batching,
  200 ms redraw/200 ms debounce, flush-before-other-events ordering, halim end-of-scan
  delivery as the anti-pattern. All still coherent with the current tree; where the Tauri
  transport changes the trade-off (batch window 200 ms instead of 80 ms, 250 nodes instead of
  2000 rows) the reason is recorded in 3.2.
