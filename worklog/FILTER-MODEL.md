# FILTER-MODEL — DiskWizard Phase 0, Sheet F

Date: 2026-11-30. Scope: every filter the UI exposes, the connector contract DTO,
the server-side reality in `crates/diskwizard-ipc`, reference-product semantics,
and the filter model the core must support. All claims cite `file:line`
(repo-relative); anything not verifiable in the checkout is marked `unverified`.

---

## Part 1 — Every filter the UI exposes

### 1.0 Master table

| # | Filter | UI control (file:line) | DTO field (`ui/src/connector/contract.ts`) | Matching semantics as implemented/assumed | Natural SQL predicate + index | Status today |
|---|--------|------------------------|--------------------------------------------|------------------------------------------|-------------------------------|--------------|
| 1 | Search box | Toolbar input, commits on Enter — `ui/src/features/results-explorer/results-explorer.tsx:327-345` | `ResultsFilter.search` (contract.ts:276) | Case-insensitive substring over `name + " " + path`; empty/trim = no-op. UI placeholder says "Search by name" (en.ts:214) but backend also matches path | `lower(name) LIKE '%q%' OR lower(path) LIKE '%q%'` — needs FTS/trigram, plain btree useless | Core: yes (results.rs:153-157). Mid-scan: path is `None` (state.rs:814), so only name matches until tree-build |
| 2 | Category picker ("Type" popover) | Checkboxes, 8 categories — `ui/src/features/results-explorer/filter-bar.tsx:107-125` | `ResultsFilter.categories: FileCategoryId[] \| null` (contract.ts:277); null = no-op | Multi-select OR-within; AND against other fields. Directory nodes have `category: null` and never match | `category IN (...)` on `nodes.category` | Core: partial — engine produces only graphics/video/audio/document/archive/other (results.rs:20-29); `email` + `bookmarks` never produced → selecting only those yields empty |
| 3 | Custom extensions ("Custom" entry in Type popover, `*.doc; *.xlsx`) | Input + Apply — `ui/src/features/results-explorer/filter-bar.tsx:128-152` | `ResultsFilter.extensions: string[] \| null` (contract.ts:282) | UI splits on `/[;, ]+/` and strips leading `*`/`.` (filter-store.ts:150-157). Backend: case-insensitive extension equality, OR-within; nodes with **no** extension (directories, extension-less files) are excluded entirely | `extension IN (...) COLLATE NOCASE` on `nodes.extension` | Core: yes (results.rs:167-175). Mock is case-sensitive and strips only a leading dot (node-space.ts:529-532) — dialect mismatch |
| 4 | Date modified (presets + custom range) | Radio presets + two date inputs — `ui/src/features/results-explorer/filter-bar.tsx:168-223` | `ResultsFilter.dateFrom` / `dateTo` (ISO-8601, contract.ts:278-279) | Presets resolve client-side at commit: yesterday = now−1d, week = now−7d, month = now−30d; custom from = `T00:00:00`, to = `T23:59:59` — **inclusive both ends** (filter-store.ts:71-92). Backend compares at day granularity (approximate millis, results.rs:111-119); nodes with null modifiedAt count as 0 (fail `dateFrom`, pass `dateTo`) | `modified_at >= :from AND modified_at <= :to` on `nodes.modified_at` | Core: yes (results.rs:191-200) but the millis conversion is approximate — boundary drift of up to days across years |
| 5 | File size (presets + custom range) | Radio presets + MB min/max inputs — `ui/src/features/results-explorer/filter-bar.tsx:225-276` | `ResultsFilter.sizeMinBytes` / `sizeMaxBytes` (contract.ts:280-281) | Presets: tiny ≤512 KiB; small 512 KiB–1 MiB; medium 1–512 MiB; large 512 MiB–1 GiB; huge ≥1 GiB; custom ×1024² (filter-store.ts:94-121). **Inclusive bounds** on both ends | `size >= :min AND size <= :max` on `nodes.size` | Core: yes (results.rs:181-190) |
| 6 | "Existing files" toggle | Checkbox — `ui/src/features/results-explorer/filter-bar.tsx:40-50` | `ResultsFilter.origins: ResultOrigin[] \| null` (contract.ts:283); UI sends `['existing']` when checked, null otherwise (filter-store.ts:213) | OR-within; contract enum has 5 origins (`existing/deleted/raw/lost-path/unsaved`, contract.ts:231) but the core only ever produces `existing`/`deleted` (results.rs:88) | `(deleted = 0)` on `nodes.deleted` — origin is derived from the deleted flag | Core: yes for the only value the UI sends. No UI control exposes `deleted`/`raw`/`lost-path` as filter values |
| 7 | "Hide 0 KB files" toggle | Checkbox — `ui/src/features/results-explorer/filter-bar.tsx:52-62` | `ResultsFilter.hideEmptyFiles: boolean` (contract.ts:285) | Drops zero-**byte files** only; directories are never dropped (backend checks `kind == "file"`, results.rs:150-152) | `NOT (kind='file' AND size=0)` i.e. `size > 0 OR kind='directory'` | Core: yes (results.rs:150-152); mock equivalent (node-space.ts:514) |
| 8 | Tree-node scope (left tree selection) | Path/Type segmented + tree rows — `ui/src/features/results-explorer/results-explorer.tsx:359-381`; "Up one level" clears it (229-238) | `ResultsFilter.nodeId` + `treeMode` (contract.ts:274-275) | Core dialect: `dir:<path>` = subtree prefix scope (`p == scope OR p.starts_with(scope + "/")`), `cat:<category>` = category scope, anything else = exact node id (results.rs:127-149). Mock dialect is different: `root`, `d<N>`, `lost-paths`, `lost-root`, `lost-d<N>`, `recon-root`, `recon-d<N>`, `c<N>`, `ext:<cat>:<ext>` (node-space.ts:534-568) | Path scope: `path_hash`-keyed subtree (`path = :scope OR path LIKE :scope || '/%'`) or `parent_id` recursion; category scope: `category = :cat` | Core: path/type only. Mid-scan `path` is `None` (state.rs:814) so a `dir:` scope matches **nothing** during the live scan |
| 9 | Tree mode (path / type / raw) | Segmented offers only `path`/`type` — `ui/src/features/results-explorer/results-explorer.tsx:359-371` | `ResultTreeMode = 'path' \| 'type' \| 'raw'` (contract.ts:251); `ResultsFilter.treeMode` | Chooses which tree the left pane renders and the dialect of `nodeId`; `raw` renders a "Recovered by signature" group in the mock (node-space.ts:907-923) | n/a (tree shape) | Contract + mock support `raw`; the real backend returns an **empty page** for raw mode (results.rs:353-359) and no UI control currently switches to it (segmented shows only two options) |
| 10 | Sort controls | Column headers: Name / Date Modified / Type / Size / Condition — `ui/src/components/ui/virtual-file-list.tsx:221-261` | `queryResults(sort: {field: SortField, direction})`, `SortField = name\|modified\|type\|size\|confidence` (contract.ts:270, 314-319) | See Part 2 "Sort keys". Default `modified desc`; clicking a new column picks asc for name/type, desc otherwise (filter-store.ts:184-196) | `ORDER BY <key> <dir>, record_number` (stable tie-break) | Core: all five implemented (results.rs:214-242) |
| 11 | Pagination (infinite scroll) | Scroll near bottom loads next page — `ui/src/components/ui/virtual-file-list.tsx:157-174` | `queryResults(page: {offset, limit})`; page size 200 (`ui/src/queries/results.ts:11`) | Offset-based window over the filtered+sorted set | `LIMIT :limit OFFSET :offset` | Core: yes; limit clamped 1..=10 000 (results.rs:266) |
| 12 | Select-all (tri-state) — selection, not a filter, but feeds recover-all | Header checkbox — `ui/src/components/ui/virtual-file-list.tsx:191-219`, handler `ui/src/features/results-explorer/results-explorer.tsx:428-445` | `countResults(filter)` + `RecoverySelection {kind:'all', filter}` (contract.ts:321, 470-472) | Select-all captures a **filter snapshot** (`allFilter`) + count; per-row exclusions subtract (selection-store.ts:45-53, 68-71) | `SELECT count(*)` with the same predicates | Core: `count_results` yes (results.rs:282-292); recover-all resolves the filter server-side over files only (results.rs:573-585) |
| 13 | Filter visibility / reset | Filter toggle button — `results-explorer.tsx:308-326`; Reset — `filter-bar.tsx:64-69` | n/a (UI-local `filterBarOpen`) | Reset restores the initial filter state (filter-store.ts:160) | n/a | UI-only |
| 14 | Scan folder scope ("Specify a location") | Pre-scan path scope, not a results filter | `ScanParams.pathScope` (contract.ts:167-173) | Restricts the scanned corpus; the mock resolves it to a BFS dir mask applied to every query (`rt.scopeMask`, mock-connector.ts:656, node-space.ts:491-493) | n/a (scan-side) | **Gap**: core accepts `pathScope` (dto.rs:55) but never uses it — `run_scan` walks the whole MFT (state.rs:763-884 has no scope reference) |

