# REF-UX-STREAMING — UI behavior, streaming/progress models, and ddrescue-style imaging in two reference repos

Phase-0 study for DiskWizard (Rust core + Tauri 2 React UI). Agent D. Read-only analysis of two local
reference repos. All quotes are verbatim from the cited files.

---

## 0. Repository identity

### 0.1 halim-recovery (htoklu/halim-recovery)

- **Language / LOC**: C# / .NET (WPF app + CLI + core library). `src/**/*.cs` = **3,818 LOC**;
  including `.xaml` = 4,832. Largest files: `FormatSpecs.cs` 389, `MainViewModel.cs` 387,
  `Fat32Scanner.cs` 315, `ExFatScanner.cs` 296, `NtfsScanner.cs` 210.
- **License**: MIT ("Copyright (c) 2026 Halim Toklu", `LICENSE`).
- **Last commit**: **2026-08-13** — `3b5d66d` "Add prominent Download links to the README pointing
  at the v0.5.1 release." (read-only `git log`).
- **What it is**: A free Windows 10/11 deleted-file recovery app (v0.5.1). It opens a raw volume
  read-only (`\\.\X:`), then either Quick Scans filesystem metadata (NTFS $MFT deleted records,
  FAT32/exFAT deleted directory entries — recovering original names/paths/sizes/dates) or Deep
  Scans by signature carving (12 formats, structure-validated, not header-only). Every result gets
  an evidence-based GREEN/YELLOW/RED health score; files can be previewed (image/text/DOCX/PDF
  info) and recovered to a safe destination with path sanitizing, SHA-256 hashing and a per-session
  JSON+text report. WPF MVVM (CommunityToolkit.Mvvm), one window, plus a `HalimRecoveryCli.exe`
  for scripting. No imaging; no GPU.

### 0.2 sectorforge (terraseraph/sectorforge)

- **Language / LOC**: Rust core (`crates/sf-core`), Rust CLI (`crates/sf-cli`), Tauri 2 GUI
  (`gui/src-tauri` Rust + `gui/src` TypeScript/React + Zustand + tanstack-virtual). Code
  (`*.rs` + `*.ts` + `*.tsx`) = **18,950 LOC**. Largest: `carve/formats.rs` 1,866,
  `sf-cli/src/recover.rs` 345, `gui/src-tauri/src/cli.rs` 797 and `lib.rs` 737,
  `partitions.rs` 700, `mapfile.rs` 443, `imager.rs` 440.
- **License**: MIT ("Copyright (c) 2026 terra seraph", `LICENSE`).
- **Last commit**: **2026-11-03** — `b292a29` "README: latest download links at the top"
  (read-only `git log`).
- **What it is**: A cross-platform (Windows/Linux) rescue-the-drive-then-recover suite in the
  spirit of "ddrescue, TestDisk/PhotoRec, DMDE and R-Studio behind an interface that explains what
  it is doing and why" (README). Flow: list drives → image a failing drive sector-by-sector with
  a ddrescue-compatible mapfile (two-pass: fast copy skipping damage, then binary-split retry) →
  find partitions (table + deep signature scan) → browse/extract files including deleted ones
  (NTFS/FAT12-32/exFAT/ext) or carve ~95 types when no filesystem → verify via SHA-256.
  Architecture: the GUI **never links sf-core**; it spawns `sf-cli` as a child process and speaks a
  versioned NDJSON protocol ("contract v2", `docs/cli-contract.md`). On Windows the engine is
  embedded in the GUI exe (which re-runs *itself* with arg `sf-cli`); on Linux `sf-cli` is a static
  sidecar run as root via `pkexec`.

**Mock/simulation status of both repos** (explicit): everything described below is real engine
behavior. The only simulated components are test-support: sectorforge's `FakeBlockDevice`
("An in-memory `BlockDevice` for tests ... ranges that always fail as if they were bad sectors",
`crates/sf-core/src/block_device.rs:31-36`, error text "simulated bad sector" at :88) is used only
in `#[cfg(test)]` tests of `imager.rs`/`reader.rs`/`block_device.rs`; `gui/src-tauri/src/devbridge.rs`
is a `#[cfg(debug_assertions)]`-only bridge for running the UI in a browser tab during development;
`gui/fixtures/*.ndjson` and `docs/contract-samples/` are recorded CLI output used as parse fixtures
(some hand-written, `real_*` ones captured from the actual binary). halim's
`Core/TestSupport/SampleFiles.cs` generates on-disk test corpora for benchmarks (`testlab/`,
"42/42 exact quick scan" commit). Neither repo mocks scanning, imaging, or recovery in the
shipped product.

---

## 1. UI behavior & scan flow

### 1.1 halim-recovery (WPF, single window, two "screens" toggled by visibility)

User-facing steps (all in `src/HalimRecovery.App/MainWindow.xaml` + `ViewModels/MainViewModel.cs`):

1. **Home / device select** — numbered prompt "1. Select the drive your files were deleted from"
   with a volume `ComboBox` (drive letter + label + filesystem) and a ⟳ refresh button
   (`MainWindow.xaml:28-44`). Volumes come from `DiskEnumerator.GetVolumes()`; the default
   selection prefers a non-`C:` volume (`MainViewModel.cs:53-55`). An **SSD/TRIM warning** is
   shown inline when the host disk is an SSD: "Because of TRIM, Windows may have already erased
   the data of deleted files — some files may be impossible to recover, by any tool."
   (`MainWindow.xaml:46-51`).