No filter chips, saved views, or persisted filter presets exist anywhere in `ui/src`
(grep for "saved view/saved filter/filter preset" returns nothing). Preview pane
(`ui/src/features/preview/preview-pane.tsx`) exposes no filters. The dev-panel is
scenario control, not a filter surface.

### 1.1 Per-filter details worth citing precisely

**Search (1).** The UI keeps a draft (`search`) and a committed value
(`searchApplied`); commit happens on Enter only (results-explorer.tsx:331-338,
filter-store.ts:128) — the store comment says "debounced" (filter-store.ts:17-18)
but there is no timer. Core semantics: `hay = name + " " + path`, both sides
lowercased, `contains` (results.rs:153-157) — a substring over the concatenation,
so a query spanning the name/path boundary can match. Mock: filename only, via
`matchesSearch` (node-space.ts:348-363; alpha-only queries also match stem /
extension / `old`/`new` prefixes). The clear ("X") button resets both
(results-explorer.tsx:254-265).

**Categories (2).** UI list: graphics, video, audio, document, email, archive,
bookmarks, other (filter-bar.tsx:96-105). Engine categories are images/video/
audio/documents/archives/applications/no-extension/other
(crates/diskwizard-core/src/classify/mod.rs:5-23); the bridge maps them to the
contract ids (results.rs:20-29) — `email` and `bookmarks` have no source (the
mock registers pst/ost/eml/msg/mbox and url/webloc for them,
ui/src/connector/mock/fixtures.ts:59-60). Selecting only email or bookmarks on
the real backend yields an empty list — an honest-disable candidate.

**Extensions (3).** Directory nodes carry `extension: null` (results.rs:77-81)
and are dropped when the extensions filter is set (results.rs:167-175); same for
extension-less files. The reference's example `*.doc; *.xlsx` works because the
UI normalizes before sending (filter-store.ts:150-157).

**Dates (4).** `date_millis` approximates a year as 31,556,952 s and a month as
2,629,800 s (results.rs:111-119) — day-granularity filtering with real boundary
error across years. Both bounds inclusive (`< from` / `> to` reject,
results.rs:191-200). Nodes with `modified_at: null` (directories, untimed MFT
records) compare as 0: excluded by a `dateFrom`, included by a `dateTo`.

**Sizes (5).** Inclusive bounds (`< min` / `> max` reject, results.rs:181-190);
mock identical (node-space.ts:515-518).

**Origins (6).** The only UI-exposed origin control is the "Existing files"
checkbox. Two context-menu actions do origin-based **client-side selection**
over loaded rows only (not connector filters): "Select not-yet-recovered"
(`rows.filter((r) => r.origin !== 'existing')`, results-explorer.tsx:484-493) and
"Pick best copy of each" (smart select), which ranks by client-side
`CONFIDENCE_RANK` + non-existing preference over the loaded window
(results-explorer.tsx:55-61, 163-187). Both are selection conveniences, not
query filters, and both operate on the loaded page set only — a 1M-row
"select not-yet-recovered" via context menu is impossible today.

**Icon view cap (client-side filtering of the visible set).** Icon (tile) view
renders only the first 120 loaded rows (`rows.slice(0, 120)`,
virtual-file-list.tsx:428) — a UI-side cap, not a filter, but it hides rows the
user believes are listed.

**Live (mid-scan) application.** The results explorer is rendered during the
scan with `liveMode` (ui/src/features/scan-progress/scan-progress-page.tsx:133-141)
so every filter above applies mid-scan against the partial index. In the real
backend the DTO vector grows node-by-node (state.rs:808-824) and paths attach
only at tree-build (state.rs:861-882), so mid-scan: `dir:` scopes and path-part
search match nothing; the mock instead fakes a "visible fraction" that trims
totals and pages (mock-connector.ts:652-663).

---

## Part 2 — Server-side reality (`crates/diskwizard-ipc`)

### 2.1 Implemented parameters and the data they run over