2. **Scan type** — "2. Choose a scan type": three buttons *Quick Scan* ("Deleted file records
   (fast)"), *Deep Scan* ("Signature search (thorough)"), *Disk Image* ("Planned" — see §6)
   (`MainWindow.xaml:53-74`). Both scan buttons are disabled while scanning
   (`CanStartScan() => !IsScanning && SelectedVolume != null`, `MainViewModel.cs:79`).
3. **Results screen appears at scan START, not end** — `IsHomeVisible = false;
   IsResultsVisible = true;` happens in `RunScanAsync` before the scan begins
   (`MainViewModel.cs:95-96`), so the user immediately sees the header ("Quick Scan — E:"), a
   progress card, and an empty grid that fills with a status line ("N files found" ticks live via
   the progress callback). While scanning, header buttons **Cancel** and **Pause / Resume** are
   visible (`MainWindow.xaml:98-101`); pause flips `ScanPhase` to "Paused"/"Resumed" through a
   cooperative `PauseToken` (`MainViewModel.cs:158-164`).
4. **Results view** — one virtualized flat `DataGrid` (`EnableRowVirtualization="True"`,
   `VirtualizingPanel.VirtualizationMode="Recycling"`, `MainWindow.xaml:154-156`) with columns:
   *File Name, Original Path, Size, Type, Date, Health, Conf., Found by*. The Health column is a
   colored dot (green `37C871` / yellow `E8B33C` / red `E05B5B`) + word (High/Partial/Low), with
   the full evidence list as a tooltip (`FileItemVm.cs:18-30`, `MainWindow.xaml:163-172`). **There
   is no tree view** — results are a flat list, sorted by confidence descending when the scan
   finishes (`Results.OrderByDescending(f => f.Confidence)`, `MainViewModel.cs:121`).
5. **Preview pane** (right, 330 px) — selected file shows an image preview
   (`DecodePixelWidth = 480`), text/metadata preview, and "Health details" notes
   (`MainViewModel.cs:248-296`, `MainWindow.xaml:178-192`). Preview is async and guards against
   stale selection (`if (SelectedFile != vm) return; // stale`, `MainViewModel.cs:264`).
6. **Recover** — "Recover Selected…" opens an `OpenFolderDialog` titled "Choose a destination
   folder (use a DIFFERENT drive whenever possible)" (`MainViewModel.cs:311-314`); destination on
   the source volume is **blocked**, same-physical-disk requires an explicit Yes/No warning, then
   a final confirm dialog (SOURCE/DESTINATION/FILES) before recovery runs
   (`RecoveryEngine.CheckDestination`, `MainViewModel.cs:318-332`, `RecoveryEngine.cs:24-37`).
   A per-file progress card doubles as the recovery progress bar; at the end a summary dialog
   offers to open the destination folder, and a text+JSON report with SHA-256 hashes is written
   (`MainViewModel.cs:353-361`).

Other screens: none. Errors are surfaced as status text + modal boxes keyed to cause:
`UnauthorizedAccessException` → "Administrator rights required" box; `NotSupportedException`
(for quick scan on an unsupported filesystem) → "Unsupported filesystem" box
(`MainViewModel.cs:127-146`).

### 1.2 sectorforge (Tauri 2 + React, multi-screen router)

Screens (`gui/src/screens/`): **Home** (every drive with partitions and a flag on drives that
returned read errors — fed by a startup *survey* job, see §2.2), **Drives/DriveInspector**
(model, serial, size, sector size, connection, system-drive flag), **Image** (`ImageScreen.tsx`),
**Partitions** (`PartitionsScreen.tsx`, table + deep signature scan), **Recover**
(`recover/RecoverScreen.tsx` with **Files** and **Carve** tabs + Extract panel), **Verify**
(SHA-256 of image or drive), and a **Console** (Ctrl+\`) that shows "Every `sf-cli` command the app
ran and what it printed" — a transparency device: the UI *always* echoes the exact underlying CLI
command (`sf-cmd` event, `gui/src-tauri/src/lib.rs:64`).

Flow for imaging (`ImageScreen.tsx`): source DrivePicker or path (`\\.\PhysicalDrive1` =
hardware, any other path = image file), destination file, map file (auto-suggested from the dest
name), "Retry bad areas only" checkbox, Advanced panel with four one-click **presets**
(`store/image.ts:53-78`):

| Preset | chunk | skip | retries | timeout |
|---|---|---|---|---|
| Healthy drive | 4 MiB | 4 MiB | 1 | 10 s |
| Some bad sectors (default) | 1 MiB | 1 MiB | 3 | 10 s |
| Badly damaged | 64 KiB | 16 MiB | 1 | 5 s |
| Thorough | 128 KiB | 1 MiB | 8 | 30 s |

The screen also *explains the algorithm in advance* — a "What happens when you press Start" panel
lists "Pass 1, fast copy. Reads big chunks and jumps past anything slow or unreadable... Pass 2,
retry... sector by sector, up to the retry limit" (`ImageScreen.tsx:108-121`). A **system-drive
guard** requires ticking "I understand, and I want to image the system drive anyway" before
imaging the OS disk (`ImageScreen.tsx:143-161`); imaging the source drive of the destination is
refused by the engine (`v2_image_refusal` fixture: error "…different drive").

Flow for recovery: pick partition (`PartitionPicker`, deep-scan results included) → **List files**
with optional "Only list deleted files (quicker on very large volumes)" server-side flag
(`FilesTab.tsx:54-56`) → browse tree / filter → tick files or folders → **Extract selected** to
another drive ("Selecting a folder extracts everything inside it", `FilesTab.tsx:149`). The Files
tab also explains filesystem limits honestly: "FAT keeps no map of a deleted file's pieces, so
deleted FAT files are read as one piece, and ext3/ext4 usually wipe where a deleted file was"
(`FilesTab.tsx:33-38`).

Screen plumbing detail worth copying: every long job sets the `running` state **before** invoking
the command, "because sf-cli events can arrive before invoke() resolves, and roll it back if the
invoke is rejected" (`store/actions.ts:1-3`); a `begin()` guard refuses a second concurrent job
("Wait for the current image job to finish, or stop it first.", `actions.ts:21-29`).

---

## 2. Real-time streaming cadence (exact constants)

### 2.1 halim-recovery — progress streamed, results delivered ONCE at the end

- **Results are NOT streamed.** `QuickScanAsync`/`DeepScanAsync` return a complete
  `List<RecoverableFile>`; only then does the UI populate: `foreach (var f in files.OrderByDescending(f => f.Confidence)) Results.Add(new FileItemVm(f));`
  (`MainViewModel.cs:121-122`). During the scan the grid stays empty; the user sees only the
  live "files found" count in the progress card. **This is the single biggest UX gap versus
  sectorforge and the pattern DiskWizard should not copy.**
- **Progress channel**: `IProgress<ScanProgress>` (a value snapshot, not a channel); the WPF
  `Progress<T>` posts callbacks to the UI SynchronizationContext.
- **Deep scan cadence — every 64 MiB scanned** (8 MiB read chunks):
  `if (pos - lastReport >= (64 << 20) || pos >= volumeLength)` (`Core/Carving/DeepScanner.cs:91`,
  with `private const int ChunkSize = 8 << 20; // 8 MiB` at :17 and `long lastReport = 0` at :43).
  The report carries `{Phase, BytesProcessed, BytesTotal, FilesFound, Elapsed}`.
- **NTFS quick scan cadence — every ~1 MiB MFT chunk, unthrottled**: `progress?.Report(...)` runs
  after every chunk read (`Core/FileSystems/Ntfs/NtfsScanner.cs:82-89`, chunk =
  `Math.Max(recSize, 1 << 20)` record-aligned at :53). Progress is over MFT bytes
  (`BytesTotal = mftBytes`), not the volume.
- **FAT32/exFAT cadence — one report per deleted file found**, with `BytesTotal = 0` so the bar
  goes indeterminate: `progress?.Report(new ScanProgress { Phase = "Scanning directories",
  BytesProcessed = results.Count, BytesTotal = 0, FilesFound = results.Count, ... }`
  (`Core/FileSystems/Fat32/Fat32Scanner.cs:164-171`; same shape in
  `Core/FileSystems/ExFat/ExFatScanner.cs:265-269`).
- **Recovery cadence — one report per file** (`Core/Recovery/RecoveryEngine.cs:75-82`).
- The CLI does the same thing with a carriage-return single line:
  `Console.Write($"\r{p.Phase}: {p.Percent:F1}% | {p.FilesFound} files | {p.Speed / (1 << 20):F0} MiB/s | elapsed {p.Elapsed:mm\\:ss}   ")`
  (`Cli/Program.cs:78`).

### 2.2 sectorforge — a three-layer pipeline with a different constant at each layer

Layer 1, **engine → CLI**: the imager calls `on_progress(Progress)` after every chunk, but the CLI
emits NDJSON only every **200 ms** (plus always at completion), via a `Throttle`:

```rust
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);   // crates/sf-cli/src/lib.rs:24
fn ready(&mut self) -> bool {
    if self.last.is_some_and(|t| t.elapsed() < PROGRESS_INTERVAL) { return false; }
    self.last = Some(Instant::now());
    true
}                                                                  // lib.rs:211-217
```

Call sites all follow the same idiom `if done == total || throttle.ready()` (scan
`lib.rs:620`, hash `lib.rs:563`, carve `recover.rs:130`, files-index `recover.rs:206`, extract
`recover.rs:331`, imaging `lib.rs:469-474` — the latter throttles inside the `on_progress`
closure itself). A final unthrottled report is always sent after each pass
(`report_progress(out, pass, imager.progress());` `lib.rs:480`).

Layer 2, **CLI process → GUI (Rust side)**: events are parsed per NDJSON line; *file-listing*
events (which "can number in the millions") are accumulated and flushed in **batches of up to 2000
rows or every 80 ms**, whichever comes first:

```rust
/// `file` events can number in the millions; they go to the UI in batches.
const BATCH_MAX: usize = 2000;
const BATCH_EVERY: Duration = Duration::from_millis(80);   // gui/src-tauri/src/lib.rs:49-51
```

```rust
Event::File(f) => {
    b.rows.push(f);
    if b.rows.len() >= BATCH_MAX || b.last_flush.elapsed() >= BATCH_EVERY {
        flush(&a, &jn, &mut b);
    }
}
// Anything else: send pending files first so the UI sees events in order.
other => { flush(...); a.emit("sf-event", ...); }          // lib.rs:78-89
```

Ordering guarantee: any non-file event **flushes the pending batch first** (`lib.rs:84-87`), so a
`done` event can never overtake its files. On exit the final flush runs before `sf-exit`
(`lib.rs:94-100`).

Layer 3, **GUI Rust → React → DOM**: three independent throttles —

- Tauri event names: `sf-cmd` (command echo), `sf-files` (batched file rows), `sf-event` (all other
  events), `sf-log` (stderr lines), `sf-exit` (job outcome with exit code + stderr tail) —
  `lib.rs:64-100`.
- **DOM redraw throttle: 200 ms** — file batches mutate a column-oriented store, and a version
  counter is bumped at most every 200 ms so React re-renders at a bounded rate:
  `const FILES_REDRAW_MS = 200;` with comment "The file list grows by thousands of rows per
  second; redraw at most every FILES_REDRAW_MS" (`gui/src/store/events.ts:11-23`).
- **Search box debounce: 200 ms** (`const SEARCH_DEBOUNCE_MS = 200`, `FileBrowser.tsx:10`,
  applied at :141-144).
- **Map/health-map polling: every 1000 ms** while an image job runs — the health map is *not* fed
  by the progress events but by a 1 Hz poll of `sf-cli status --map M`:
  `pollTimer = setInterval(() => void pollStatus(), 1000);` (`store/actions.ts:161`, polling
  stopped at job exit and one last poll taken, `events.ts:228-230`).

Also notable: during a run there are two progress surfaces on purpose — the coarse event stream
(rescued/bad/pending byte totals, 200 ms) for the numbers, and the 1 Hz `status` snapshot for the
map geometry. Cancellation is *killing the child process* (`stop_job` → `child.kill()`,
`gui/src-tauri/src/cli.rs:468-473`), which is safe because the engine checkpoints the map at least
every 5 s (§6).

Startup **survey**: one background job quick-scans every drive's partition table in parallel, one
thread per drive "so a slow or failing drive delays only its own result. Never fails as a whole"
(`sf-cli/src/lib.rs:511-535`); each result arrives as its own `survey_result`/`survey_error`
event. It has its own job slot "so it never blocks a job the user starts" (`lib.rs:162-171`).

---

## 3. Progress model

### 3.1 halim-recovery — one snapshot type, monotonic by construction, no stage weighting

`ScanProgress` (`Core/Models/ScanProgress.cs`) is a value snapshot:
- `Percent => BytesTotal > 0 ? Math.Min(100.0, 100.0 * BytesProcessed / BytesTotal) : 0` (:12) —
  clamped, monotonic because `BytesProcessed` only grows; **0 when total is unknown** and the UI
  switches the bar to indeterminate on exactly that condition:
  `ScanIndeterminate = p.BytesTotal <= 0;` (`MainViewModel.cs:106`).
- Speed needs at least half a second of data before it is shown:
  `Speed => Elapsed.TotalSeconds > 0.5 ? BytesProcessed / Elapsed.TotalSeconds : 0` (:15).
- ETA is (total−processed)/speed and is **suppressed when implausible**:
  `remaining is >= 0 and < 30 * 24 * 3600 ? TimeSpan.FromSeconds(remaining) : null` (:17-24); the
  UI prints "—" for null.
- Stages are just strings on the snapshot ("Analyzing MFT", "Deep scan (signature carving)",
  "Recovering <file>"); there is **no weighted multi-stage percentage** — each phase has its own
  denominator (MFT bytes for quick scan, volume bytes for deep scan, sum of file sizes for
  recovery). Quick+deep are never combined into one number; they are alternative modes.
- Cancellation: `ct.ThrowIfCancellationRequested()` at every chunk / MFT record / recovered file
  (`DeepScanner.cs:50`, `NtfsScanner.cs:60,97`, `RecoveryEngine.cs:61,113`); the UI catches
  `OperationCanceledException` and shows "Scan cancelled." Pause is a separate cooperative
  `PauseToken` (ManualResetEventSlim) checked as `pause?.WaitIfPaused(ct)` per chunk
  (`Core/Scanning/PauseToken.cs`, `DeepScanner.cs:51`) — pause and cancel are distinct mechanisms.

### 3.2 sectorforge — per-job progress tuples + map-derived percentages; pause = kill + resume

- No single global percent either. Each job emits its own progress events over its own denominator
  (`gui/src-tauri/src/cli.rs:104-156`): imaging `Progress {pass, current_pos, bytes_total,
  bytes_rescued, bytes_bad, bytes_pending}`; scan `ScanProgress{bytes_scanned, bytes_total}`;
  files `FilesProgress{records_read, records_total}` (MFT records, not bytes); extract
  `ExtractProgress{files_done, files_total, bytes_done, bytes_total}`; carve
  `CarveProgress{bytes_scanned, bytes_total, files_found}`; hash `HashProgress{bytes_done,
  bytes_total}`.
- Imaging progress is **derived from the mapfile**, not from a counter — `Progress` is computed by
  summing block statuses: `bytes_rescued = map.bytes_with_status(Status::Finished)`, `bytes_bad =
  ... BadSector`, `bytes_pending = total - rescued - bad` (`crates/sf-core/src/imager.rs:115-126`).
  So the same numbers a resumed run reports are identical to what the final map says.
- Stage model for imaging = pass events: `pass_start {pass: 1, name: "copy"}` / `pass_complete`,
  then pass 2 `"retry"` (or only pass 2 with `--retry-only`, `sf-cli/src/lib.rs:463`). The UI shows
  the pass as a tile ("Current pass: 1: copy") and a human sentence: "Pass 1: copying quickly,
  skipping past damaged areas to come back to later." (`store/events.ts:75-81`).
- Percent display is computed client-side and only for the rescued tile, with 2 decimals:
  `` rescued: `${((rescued / total) * 100).toFixed(2)}%` `` (`store/image.ts:88-94`). There is no
  fake ETA anywhere — the UI never extrapolates; it shows bytes done of total.
- **Cancellation / pause**: the GUI "pauses a run by killing the process. The CLI checkpoints the
  mapfile at least every 5 seconds and at the end of each pass, so re-running the same `image`
  command resumes from the last checkpoint with no loss beyond those few seconds"
  (`docs/cli-contract.md`, "Stopping" rule). The exit handler distinguishes outcomes by exit code:
  `code === 0 ? "done" : code === null ? "stopped" : "error"` (`events.ts:212`), and a killed job
  reports "Paused. The map was saved; press Resume to continue." (`events.ts:230`).
- Long numberless steps use a dedicated `phase` event: "says, in plain English, what the CLI is
  doing during a step that has no progress numbers (opening a volume, preallocating a file)"
  (`docs/cli-contract.md`; e.g. `phase("Setting aside 1.8 TiB for the destination image")`,
  `sf-cli/src/lib.rs:446`) — shown as the activity line, never a fake percentage.

---

## 4. Result tree & filters

### 4.1 halim-recovery — flat grid + three filter mechanisms

- No parent/child tree. The original path is reconstructed (see §5) and shown as a flat column.
- Filter combo: `["All", "Images", "Videos", "Documents", "Audio", "Archives", "High Confidence",
  "Partial", "Corrupted"]` (`MainViewModel.cs:188-189`) — the last three map to the health
  levels, so "deleted-only" is implicit (quick scan finds only deleted files).
- Instant-as-you-type substring search over filename or original path:
  `!f.FileName.Contains(SearchText, ...) && !f.OriginalPath.Contains(SearchText, ...)` with
  `UpdateSourceTrigger=PropertyChanged` and `ResultsView.Refresh()` on every change
  (`MainViewModel.cs:234-236`).
- A separate **natural-language smart filter**: `NaturalQueryParser.Parse` turns queries like
  "tatil fotoğrafları geçen ay" or "invoice PDFs from 2025" into an offline `FileFilter`
  (rule-based, "works without any cloud or AI service", README; applied on Enter or the Smart
  Filter button, `MainViewModel.cs:200-214`).
- DataGrid virtualization is the only scalability mechanism (row virtualization + recycling);
  filtering runs over an in-memory `ObservableCollection` of wrapper objects.

### 4.2 sectorforge — column-oriented store, breadcrumbs + flat search, virtual list

- **FileStore** (`gui/src/lib/filestore.ts:73-179`) is built for "very large listings (a million+
  entries): no per-file object and no per-file path string; each file keeps its name plus an index
  into a shared list of folder paths." Arrays: `ids, names, dirOf, flags (F_DIR|F_DELETED), recov,
  sizes, modified`. Parent/child is reconstructed from the server-sent `path` (or `parent_id`)
  by `splitPath`/`dirIndex`; entries whose parent chain is broken (`path: null`) go to a
  pseudo-folder `ORPHANS = ":orphans:"` (:4) surfaced as an "Orphaned files (N)" crumb.
- Navigation = **breadcrumbs** (`crumbs()`, :57-66) through real folders; per-folder listings are
  cached and invalidated only when the folder grows (`sortList` keyed on length, :144-152).
- Filters (`Filter {deletedOnly, recoverableOnly, text, kinds}`, :36): "Deleted only",
  "Recoverable only", name search, and six type groups (Images/Documents/Audio/Video/Archives/
  Other via an extension map, :20-26). When any filter is active the UI switches to **flat mode**:
  `files.search(filter)` scans the whole volume and rows show an "in /folder" link that jumps back
  to folder mode (`FileBrowser.tsx:36-44, 201-213`).
- Search across the whole volume is incremental over a lowercased-name array built lazily
  (`filestore.ts:165-178`), debounced 200 ms.
- Rows render in a `VirtualList` (tanstack-virtual, fixed `ROW_H = 30`, `overscan: 12`,
  "A fixed-row-height list that stays smooth with millions of rows", `components/VirtualList.tsx`).
- Columns: checkbox, Name, Type (extension uppercased), Modified (UTC), Size, State ("Deleted"
  amber badge), Recoverable (green "Fully recoverable" / amber "Partly recoverable" / red "Not
  recoverable" badges, `FileBrowser.tsx:12-16`). Sorting is client-side with sensible defaults:
  "Size and date read best biggest/newest first; name and type A to Z" (`FIRST_DESC`,
  `FileBrowser.tsx:22`).
- Selection is a `Set` of store indexes with a version counter; a summary bar shows totals
  ("3 selected (2 folders, plus everything inside), 1.2 GB") and a "select everything shown"
  checkbox selects the whole filtered view (`FileBrowser.tsx:49-56, 225-245`). Extract takes ids
  (folder ids expand server-side), sent on the command line up to **200 ids** and via a temp file
  beyond that ("Windows limits command lines to ~32k characters", `gui/src-tauri/src/lib.rs:243-269`).

---

## 5. Deleted-only reconstruction & confidence grading

### 5.1 halim-recovery — quick scan IS deleted-only; evidence-weighted 0-100 score

- NTFS: pass 1 streams the whole $MFT collecting a `names[record] = (name, parent)` map and every
  deleted record (`!rec.InUse && !rec.IsDirectory && rec.BaseRecordNumber == 0 && rec.HasData`,
  `NtfsScanner.cs:75-77`); pass 2 rebuilds the original path by walking parent references up to
  root record 5, with a 64-hop guard and a `\?\` prefix when the chain is broken
  (`BuildPath`, `NtfsScanner.cs:196-209`). It then loads **$Bitmap** (MFT record 6, one bit per
  cluster) and computes `OverwrittenFraction` = fraction of the file's clusters currently marked
  allocated ("i.e. reused by other data (its content there is gone)", `NtfsScanner.cs:179-194`).
- FAT32: the FAT chain is zeroed on delete, so the layout is *assumed contiguous* and flagged in
  the notes: "FAT32: cluster chain lost on delete; contiguous layout assumed"
  (`Fat32Scanner.cs:154-158` area). Live-looking directory entries whose first cluster is free
  are treated as *orphaned deleted directory trees* and walked as deleted
  ("an orphaned directory (deleted tree whose entry update never hit disk)",
  `Fat32Scanner.cs:130-137`). exFAT honors the `NoFatChain` bit for exact layouts
  ("exFAT: NoFatChain set — file was stored contiguously (exact layout known)", `ExFatScanner.cs`).
- **Health score** (`Core/Health/HealthScorer.cs:16-86`) is strictly evidence-based and
  documented as such: "No invented percentages: every point of the score maps to a concrete
  check."
  - Evidence 1, cluster reuse — **55% weight**: `score = (int)(55 * (1 - reuse))`; unknown
    allocation state scores 25 and notes "Cluster allocation state unknown".
  - Evidence 2, structural validation of actual bytes — **35% weight**: Valid +35, HeaderOnly +15,
    Mismatch +0, NotApplicable (no validator for the type) +18 "neutral, do not punish or reward".
  - Evidence 3, layout certainty — **10% weight**: resident data (inside the MFT record) +10
    "exact recovery"; contiguous-assumption +3; fragmented +6 with a note.
  - Mapping: `>= 75 GREEN, >= 40 YELLOW, else RED`; and `reuse >= 0.99` **forces RED with
    confidence capped at 10** regardless of other evidence (:81-85).
  - Carved files get the structure check credited from carving itself, plus the honest note
    "Carved file: original name, path and timestamps are not recoverable from raw data"
    (`DeepScanner.cs:155`).
- The UI surfaces all of this as the colored dot + "Conf. %" column + per-file tooltip of the
  notes (`FileItemVm.cs`, `MainWindow.xaml:163-173`).

### 5.2 sectorforge — three-level Recoverable enum + sequence-aware parenthood

- The files listing carries `deleted: !in_use` and a **`recoverable` grade per entry**
  (`full | partial | none`, `cli.rs:90`, `recover.rs:216-222`).
- Grading (`crates/sf-core/src/ntfs/mod.rs:198-221`, `assess`): directories = Full; compressed or
  EFS-encrypted = Partial (engine cannot decompress/decrypt); resident data = Full; otherwise
  `ntfs.damage(data_runs, bitmap_of_deleted)` returns `(total, unreadable, reused)` and
  `lost = (unreadable + reused).min(total)`; `lost >= total → None`, `lost > 0 || incomplete →
  Partial`, else `Full`. `unreadable` here includes ranges the **imaging mapfile says were never
  rescued** (see §6.4) — so recovery from a partial image is graded honestly instead of handing
  back zeros.
- Parent/child validity is **MFT-sequence aware**: "Deleting a record bumps its sequence number,
  so a deleted parent may be exactly one ahead; anything else means the parent record has been
  reused for something else" — `p.seq == pseq || (!p.in_use && p.seq == pseq.wrapping_add(1))`
  (`mod.rs:126-137`). Broken chains become `Ancestry::Orphaned`, listed with `path: null` and
  grouped under "Orphaned files"; on extract they land in an `_orphaned/` folder with their id
  appended so two orphaned "Documents" folders don't merge (`ntfs/extract.rs:14, 199-207`).
- Server-side deleted-only: `if deleted_only && e.in_use { continue; }` (`sf-cli/src/recover.rs:241`)
  — the MFT is still fully read (needed for path reconstruction), but only deleted entries are
  serialized to the GUI. The UI pairs this with "A deleted-only run has no live folders to browse
  through, so start on the flat list" (`store/actions.ts:239-241`).
- Extract-time honesty: each extracted item reports `complete: false` plus a note such as
  "N bytes could not be read (bad sectors, not yet imaged, or missing allocation info) and are
  filled with zeros" or "Some of this deleted file's space has since been reused by other files,
  so parts of it contain other data." (`ntfs/extract.rs:81-86`); compressed/EFS files are
  extracted empty with an explanation note (:55-65).

---

## 6. sectorforge's ddrescue-style imaging (NOT PRESENT in halim-recovery)

halim-recovery has **no imaging**: the "Disk Image" button opens a "coming soon" message —
"Disk image support (create a sector-by-sector recovery image of a drive, then scan the image) is
planned for the next release." (`MainViewModel.cs:384-386`). Its deep scan merely *skips* bad
chunks ("Read error at {pos}: {ex.Message}; skipping chunk", `DeepScanner.cs:59-65`) and keeps
going; there is no map, no resume, no retry. Everything in this section is sectorforge.

### 6.1 Mapfile format (`crates/sf-core/src/mapfile.rs`)

"The on-disk format is deliberately close to GNU ddrescue's mapfile, so an interrupted run can be
resumed later, and the map can be opened in `ddrescueview` for a visual check" (:4-6). Five
statuses with ddrescue's one-char codes (:29-48):

```
NonTried '?' | NonTrimmed '*' | NonScraped '/' | BadSector '-' | Finished '+'
```

The file is a header (`current_pos  current_status` as `0x{:X}` / status char) followed by
`0x{:08X}  0x{:08X}  {status}` block lines (`to_ddrescue_string`, :191-210). In-memory it is a
sorted, non-overlapping, **contiguous** `Vec<Block{pos,size,status}>` covering `[0,size)`
(:70-77); `mark()` splits and `merge_adjacent` re-merges same-status neighbors (:126-164,
:321-333). `find_next(from, statuses)` / `find_prev(before, statuses)` are the cursor primitives
the imager loops on (:168-189).

### 6.2 Two-pass algorithm (`crates/sf-core/src/imager.rs`)

- **Pass 1, copy** (`run_copy_pass`, :138-180): loop on
  `map.find_next(pos, &[NonTried]).or_else(|| map.find_next(0, &[NonTried]))` (the wrap to 0
  catches "untried areas before current_pos" left by a resumed or reverse run), read
  `initial_chunk` (default **1 MiB**, sector-aligned) into an `AlignedBuf`; on success write to
  the destination at `pos` and `mark(pos, chunk_len, Finished)`. On failure: "Don't dig in yet —
  record the whole attempted range as damaged-but-unexamined and jump past it", i.e.
  `mark(pos, skip, NonTrimmed); pos += skip;` with `skip = max(skip_size, chunk_len)` (default
  skip_size **1 MiB**) — "one bad spot can't stall the rescue of everything after it" (:164-171).
- **Reverse mode** (`run_reverse_copy_pass`, :184-222): identical but chunks are read *ending*
  where the last one started, because "Reading a damaged area from the other side often gets more
  of it" (`ImagerConfig.reverse` doc, :26-28). The destination is pre-made sparse so the first
  write at the end doesn't wait for Windows to zero-fill the whole image
  (`FSCTL_SET_SPARSE`, `device/windows.rs:215-225`, called `sf-cli/src/lib.rs:448-452`).
- **Pass 2, retry/trim/scrape** (`run_retry_pass`, :228-284): loop over
  `find_next(0, &[NonTrimmed, NonScraped])` and **binary-split** each region: read; success →
  `Finished`; failure with `len <= sector` → retry the same sector up to `max_retries` (default
  **3**), then `BadSector`; failure with `len > sector` → mark the whole range `NonScraped`,
  split in half (sector-aligned, `half = align_chunk_len(len/2, sector).min(len - sector)`), and
  recurse — "isolates the damage instead of giving up on the whole chunk" (:276-283). The comment
  on progress inside this phase is worth quoting: "Each failed read on a dying drive can take
  seconds, so one damaged region can run for hours — checkpoint and report inside it, not just
  between regions" (:269-272).
- Defaults (`ImagerConfig::default`, :31-40): `initial_chunk: 1 MiB, skip_size: 1 MiB,
  max_retries: 3, reverse: false`; "Set `initial_chunk` for 'don't skip, trim immediately'".
- Engine tests pin the semantics: a 2-sector bad patch inside a good chunk parks the whole chunk
  as `NonTrimmed` in pass 1 (`BadSector == 0`, `NonTrimmed > 0`) and after pass 2 "exactly the two
  bad sectors" are `BadSector` while the rest of that chunk is rescued
  (`copy_then_retry_isolates_bad_sectors_and_rescues_the_rest`, :329-358).

### 6.3 Checkpointing, resume & atomic save

- `with_checkpoint(path, interval)` — "Saves the map ... at least every `interval` while a pass
  runs, and at the end of every pass, so killing the process loses at most `interval` worth of
  progress" (:72-74). The CLI uses **`CHECKPOINT_INTERVAL = 5 s`** (`sf-cli/src/lib.rs:23`).
- Crash-ordering guarantee: "Image data must reach the OS before the map claims it's rescued" —
  `self.dest.flush()?` precedes `self.map.save(path)` (`imager.rs:87-89`).
- A failed *periodic* save is deliberately tolerated: "Antivirus, indexers and sync clients
  briefly lock files on Windows. A missed periodic save just means the next one covers more;
  aborting a recovery over it would be far worse" (:91-94).
- Atomic map save: write to `path.tmp`, `sync_all`, then rename with **5 retries 50 ms apart on
  `PermissionDenied`** ("Replacing a file another process has open briefly fails on Windows",
  `mapfile.rs:212-238`).
- Resume semantics on the CLI (`sf-cli/src/lib.rs:400-434`): an existing map ⇒ `resumed: true`;
  refuse if the map's size doesn't match the source ("wrong map for this source?"); refuse if
  the map says data was already copied but the destination is missing or a different size —
  "regions it calls finished are never re-read, so a missing or different destination would
  silently end up with holes" (:412-425). A fresh run creates the map **before** copying starts.
  `--retry-only` runs only pass 2 against an existing map (resume refinement).

### 6.4 Feeding the map back into recovery (domain map)

`unreadable_from_map` builds a `RangeSet` of "everything not `finished`" from a map, refusing a
map made for a different-size source (`crates/sf-core/src/reader.rs:83-102`). `SafeReader` then:
treats those ranges as unreadable **without touching the device** ("on an image they hold zeros
that aren't real data, and on a failing drive re-reading them is wasted wear", :6-8), zero-fills
and **counts** unreadable bytes so callers "can say 'partial' honestly instead of silently
handing back zeros" (:1-4), and on a genuine fresh read error splits the range in half down to a
configurable granularity (sector size by default; carving in device mode uses **64 KiB** —
"after a failed read, give up on 64 KiB at a time rather than retrying every sector (the imager
is the tool for squeezing out every sector)", `sf-cli/src/recover.rs:19-22`). This is how the
"Recoverable: partial/none" grades and the per-file "N bytes ... filled with zeros" notes stay
truthful. This is sectorforge's version of ddrescue's `--domain-log`: a restricted working set
derived from the rescue map.

### 6.5 Logging & observability

Engine logging is behavioral: every pass emits `pass_start`/`pass_complete`, progress events carry
`current_pos` plus the rescued/bad/pending byte totals, and the final `done` carries a `totals`
object of all five statuses (`sf-cli/src/lib.rs:349-360, 487`). The GUI's Console screen replays
every `sf-cli` command and its stdout lines (`sf-cmd`/`sf-log` events). Bad-sector outcomes are
also visible spatially: the **HealthMap** renders the map as 1,000 cells, "Each square is an equal
slice of the drive; its colour is the worst thing found in that slice" (green rescued / amber
needs-retry / red bad / grey not-tried, `gui/src/components/HealthMap.tsx`), refreshed by the
1 Hz status poll, and a **Map viewer** screen can open any map file without a run.

### 6.6 Raw-device I/O (`crates/sf-core/src/device/windows.rs`, `block_device.rs`)

- `BlockDevice` trait enforces sector-multiple offsets **and lengths everywhere**, "that's a hard
  requirement of unbuffered (direct) I/O on real hardware, so the trait enforces it everywhere"
  (`block_device.rs:12-28`); it also documents that on a failing drive "a read either succeeds in
  full or fails in full ... so implementations should treat any OS-reported short read over a
  direct-I/O handle as an error for the remainder" (:22-27).
- Open: `CreateFileW(path, FILE_GENERIC_READ, FILE_SHARE_READ|FILE_SHARE_WRITE, ..., OPEN_EXISTING,
  FILE_FLAG_NO_BUFFERING, ...)` — direct unbuffered reads, "bypasses the OS cache so a failing
  drive's real sector health is what the imager actually sees, matching what `ddrescue -d` does
  on Linux" (`device/windows.rs:1-10, 62-74`). Size via `IOCTL_DISK_GET_LENGTH_INFO`, sector size
  via `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` (:102-142).
- Two extra access modes: `IOCTL_SCSI_PASS_THROUGH_DIRECT` with **SCSI READ(16)** (CDB[0]=0x88)
  and `IOCTL_ATA_PASS_THROUGH_DIRECT` with **ATA READ DMA EXT** (48-bit, command 0x25), each with
  a per-command `TimeOutValue` "so a bad sector costs seconds rather than the disk driver's
  minutes of retries" (:156-212). Windows only allows pass-through on a handle opened for
  writing; the module answers that concern head-on: "Windows only allows pass-through on a handle
  opened for writing, **but the only commands ever built here are fixed read opcodes**" (:8-10).
  Pass-through reads are split at `PASS_THROUGH_MAX = 64 KiB` ("Adapters' transfer limits vary and
  some are as low as 64 KiB", :37-39), and the mode is probed with one sector at open so the run
  fails immediately with "NVMe drives and most USB enclosures don't support it" style errors
  rather than on the first read (:88-98).
- Buffers: `AlignedBuf` aligned to sector size for imager reads, and `SafeReader`'s internal
  buffer is 4 MiB aligned to 4096 (`reader.rs:16-17`).

### 6.7 halim-recovery's raw-device I/O (`Core/IO/RawDiskReader.cs`) — for contrast

P/Invoke `CreateFile` with `GENERIC_READ` and `FILE_SHARE_READ|FILE_SHARE_WRITE` on `\\.\X:`
(never write access; "The source is NEVER opened for writing", :6-9), size via
`IOCTL_DISK_GET_LENGTH_INFO` (0x0007405C) with a `GetFileSizeEx` fallback for image files
(:58-61). `ReadAt` internally sector-aligns both the offset window and the **native buffer
pointer itself** ("Align the native buffer itself to the sector size (required for some
devices)", :85-86), seeks with `SetFilePointerEx` and reads with `ReadFile` under a lock
("Thread-safe", :88-97). Win32 error 5/2/3/32 are mapped to friendly exceptions (admin rights /
disconnected / locked, :50-56). Notable difference from sectorforge: halim does **not** use
`FILE_FLAG_NO_BUFFERING` (it goes through the OS cache), has no per-command timeout, and its
only bad-sector policy is the deep scanner's skip-a-chunk.

---

## 7. Raw-device I/O summary table

| Aspect | halim-recovery | sectorforge |
|---|---|---|
| Open | `CreateFile` GENERIC_READ, share R\|W, `\\.\C:` volume | `CreateFileW` FILE_GENERIC_READ + `FILE_FLAG_NO_BUFFERING`, share R\|W, `\\.\PhysicalDriveN`; +GENERIC_WRITE only for SCSI/ATA pass-through (read opcodes only) |
| Size/geometry | `IOCTL_DISK_GET_LENGTH_INFO`; `GetFileSizeEx` fallback | `IOCTL_DISK_GET_LENGTH_INFO` + `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` (real sector size) |
| Read path | `SetFilePointerEx` + `ReadFile`, per-call aligned HGLOBAL buffer | OS: `SetFilePointerEx`+`ReadFile`; alt: SCSI READ(16)/ATA READ DMA EXT ioctl with per-command timeout, split at 64 KiB |
| Alignment | Sector-align offset window and native buffer pointer each read | Trait enforces sector-multiple offsets+lengths; `AlignedBuf` |
| Buffering | OS cache (buffered) | Direct/unbuffered (`-d` semantics) |
| Bad sectors | Deep scan skips an 8 MiB chunk and continues; no map, no retry | Mapfile statuses, binary-split retry to sector, N retries, reverse read, domain map for recovery |
| Elevation | Try/catch error 5 → "Administrator rights required" box | Windows: `runas` relaunch with state restore (`--elevated --source ... --screen ...`); Linux: pkexec with AppImage-safe sidecar staging |

---

## 8. What DiskWizard should adopt (agent D's read of the evidence)

1. **Streaming**: sectorforge's three-layer cadence is the proven design — engine emits at will,
   CLI throttles to **200 ms**, GUI batches file events at **2000 rows / 80 ms** with
   flush-before-any-other-event ordering, React redraws at most every **200 ms**, search debounced
   **200 ms**. Halim's end-of-scan batch delivery should be treated as the anti-pattern.
2. **Progress**: snapshot objects with explicit denominators per phase, a `phase`-style event for
   numberless steps, indeterminate bar when total is 0 (halim), ETA with plausibility cutoff
   (halim's 30-day cap), and map-derived byte totals so resumed runs report truthfully
   (sectorforge). No fake weighted global percentage in either repo.
3. **Imaging**: copy sectorforge's design wholesale — ddrescue-compatible mapfile (char statuses,
   pos/size lines, ddrescueview-readable), 1 MiB chunk / 1 MiB skip / 3 retries defaults with
   UI presets, binary-split retry pass, flush-before-checkpoint ordering, 5 s checkpoint
   interval, tmp+rename atomic save with lock retries, resume validation against both source
   size and destination size, and reverse mode with sparse preallocation.
4. **UX**: results screen visible from scan start (both); explain-what-will-happen panels and
   per-item honest notes (sectorforge); health evidence shown as tooltip/notes, not just a
   percentage (halim); orphan grouping as first-class folders ("Orphaned files (N)") in both
   listings and extraction; system-drive and same-disk destination guards; command echo console
   for trust.