`ResultsFilter` (dto.rs:148-162) accepts exactly: `nodeId`, `treeMode`, `search`,
`categories`, `dateFrom`, `dateTo`, `sizeMinBytes`, `sizeMaxBytes`, `extensions`,
`origins`, `hideEmptyFiles` — one-to-one with the UI contract. All matching is
`filter_matches` (results.rs:126-202): predicates AND-ed across fields, OR
within a multi-value field, `None`/empty = no-op (`search` trimmed; empty string
treated as None at results.rs:153).

Data structure: fully **in-memory**, per scan job —
`ScanJobHandle { nodes: Mutex<Vec<FileNode>>, dtos: Mutex<Vec<ResultNode>>,
paths: Mutex<BTreeMap<u64,String>>, index: Mutex<BTreeMap<String,usize>> }`
(state.rs:589-592). `query_results` **clones the whole dtos Vec under the mutex**
(results.rs:252-257), filters it, sorts, slices:

```
let dtos = job.dtos.lock()?.clone();           // full deep clone of N nodes
let matched: Vec<_> = dtos.filter(filter_matches).collect();
sort_nodes(&mut matched, sort);                 // O(N log N) every query
let nodes = matched.skip(offset).take(limit);   // limit clamped 1..=10_000
```

`count_results` re-runs the same full scan without the clone (results.rs:282-292).
`total` and `totalBytes` are computed over the entire filtered set each page
(results.rs:263-264), and `elapsedMs` is returned (results.rs:278).

**Complexity at 1M nodes:** every query is a full O(N) filter + O(N log N) sort
of a freshly cloned `Vec<ResultNode>` (each node carries a `BTreeMap` of ≥3
attribute strings, results.rs:51-68) under a lock that the scan thread also
takes per node (state.rs:809-824). The mock's typed-array design does the same
job in ~10–40 ms for 1.2 M records (node-space.ts:1-12) — the Rust bridge has
no equivalent index; it is the main scalability gap. This is exactly the
"nodes table" the Phase-0 SQL predicates are aimed at (columns: session id,
parent id, record number, name, path hash, size, timestamps, deleted flag,
category, extension, confidence grade).

### 2.2 Sort keys

All five UI columns are implemented (results.rs:214-242):
- `name` — lowercased name comparison
- `modified` — approximate day-millis, `None` sorts as 0
- `type` — **category then extension** (the UI column shows the extension only,
  virtual-file-list.tsx:375-377; the mock sorts by extension alone,
  node-space.ts:624-629 — three-way semantic divergence)
- `size` — raw bytes
- `confidence` — rank order excellent > good > fair > poor > unknown
  (`confidence_rank`, results.rs:204-212); the core never emits `excellent`
  (`confidence_grade` maps size 0 → poor, High → good, Medium → fair, Low →
  poor, results.rs:31-40) — only the mock does (node-space.ts:49-57)

Stability: explicit tie-break on `id` (the string `mft-<record>`,
results.rs:234-236) — note this is a **lexicographic** string compare, so
`mft-1000` sorts before `mft-999`; a numeric record-number tie-break would be
the honest fix. Default sort comes entirely from the client (`modified desc`,
filter-store.ts:184-186); the backend has no default and no multi-key sort
input (single `SortSpec {field, direction}`, dto.rs:164-169).

### 2.3 Pagination

Offset/limit only (`PageSpec`, dto.rs:171-176): the UI requests 200-row pages
(queries/results.ts:11) through an infinite query whose `getNextPageParam`
advances `offset += pageSize` while `offset < total` (queries/results.ts:49-52).
The backend clamps `offset` to `total` and `limit` to 1..=10 000
(results.rs:265-266). No keyset/cursor pagination exists. `countResults` is the
count-only mode (no pagination, same predicates). No separate totals query —
`total`/`totalBytes` ride along on every page (dto.rs:178-187).

### 2.4 Trees

`get_result_tree` (results.rs:341-361): `path` mode aggregates direct children
per path segment into a `BTreeMap`, capped at 500 children with
`parentHasMore` (results.rs:402-407, 428-431); only nodes with a path
participate (results.rs:374). `type` mode aggregates the eight contract
categories in one pass and **ignores** the `parentId` argument beyond echoing it
(results.rs:434-463) — there is no second extension level, whereas the mock
offers `ext:<cat>:<ext>` children (node-space.ts:868-905). `raw` mode returns an
honest empty page (results.rs:353-359). `pathScope` on scan start is accepted
but never applied by the engine (dto.rs:55 vs no use in state.rs).

### 2.5 Search (recap)

Server: case-insensitive substring over `name + " " + path` (results.rs:153-157);
during the scan path is `None` so it degrades to name-only. The UI's placeholder
("Search by name", en.ts:214) under-promises what the backend matches; the mock
implements name-only. A glob/wildcard dialect is offered nowhere.

---

## Part 3 — Reference-product semantics (documented?)

The reference product is EaseUS DRW, researched in `heicfast/easeus-drw-research`;
its UI semantics are captured in `ui/docs/`:

- `ui/docs/screen-manifest.md:65` documents the corpus filter bar exactly as
  implemented: Type popover with "8 categories from `FileFilter.xml` + `Custom`
  extension suffix input `*.doc; *.xlsx`", Date popover (`Any time`, `Since
  yesterday`, `Last 7 days`, `Last 30 days`, `Custom range…`), Size popover
  (`Any size`, `Under 512 KB`, `512 KB – 1 MB`, `1 – 512 MB`, `512 MB – 1 GB`,
  `Over 1 GB`, `Custom range…`), `Existing files` checkbox, `Hide 0 KB files`
  checkbox, `Reset` button. `ui/docs/screen-manifest.md:66-67` documents the
  three tree groups and the sortable columns.
- `ui/docs/EXPERIENCE-SPEC.md:69`: filter dropdowns are popovers under the
  filter bar (ATL35 §9). `EXPERIENCE-SPEC.md:99`: the reference applies filters
  on a background thread (`CSetFilterThread`) so the list never blocks (ART31).
  `EXPERIENCE-SPEC.md:144`: the filter bar is progressively disclosed behind
  the Filter button.
- **How the reference applies type filters during scanning is NOT documented**
  in this checkout beyond the `CSetFilterThread` note — no doc states whether
  EaseUS re-filters the streamed set incrementally or re-runs the filter per
  view. `unverified`.
- Sibling-product research exists in `worklog/REF-UX-STREAMING.md §4`
  (halim-recovery, sectorforge — not EaseUS): halim-recovery uses instant
  substring search over filename or original path (REF-UX-STREAMING.md:324-327)
  plus a natural-language smart filter (REF-UX-STREAMING.md:328-331);
  sectorforge switches to a flat "search mode" when any filter is active and
  searches a lazily lowercased name array, debounced 200 ms
  (REF-UX-STREAMING.md:345-351). Useful precedent, not the DRW corpus.
- `docs/ROADMAP.md:51-57` confirms the deep scan (raw-origin nodes, the `raw`
  tree branch) is a deferred scope — the connector already models it.

---

## Part 4 — The model the core must support

### 4.1 Complete filter definition (target)

Keep the wire shape (`ResultsFilter`, contract.ts:273-286 / dto.rs:148-162) and
make the semantics explicit and uniform:

- **Composition:** predicates AND across fields; OR within `categories`,
  `extensions`, `origins`; every `null`/empty field is a no-op. Sort composes as
  a single field + direction with a **numeric** record-number tie-break (fix the
  lexicographic `mft-` compare, results.rs:234-236). Pagination composes last:
  `LIMIT/OFFSET` over the sorted filtered set. Count-only mode = same
  predicates, no projection.
- **Bounds:** date and size ranges inclusive on both ends (matches both current
  implementations). Dates must be exact-epoch comparisons, not the approximate
  `date_millis` (results.rs:111-119). Missing timestamps need an explicit policy
  (today: null < dateFrom, null ≤ dateTo).
- **Search:** case-insensitive substring over name and path, over the
  concatenation or as two predicates; state which. Mid-scan it degrades to
  name-only — that is acceptable and should be documented, not fixed by
  fabricating paths.
- **Extension/category semantics:** case-insensitive extension equality;
  document that no-extension nodes are excluded by an extensions filter;
  document that `email`/`bookmarks` categories are unpopulated until the
  classifier grows them.
- **Tree scoping:** one `nodeId` dialect per `treeMode`, shared by mock and
  core (today they differ — results.rs:127-149 vs node-space.ts:534-568). For a
  nodes table, `dir:` scopes become `path = :scope OR path LIKE :scope || '/%'`
  with a `path_hash` prefix index, or recursion on `parent_id`.

### 4.2 SQL pushdown (nodes table)

With columns (session id, parent id, record number, name, path hash, size,
timestamps, deleted flag, category, extension, confidence grade):

| Field | Predicate | Index |
|-------|-----------|-------|
| session | `session_id = :sid` | partition/primary key prefix |
| nodeId (path scope) | `path = :scope OR path LIKE :scope || '/%'` | `path_hash` btree |
| nodeId (category scope) | `category = :cat` | `category` btree |
| search | `name LIKE :q OR path LIKE :q` (NOCASE) | FTS5 / trigram on name, path |
| categories | `category IN (...)` | `category` |
| extensions | `extension IN (...)` (NOCASE) | `extension` |
| dateFrom/dateTo | `modified_at BETWEEN :from AND :to` | `modified_at` |
| sizeMin/Max | `size BETWEEN :min AND :max` | `size` |
| origins | `deleted IN (0/1…)` per selected origins | `deleted` (or partial index) |
| hideEmptyFiles | `size > 0 OR kind <> 'file'` | covered by `size` |
| sort | `ORDER BY <key> <dir>, record_number` | per-column index or covering index per common sort |

### 4.3 Saved-filter representation (per session, reloadable)

Nothing persists filters today: sessions store nodes + paths only
(`SessionFile`, state.rs:567-574; save/load at state.rs:445-510). Recommended
shape: persist the **UI-level** filter (presets + raw custom values), not the
resolved bounds — `dateRangeOf` bakes `Date.now()` into `dateFrom` at commit
(filter-store.ts:76-83), so storing resolved ISO bounds would silently shift
"last 7 days" on reload. A saved filter is therefore:

```
{ treeMode, nodeId, search, categories[], extensionInput/extensions[],
  datePreset + dateFrom/dateTo (yyyy-MM-dd), sizePreset + sizeMin/sizeMax (MB),
  existingOnly, hideEmptyFiles, sort {field, direction} }
```

keyed by session id and re-resolved through `resolveFilter()` on load, so a
reloaded session reproduces the same view. (The filter-store already keeps all
of this state in one serializable object, filter-store.ts:13-32.)

### 4.4 Real-time application mid-scan

Changing a filter mid-scan must not rescan. Today that already holds by
accident: queries re-run `filter_matches` over the growing `dtos` Vec
(state.rs:808-824) on every call, so a filter change is just a new query. What
must be preserved when moving to a nodes table: each `on_node` insert lands as
a row (indexed), and queries are plain SELECTs — no snapshot rebuild per
filter change, no requirement that the scan finish. Two mid-scan caveats to
keep honest: (a) `path` is unknown until tree-build, so `dir:` scopes and
path search legitimately match nothing mid-scan (state.rs:814 vs 861-882); the
UI's select-all count and recover-all sizing must therefore also treat mid-scan
counts as provisional; (b) the mock's visible-fraction trimming
(mock-connector.ts:652-663) is mock-only behavior — the real backend shows the
true partial set.

### 4.5 Honest-disable list (offered today, no core backing — disable or empty-state, never fake)

1. **Raw tree mode / `raw` origin / `lost-path` / `unsaved` origins** — contract
   (contract.ts:231, 251) and mock offer them; the core produces none (raw tree
   returns an empty page, results.rs:353-359; deep scan deferred,
   docs/ROADMAP.md:51-57). The `raw` tab should be hidden or rendered with an
   explicit "requires deep scan" empty state.
2. **`email` and `bookmarks` categories** — UI checkboxes exist
   (filter-bar.tsx:96-105) but the engine maps those files to `other`
   (classify/mod.rs:5-23; results.rs:20-29). Disable until the classifier grows
   them, or the pickers will return empty lists.
3. **`excellent` confidence grade** — sort/filter/display vocabulary includes
   it; the core never emits it (results.rs:31-40). Harmless, but the UI should
   not promise it.
4. **`pathScope` scan restriction** — accepted in `ScanParams` (contract.ts:167-173,
   dto.rs:55) but ignored by the engine scan; the mock honors it. Either
   implement or hide the folder-scoped scan entry point.
5. **Thumbnails** — `thumbnailAvailable` is hardcoded false (results.rs:90);
   the icon tile view will never show real thumbnails against the core
   (getThumbnail returns null in the Tauri connector, tauri-connector.ts:226).
6. **Client-side "select not-yet-recovered" / "pick best copy"** over loaded
   rows only (results-explorer.tsx:163-187, 484-493) — these silently ignore
   unloaded pages; against the "core is the source of truth" principle and worth
   either promoting to connector queries or capping honestly.
7. **Icon view 120-row cap** (virtual-file-list.tsx:428) — silent client-side
   truncation of the visible set; should be a stated page cap.
