> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/AUDIT-QUALITY.md`.
> Point-in-time quality audit (tree f2df3d5); driven the production-hardening session (worklog.md Task 9).
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# AUDIT-QUALITY — full code-quality audit of the DiskWizard product codebase

- **Scope:** all product Rust code — `crates/diskwizard-core/src` (17 files), `crates/diskwizard-ipc/src` (4 files), `crates/diskwizard-testkit/src` (lib, seed, bin/dw-e2e), `src-tauri/src` (lib, commands, main, build), `ui/src-tauri/src` (lib, commands/mod, commands/system, main, build). The `ui/src-tauri` crate turned out to be a **dead legacy shell** (see 9.6) and is audited as such. Windows PowerShell e2e scripts and TS/UI code are out of scope for this audit.
- **HEAD:** `f2df3d5` ("T1: session 7 open …"), branch `main`, clean tree.
- **Date:** 2026-12-01.
- **Method:** every file above read in full; `rg`-driven inventories for `unsafe`, `unwrap/expect/panic/assert`, `Error::parse/Runlist/Limit`, dead params, lock usage, and `thread::sleep`; scripted function-length measurement (brace-matched span per `fn`, top-25 reviewed); scripted doc-coverage scan for `pub` items without `///`; `cargo clippy --all-targets -- -D warnings` run after `source ~/.cargo/env` (clippy component installed first — it was missing from the toolchain).
- **`cargo clippy --all-targets -- -D warnings`: GREEN** — exit 0, zero diagnostics. Honest scope note: cargo resolved the workspace **default members** (`diskwizard-core`, `diskwizard-ipc`, `diskwizard-testkit`) only; `src-tauri` is excluded from default members because Linux containers cannot build it (webkit2gtk — workspace `Cargo.toml` comment, BUILD-PLAN §6). `ui/src-tauri` was likewise not clippy-checked on this box. No clippy findings to catalog.

## Summary table

| Class (audit dimension) | BLOCKER | MAJOR | MINOR | OK/justified verdicts |
|---|---|---|---|---|
| 1. `unsafe` without complete `// SAFETY:` | 0 | 1 | 2 | 9 raw.rs blocks verified accurate |
| 2. `unwrap/expect` outside tests/startup | 0 | 2 | 2 | 4 (startup ×2, testkit manifest-total, testkit asserts → class 3) |
| 3. `panic!/assert!` in production paths | 0 | 1 | 2 | 0 |
| 4. Error types that swallow context | 1 | 3 | 3 | 0 |
| 5. Magic numbers without named constants | 0 | 1 | 24 | 0 |
| 6. Overly long / multi-responsibility functions | 0 | 0 | 12 | 0 |
| 7. Public API without doc comments | 0 | 0 | 5 | 0 (178 items — convention decision needed) |
| 8. Stale/incorrect doc comments | 0 | 1 | 3 | 0 |
| 9. Dead parameters / ignored args / dead code | 0 | 2 | 7 | 1 (`_overlapped_shape_note`, intentional) |
| 10. Concurrency smells | 0 | 1 | 7 (+2 verified-good) | 0 |
| **Total** | **2** | **12** | **67** | **17** |

Severity bar used: **BLOCKER** = violates the product's own "honest typed error, never a simulated value" invariant on a user-facing path; **MAJOR** = defect that loses information, risks a panic/stall on a reachable path, or misleads maintainers about correctness; **MINOR** = consistency/documentation/naming debt with no runtime effect.

---

## Class 1 — `unsafe` blocks and their `// SAFETY:` comments

### 1.1 [MAJOR] Three Windows FFI `unsafe` blocks in `state.rs` carry no `SAFETY:` comment at all

`crates/diskwizard-ipc/src/state.rs:940-951` (and the near-duplicate at `980-993`), plus `967`:

```rust
        unsafe {
            if windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                windows::core::PCWSTR(wide.as_ptr()),
```
```rust
        let mask = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
```

Why a defect: the repo's own convention (see `raw.rs`, and the audit brief) requires every `unsafe` block to name the invariants relied on. Both `GetDiskFreeSpaceExW` calls rely on (a) `wide` being NUL-terminated (`encode_utf16().chain(once(0))` — correct, line 936/976) and (b) the `Vec<u16>` outliving the raw `PCWSTR` — it is a local that lives across the call, but that lifetime coupling is exactly the invariant that must be written down, because a future refactor extracting a helper that returns `PCWSTR` would dangle. The three out-pointers being valid `*mut u64` is trivial but also unstated. `GetLogicalDrives` is invariant-free (no inputs), which still warrants a one-line comment saying so. Bonus: the two `GetDiskFreeSpaceExW` blocks are copy-pasted (free at 940, total at 980) — one helper `fn drive_space(root) -> Option<(free, total)>` would carry a single documented `unsafe` block. The parameter mapping itself is correct (`free = lpTotalNumberOfFreeBytes`, verified against the Win32 signature; `Some(free)` returned, `total` returned at 989).

Proposed fix: add `// SAFETY:` comments naming (1) NUL-terminated buffer, (2) `wide` alive for the whole call, (3) valid out-pointers; collapse the duplicated query into one documented helper. Comment/refactor only.

### 1.2 [MINOR] `raw.rs` `unsafe impl Send/Sync` SAFETY comment does not name the code that maintains the invariant

`crates/diskwizard-core/src/device/raw.rs:46-49`:

```rust
// SAFETY: see struct SAFETY note above — HANDLEs are valid to use from any
// thread; concurrent access is serialized through `scratch` and the OS.
unsafe impl Send for RawDevice {}
unsafe impl Sync for RawDevice {}
```

Why incomplete: the soundness story is *not* just "the OS serializes". `aligned_read` performs `SetFilePointerEx` then `ReadFile` on a **shared file pointer** (raw.rs:109-119) — that pair is not atomic, and two threads interleaving seeks would read from the wrong offsets. What actually makes it safe is that `read_at` takes the `scratch` mutex (raw.rs:217-220) and holds it across every `aligned_read` call. The comment must name that maintaining code ("`aligned_read` is only ever called with `scratch` held by `read_at`; the seek+read pair therefore never interleaves"). Without it, a future "parallel read" change looks safe and is not.

Proposed fix: extend the comment to name `read_at`'s lock as the maintainer. Comment-only.

### 1.3 [MINOR] Struct-level SAFETY note says "reads via `ReadFileW` are thread-safe" — imprecise wording

`crates/diskwizard-core/src/device/raw.rs:34-36`:

```rust
/// SAFETY invariant: a Windows HANDLE is a kernel object handle; reads via
/// ReadFileW are thread-safe. Windows file handles do not carry thread
/// affinity, so moving this struct across threads is sound.
```

Why a defect (mild): the code calls `ReadFile` (raw.rs:119), not `ReadFileW` by name, and — more substantively — the *handle* being thread-safe does not by itself make this struct's reads safe (see 1.2: the file-pointer seek+read needs serialization). The statement as written would justify removing `scratch`. Same fix as 1.2: reword to state that handle calls are individually thread-safe but the pointer-based seek+read sequence is serialized by `scratch`.

### 1.4 Verified-accurate SAFETY comments in `raw.rs` (no defect — recorded for the audit trail)

Checked line by line: `open`'s `CreateFileW` block (58-59: NUL-terminated buffer, read-only call — accurate, `to_wide` appends the 0); the two `CloseHandle` blocks (75, 257: ownership/close-exactly-once — accurate; the error path at 75-78 closes before the struct exists, Drop handles the success path); `SetFilePointerEx` (107-108) and `ReadFile` (116-117: valid slice, synchronous, windows-0.62 slice-taking signature — accurate); `query_geometry`'s zeroed `DISK_GEOMETRY_EX` and `STORAGE_PROPERTY_QUERY` (131-133, 159: both are all-scalar POD layouts — accurate); both `DeviceIoControl` invocations (136, 167-169: in/out buffer sizing, 256-byte out buffer ≫ `sizeof(STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR)`, result re-interpreted only after success — accurate); the descriptor cast (183-186: guarded by `r2 >= size_of` — accurate). One residual note: the 167-169 comment claims the descriptor is written "first in the output buffer"; that is the well-known pattern for fixed-size descriptors on `IOCTL_STORAGE_QUERY_PROPERTY`, and the `r2` length check enforces it — but the comment should cite the DDK source so the claim is auditable (cosmetic).

---

## Class 2 — `unwrap()`/`expect()` outside tests and startup

Full inventory (non-test): `ipc/lib.rs:85,93`; `ipc/state.rs:561` + 18× `.expect("job lock")` (775, 793, 797, 811-814, 828, 852, 854, 867, 871, 877, 878, 891, 898, 912, 919); `core/scan/mod.rs:372`; `src-tauri/lib.rs:98`; `ui/src-tauri/lib.rs:29`; `testkit/seed.rs:154`. Test-code `unwrap`s (partitions/session/device/ntfs `mod tests`, `tests/`, `bridge.rs`) are out of scope per classification. `results.rs` uses the poison-tolerant `.lock().unwrap_or_else(|e| e.into_inner())` pattern throughout — good.

### 2.1 [MAJOR] 18× `.expect("job lock")` on the scan worker thread (`state.rs`)

```rust
        let mut dtos = lock(&job.dtos).expect("job lock");
        let mut nodes = lock(&job.nodes).expect("job lock");
        let mut index = lock(&job.index).expect("job lock");
        let mut p = lock(&job.progress).expect("job lock");
```
(`state.rs:811-814`, and the same pattern at 775, 793, 797, 828, 852, 854, 867, 871, 877, 878, 891, 898, 912, 919)

Why a defect: this is the **production scan thread** (spawned by `start_scan`, `state.rs:338`). If any of these locks is ever poisoned — a panic anywhere in the world while holding `job.dtos`/`nodes`/`index`/`progress` — the *next* `expect` panics the scan thread, and the job is left stuck in `"running"` forever with no failure state, no `FailureInfo`, and no session auto-save. Poisoning today is near-impossible (the closures only clone/push), which is why this is MAJOR not BLOCKER — but the failure mode is silent and permanent. It is also internally inconsistent: the same file defines `lock()` (state.rs:21-24) that maps poisoning to `IpcError`, and `results.rs` already uses the `into_inner()` recovery pattern for the same `ScanJobHandle` mutexes from other threads. Three different policies for one situation in one crate.

Proposed fix: replace the scan-thread `expect`s with `unwrap_or_else(|e| e.into_inner())` (the poisoned data in these mutexes is always safe to read — plain collections), or route through a `fn job_lock<T>(m:&Mutex<T>) -> MutexGuard<T>` helper. Behavior change only in already-poisoned situations; flag for review before landing.

### 2.2 [MAJOR] `insert_recovery` uses `.expect("state lock")` on a command path

`crates/diskwizard-ipc/src/state.rs:559-564`:

```rust
    pub fn insert_recovery(&self, handle: Arc<RecoveryJobHandle>) {
        lock(&self.inner)
            .expect("state lock")
```

Why a defect: this runs on **every recovery start** (`results.rs:612`), i.e. on a Tauri command thread. A panic here kills the command thread (and in Tauri 2, panics in commands unwind through the runtime). Every other access to `self.inner` in the same file goes through the `lock()` helper — this is the single inconsistent holdout, and it holds the one lock whose poisoning is actually plausible (inner guards a map that other code touches while holding nothing else, but any panic while an `inner` guard is alive anywhere poisons it).

Proposed fix: change the signature to `IpcResult<()>` and return the helper's error (matches `start_scan`'s style), or use the `into_inner` pattern. Signature change is additive at the call site (one `?`); note it in the fix list.

### 2.3 [MINOR] `RecordingScanSink`/`RecordingRecoverySink` use `.lock().unwrap()` on the public surface

`crates/diskwizard-ipc/src/lib.rs:83-87` and `91-95`:

```rust
pub struct RecordingScanSink(pub std::sync::Mutex<Vec<ScanProgressEvent>>);
impl ScanProgressSink for RecordingScanSink {
    fn send(&self, event: &ScanProgressEvent) {
        self.0.lock().unwrap().push(event.clone());
```

Judgement: these are documented "tests + diagnostics" types and their only callers today are `tests/bridge.rs` (verified — no other references), so no production path reaches the `unwrap`. But they are `pub` in the production crate; any future user that registers one as a sink would have `unwrap` inside `broadcast_progress`. Cheap hardening: `.unwrap_or_else(|e| e.into_inner())` — the Vec's contents are always recoverable.

### 2.4 [MINOR] `build_paths` invariant `unwrap` in a production path

`crates/diskwizard-core/src/scan/mod.rs:372`:

```rust
        let node = by_record.get(&record).cloned().unwrap();
```

Why flagged: `quick_scan` is the engine's main walk. The invariant (record came from `by_record.keys()` collected at 361, and `resolve_path` never removes from `by_record`) genuinely holds — this is a *documentable* invariant, but it is written as a bare `unwrap()` with no message. If a future edit mutates `by_record` inside the loop the panic message would be a bare `called Option::unwrap`. Fix (no behavior change): `if let Some(node) = … else { continue; }`, or `expect("record collected from by_record.keys() above; resolve_path never removes entries")` with a comment naming the invariant.

### 2.5 [OK — documented as acceptable] Tauri runtime startup `expect`s

`src-tauri/src/lib.rs:98`:
```rust
        .run(tauri::generate_context!())
        .expect("tauri runtime failed to start");
```
and `ui/src-tauri/src/lib.rs:29` (`.expect("error while running tauri application")`).

Why acceptable: both execute at process startup, before any event loop, window, or error channel exists — there is no mechanism through which a soft failure could be reported, and a desktop app that cannot start its runtime can only exit loudly. This is the canonical Tauri pattern. Keep, and keep the message. (The `ui/src-tauri` copy is moot per 9.6.)

### 2.6 [OK — documented as acceptable] Testkit manifest serialization `expect`

`crates/diskwizard-testkit/src/seed.rs:153-155`:
```rust
        serde_json::to_vec_pretty(&manifest)
            .expect("manifest serialization is total for these types"),
```
`E2eManifest` is a struct of `String/u64/&'static str` — serialization cannot fail. Totality argument is stated in the message. Acceptable in a test vehicle; acceptable as-is. (Note the same totality argument is made implicitly in `dw-e2e.rs:182` via `map_err(std::io::Error::other)` — consistent.)

### 2.7 [OK — judged in class 3] Testkit `build()` asserts are covered as 3.2.

---

## Class 3 — `panic!` / `assert!` in production paths

### 3.1 [MAJOR] `AlignedBuf::new` asserts on externally-sourced data

`crates/diskwizard-core/src/device/mod.rs:108-113`:

```rust
    pub fn new(len: usize, align: usize) -> Self {
        assert!(
            align.is_power_of_two() && align > 0,
            "alignment must be a power of two"
        );
```

Why a defect: the production caller is `RawDevice::open` (`raw.rs:87`: `AlignedBuf::new(1024 * 1024, sector as usize)`), where `sector` comes from **device geometry** (`DISK_GEOMETRY_EX`). `open` rejects `sector == 0` but never checks `is_power_of_two`. A disk reporting a pathological sector size (the reason `boot.rs:56` and `record.rs:83` validate it elsewhere!) panics the enumeration thread instead of returning `Error`. The same function is also `pub` engine API. The invariant "callers pass a validated sector size" is real but is enforced nowhere in text and only accidentally in practice.

Proposed fix (behavior-affecting — flagged): either (a) validate in `RawDevice::open` (`if sector == 0 || !sector.is_power_of_two() { return Err(...) }`) and keep the assert with a `# Panics` doc, or (b) make `AlignedBuf::new` return `Result`. Option (a) changes panic→typed-error on garbage geometry (desirable; needs a decision because it changes the failure surface).

### 3.2 [MINOR — judged: documentable invariant, with caveats] Testkit `build()` asserts

`crates/diskwizard-testkit/src/lib.rs:302-305`:
```rust
    assert!(
        total_clusters <= bitmap_clusters * CS * 8,
        "image exceeds 1-cluster bitmap"
    );
```
and `lib.rs:390` (`assert!(f.size as usize <= 400, "resident seed too large")`), and `seed.rs:31` (`assert_eq!(image.len() % 512, 0, "image must be sector-sized")`).

Judgement: honest reading — these are **input-contract assertions in a dev-vehicle crate** whose only callers are tests, `seed::write_seed`, and `dw-e2e` (verified). Panic-with-message is arguably the right failure mode there (loud, early, unmissable). Two real gaps: (1) `build` is `pub fn` on the crate surface with **no doc comment at all** and no `# Panics` section, so the contract is invisible; (2) the magic `400` is unexplained (see 5.23). Fix: document `build` + `# Panics`; name the constants. No behavior change.

### 3.3 [MINOR] Dead "overflow check" in `recover_file` is confusing non-panicking noise

`crates/diskwizard-core/src/recover/mod.rs:156-160`:

```rust
        let (b, s) = read_data(volume, node, &mut tmp)?;
        tmp.flush()?;
        b.checked_add(0)
            .map(|_| (b, s))
            .ok_or_else(|| Error::parse("size overflow", 0))?
```

`checked_add(0)` can never fail — this is leftover scaffolding pretending to validate something. A reader assumes a real bound check exists. Fix: delete the three lines and keep `(b, s)` (behavior identical). If a size-consistency check was intended, write the real one.

---

## Class 4 — Error types that swallow context

### 4.1 [BLOCKER] A failed scan reports `code: "unknown"` and *discards the reason it was given*

`crates/diskwizard-ipc/src/state.rs:888-902`:

```rust
fn scan_failed(job: &Arc<ScanJobHandle>, message: &str) {
    job.set_stage("done");
    {
        let mut f = lock(&job.failure).expect("job lock");
        *f = Some(FailureInfo {
            code: "unknown".into(),
            reason_key: None,
        });
    }
    job.set_status("failed");
    let mut p = lock(&job.progress).expect("job lock");
    let _ = message;
```

Call sites carefully build a real reason — `scan_failed(&job, &format!("cannot open NTFS volume: {e}"))` (787), `scan_failed(&job, &format!("MFT walk failed: {e}"))` (847) — and the function drops it on the floor (`let _ = message;`). The UI's `ScanState.failure` therefore says "unknown" / no reason for **every possible scan failure**, on the product's flagship honesty surface. This is the direct violation of the crate's own header promise ("every value the UI sees comes from the real engine or an honest typed error"). It is also a dead parameter (cross-listed 9.4).

Proposed fix: extend `FailureInfo`/`ScanState` to carry the message (additive DTO field — wire-shape change, flag for contract review), or at minimum log it with `tracing::error!` and put the message into `progress.current_path`-adjacent diagnostics. Must not remain as-is.

### 4.2 [MAJOR] `From<diskwizard_core::Error> for IpcError` collapses everything except overlap to `"unknown"`

`crates/diskwizard-ipc/src/lib.rs:54-65`:

```rust
impl From<diskwizard_core::Error> for IpcError {
    fn from(e: diskwizard_core::Error) -> Self {
        match e {
            diskwizard_core::Error::DestinationOverlapsSource => Self::with_reason_key(
                "destination-overlap",
                e.to_string(),
                "errors.destinationOverlap",
            ),
            _ => Self::new("unknown", e.to_string()),
        }
    }
}
```

Judgement: the **human message survives** (`e.to_string()`), so the string is not lost at this hop — the loss is the **machine code granularity**: io, parse, limit, torn-record, session-store failures are all `"unknown"`, so the UI and the `FailureInfo`/`RecoveryItem` records (which keep *only* `code` + `reason_key`, see 4.3) cannot distinguish them. E.g. a `rusqlite` session-store failure and a cancelled walk look identical downstream. Fix (contract-sensitive — flag): map `Io→"io-error"`, `Parse→"engine-parse"`, `Limit→"engine-limit"`, `Cancelled→"cancelled"`, `TornRecord→"torn-record"`, `Session→"session-store"`, keeping the message; requires checking `ui/src/connector/contract.ts` code unions first.

### 4.3 [MAJOR] `RecoveryItem` drops the `IpcError` message — failed recoveries surface as code `"unknown"` only

`crates/diskwizard-ipc/src/results.rs:751-764`:

```rust
            Err(e) => {
                let ipc = IpcError::from(e);
                handle_item(RecoveryItem {
                    ...
                    error: Some(FailureInfo {
                        code: ipc.code.clone(),
                        reason_key: ipc.reason_key.clone(),
                    }),
```

`ipc.message` — the only place the actual reason ("read beyond end of device", "torn MFT record", …) exists — is destructured and dropped. Combined with 4.2, a failed recovery item shows `code:"unknown"`, no reason key, no text. Fix: include the message in `RecoveryItem` (additive field; wire-shape change — flag), or fold it into an existing visible field. Same pattern already exists for the `job_node_index` failure branch (665-674) — the code is preserved but there is no message there either.

### 4.4 [MAJOR] `Error::Parse` is used for non-parse failures across the engine — full catalog

`rg "Error::parse("` in `diskwizard-core` returns 70 sites. The legitimate on-disk-format parse errors (boot sector, attribute, runlist-adjacent, GPT signature checks) are fine. The following are **device/limit/lock misuse classifications** — they render as `"parse error: … (at byte N)"`, which misleads both users and the future 4.2 code mapping:

| Site | String | Actual class |
|---|---|---|
| `device/mod.rs:82`, `device/raw.rs:220` | "device lock poisoned" | concurrency/internal |
| `device/mod.rs:77`, `raw.rs:211` (+ `device/mod.rs:182`, `180`, `75` variants) | "read beyond end of device/partition", "read offset+length overflow" | device bounds |
| `raw.rs:95` | "unaligned physical transfer attempted" | programming/IO contract |
| `raw.rs:122` | "short read from raw device" | IO |
| `raw.rs:79`, `205` | "device reported 0-byte sector size", "invalid sector size" | device geometry |
| `raw.rs:235` | "aligned copy overrun" | internal |
| `ntfs/mft.rs:135` | "MFT record number beyond $MFT size" | input/limit — the audit brief's exemplar, confirmed |
| `ntfs/mft.rs:145` | "record offset overflow" | arithmetic/limit |
| `ntfs/bitmap.rs:30` | "cluster count overflow" | limit |
| `recover/mod.rs:146` | "cannot recover a directory as data" | input validation |
| `recover/mod.rs:108` | "file has no data runs" | input state |
| `recover/mod.rs:103` | "resident $DATA vanished on re-read" | internal consistency |
| `recover/mod.rs:159` | "size overflow" | (dead — see 3.3) |
| `partitions.rs:59` | "device sector below 512 bytes" | device geometry |

Proposed fix (behavior-visible — flag): add `Error::Device(&'static str)`/`Error::Bounds{ context, offset }` (or reuse `Limit`) and migrate the rows above; keep `Parse` for on-disk-format failures only. Display strings are user-visible, so this needs a UI-strings pass in the same change.

### 4.5 [MINOR] `Error::Runlist(&'static str)` loses the runlist offset; `Error::Limit(&'static str)` loses the value

`error.rs:15-16, 23-24`. 14 `Runlist` sites (`runlist.rs:22, 38, 48, 51, 55, 76, 79, 95, 98, 116, 120, 122, 135`) all identify *which* rule failed but not *where in the runlist* — unlike `Parse`, which carries `offset`. 2 `Limit` sites (`runlist.rs:98` via MAX_RUNS, `bitmap.rs:33`, `recover/mod.rs:68`) don't say which bound or how big the actual value was ("volume $Bitmap exceeds engine bound" — by how much?). Fix: `Runlist { context: &'static str, offset: usize }`, `Limit { context: &'static str, value: u64, bound: u64 }`. Additive to the enum, changes pattern matches — flag.

### 4.6 [MINOR] `PathResult = Result<String, ()>` erases *why* a path failed

`crates/diskwizard-core/src/scan/mod.rs:334`:
```rust
type PathResult = std::result::Result<String, ()>;
```
`resolve_path` fails for three distinct reasons — missing parent (orphan), revisited node (cycle), depth exhaustion — and `Err(())` collapses all three, leaving `TreeStats` counters (counted separately inside) as the only trace. Worse, depth exhaustion is *counted as a cycle* (`406-408`: `if depth_left == 0 { stats.cycles += 1; }`) — a >128-deep legitimate path is silently misreported as a cycle and filed under "Lost Files". Fix: `enum PathFail { Orphan, Cycle, Depth }`; report `Depth` separately. Behavior change limited to stats labeling — flag.

### 4.7 [MINOR] `Result<String, ()>` at the IPC boundary would inherit the same loss — confirmed internal-only today

The type is `pub` (visible from `diskwizard_core::scan`) but `state.rs:866-869` discards `_stats` — orphan/cycle counts never reach the session file or UI. Either surface `TreeStats` in `ScanSummary` or note the deliberate drop.

---

## Class 5 — Magic numbers without named constants + source comments

All proposed names include a "source citation" requirement. Severity: [MAJOR] only where the number is a *correctness* parameter; the rest are [MINOR].

- **5.1 [MAJOR] `mft.rs:79` — `record::apply_fixup(buf, 512)`** hardcodes the USA fixup sector size in the `$MFT` bootstrap, while every other call site passes `volume.boot.bytes_per_sector` (`scan/mod.rs:137`, `bitmap.rs:20`, `recover/mod.rs:84`). `from_boot` has `boot` in scope and could pass it. On a 4Kn volume (4096-byte sectors, 1KB MFT records is legal) `usa_count` would not match `sectors+1` and *every* bootstrap fails → volume cannot be opened at all. Latent real-device correctness bug, currently unreachable for 512-byte-sector volumes. Fix: thread `boot.bytes_per_sector` through `data_runs_of_record0`. **Behavior change on 4Kn volumes (from "cannot open" to "opens")** — flag for on-device verification.
- **5.2 [MINOR] `scan/mod.rs:133`** — `buf[..16]` unused-record zero check; 16 covers the fixed record header so a blank slot can never be mistaken for a record. → `UNUSED_RECORD_PREFIX: usize = 16` + comment citing the 48-byte header size rationale.
- **5.3 [MINOR] `scan/mod.rs:213`** — `if c.len() >= 0x20` ($STANDARD_INFORMATION must hold 4×8-byte timestamps). → `SI_TIMESTAMPS_MIN: usize = 0x20` + layout citation (module header of `filename.rs` documents offsets; this one is the SI twin).
- **5.4 [MINOR] `scan/mod.rs:116`** — `Duration::from_millis(25)` pause poll. → `PAUSE_POLL_INTERVAL_MS` + either a rationale comment (40 wakeups/s, bounded) or a `Condvar` (see 10.4).
- **5.5 [MINOR] `scan/mod.rs:353`** — `const MAX_DEPTH: usize = 128;` is named but unsourced, and 128 components is an engine choice, not an NTFS limit. → add rationale comment; see 4.6 for the miscount interaction.
- **5.6 [MINOR] `partitions.rs:67,77-83`** — MBR layout offsets `446`, `16`, `4`, `8`, `12` → `MBR_TABLE_OFFSET`, `MBR_ENTRY_SIZE`, `MBR_TYPE_OFFSET`, `MBR_START_LBA_OFFSET`, `MBR_SIZE_LBA_OFFSET` (source: MBR/DOS layout, already cited in module docs).
- **5.7 [MINOR] `partitions.rs:117-119,143-144`** — GPT header fields `72/80/84` and entry fields `32/40` → named constants (source: UEFI spec §5.3, cited in module docs). The bounds `GPT_MAX_ENTRIES/GPT_MIN/MAX_ENTRY_SIZE` (26-28) are named and commented — good; only the field offsets are bare.
- **5.8 [MINOR] `partitions.rs:178, probe_ntfs`** — literal `512` for the boot-sector read (file has no geometry but `NtfsVolume::open` also uses 512 at `ntfs/mod.rs:94`). → `BOOT_SECTOR_BYTES = 512` shared const; cite NTFS boot-sector placement at LBA 0.
- **5.9 [MINOR] `results.rs:91`** — `if n.parent_record == 5` in `node_dto`: the root MFT record number **exists as a named constant** (`ntfs::ROOT_RECORD`) but the IPC layer re-hardcodes `5`. → import/re-derive `ROOT_RECORD` (no behavior change).
- **5.10 [MINOR] `results.rs:515,516,524`** — `64 * 1024` text/hex preview body cap, distinct from the *named* `PREVIEW_MAX_BYTES = 256 * 1024` (16). → `PREVIEW_BODY_MAX_BYTES: u64 = 64 * 1024` + rationale (preview payload weight vs. full-file hash which is why the 256KB file cap exists separately).
- **5.11 [MINOR] `results.rs:266`** — `page.limit.clamp(1, 10_000)` → `PAGE_LIMIT_MAX` (source: connector contract pagination limits — cite contract.ts).
- **5.12 [MINOR] `results.rs:402,407`** — tree page `500` literals alongside the named `REPORT_ITEM_CAP: usize = 500` (17). These are semantically a *different* cap (tree children vs. report rows) that coincidentally equals 500. → `TREE_CHILDREN_MAX: usize = 500`; do **not** reuse `REPORT_ITEM_CAP` (that would couple two independent bounds).
- **5.13 [MINOR] `recover/mod.rs:62`** — `for n in 2..10_000u32` collision-suffix range → `COLLISION_SUFFIX_MAX: u32 = 10_000` + rationale (Windows filename-length bound makes more suffixes meaningless).
- **5.14 [MINOR] `recover/mod.rs:152`** — `format!(".dwtmp-{}-{}", ROOT_RECORD, node.record)`: **misuse of a constant** — `ROOT_RECORD` (value 5, the *root directory's MFT record*) is interpolated as a temp-file name component, producing `.dwtmp-5-<record>`. Nothing about the temp name relates to record 5. → `RECOVERY_TMP_PREFIX: &str = ".dwtmp"` and format `{prefix}-{record}`. Filename-visible string changes — flag (benign, but it is a written artifact name).
- **5.15 [MINOR] `recover/mod.rs:165`** — `vec![0u8; 128 * 1024]` verify buffer → `VERIFY_BUF_BYTES: usize = 128 * 1024` (any size ≥ sector works; 128KB is a cache-friendly choice — cite).
- **5.16 [MINOR] `state.rs:772`** — `let record_size_hint = 1024u64;` — used to synthesize `bytes_scanned` progress from records done; assumes 1KB MFT records, and `run_scan` *has* `volume.size` and later the real `ntfs.boot.record_size` (800). → use `ntfs.boot.record_size` after open, or name the hint + comment. Affects reported progress numbers only (behavior-visible in progress events — flag).
- **5.17 [MINOR] `state.rs:1040,1057`** — boot-signature literals `&boot[3..11] == b"NTFS    " && boot[510] == 0x55 && boot[511] == 0xAA` duplicated from `partitions::probe_ntfs` (182-185) and `boot.rs:49-53`. → reuse `probe_ntfs`/`BootSector::parse` or a shared `is_ntfs_boot(&[u8])` helper — removes three copies of the same check. (Refactor; behavior identical because all three copies encode the same test.)
- **5.18 [MINOR] `state.rs:188`** — `sector: 512` hard-coded in `register_image` while `ImageDevice::sector_size()` exists and returns 512 → read from the device.
- **5.19 [MINOR] `state.rs:968`** — `for i in 0..26u32` (drive letters) → `N_DRIVE_LETTERS: u32 = 26` (source: `GetLogicalDrives` bitmask covers A..Z).
- **5.20 [MINOR] `raw.rs:87`** — scratch buffer `AlignedBuf::new(1024 * 1024, …)` → `SCRATCH_BYTES: usize = 1024 * 1024` + rationale (max single aligned chunk per read; ≥ largest engine transfer).
- **5.21 [MINOR] `raw.rs:268`** — `for n in 0..32u32` physical-drive probe → `MAX_PHYSICAL_DRIVES: u32 = 32` + source note (there is no hard Windows cap; 32 is a practical bound — the doc comment at 264 says `\PhysicalDrive0..=31`, keep the two in sync).
- **5.22 [MINOR] `device/mod.rs:66-70,92-93`** — `ImageDevice` sector sizes hard-coded `512` ×4 → `IMAGE_SECTOR_SIZE: u32 = 512` + "files carry no geometry; 512 is the NTFS minimum" comment.
- **5.23 [MINOR] `testkit/lib.rs`** — `build_record` hard-codes `1024` (210, 225) while `build` defines `RS = 1024` (257) — the two must stay in sync for the USA fixup math; hoist `RS`/`CS` to module consts and pass/derive. Resident bound `400` (390) → `RESIDENT_MAX_BYTES` with derivation (1024 − 0x18 attr header − filename attr ≈ 400 safe ceiling) + `# Panics`. `seed.rs` MBR offset `446` (37) same as 5.6. Layout literals `0x18/0x40/USN 3` mostly *do* carry inline comments (`lib.rs:133,159,170,226,183,247`) — that's the convention to extend, not a defect.
- **5.24 [MINOR] `results.rs:118`** — `31_556_952` / `2_629_800` approximations: the comment explains day-granularity intent (good); name them (`MILLIS_PER_AVG_YEAR`, `MILLIS_PER_AVG_MONTH`) and note they're Gregorian averages so reviewers don't "fix" them to 31_536_000.

---

## Class 6 — Overly long functions / functions doing more than one thing

Measured by brace-matched span (scripted). Threshold applied: flag ≥60 lines or ≥3 distinct responsibilities.

| # | Finding | Lines | Responsibilities currently mixed | Proposed split |
|---|---|---|---|---|
| 6.1 | [MINOR] `testkit/lib.rs:255` `build` | 217 | layout math; run allocation; metadata records; file records+data; bitmap marking | `plan_layout(files) -> Layout`; `allocate_runs(files, layout) -> Vec<Runs>`; `metadata_records(&layout)`; `file_records(files, runs)`; `write_data(&mut image, …)`; `mark_bitmap(&mut bits, …)` |
| 6.2 | [MINOR] `testkit/bin/dw-e2e.rs:386` `run_recover_cmd` | 211 | arg parsing; manifest loading; 4 expect-strategies (`gone`, `live/deleted`, `recycle`, unknown); totals; results JSON | `RecoverArgs::parse`; `load_manifest`; `verify_gone/verify_path_entry/verify_recycle` each returning `EntryResult`; `summarize(results) -> RecoverResults` |
| 6.3 | [MINOR] `ipc/results.rs:641` `run_recovery` | 160 | per-item lookup; collision policy; recover+classify outcome; report construction; final broadcast | `resolve_item(job, node_id) -> (node, path)`; `apply_collision(&target, policy) -> Verdict`; `recover_one(...)`; `finalize_report(...)` (also fixes the `handle_item` closure redefined per iteration) |
| 6.4 | [MINOR] `ipc/state.rs:765` `run_scan` | 122 | progress priming; volume open; two closures wiring the walk; tree build; path attach; finish | `open_volume(job, dev, volume) -> Arc<NtfsVolume>`; `make_callbacks(job, started) -> (on_node, on_progress)`; `attach_paths(job, entries)` |
| 6.5 | [MINOR] `core/scan/mod.rs:178` `node_from_record` | 117 | header/attr iteration; $FILE_NAME extraction; $SI time extraction; $DATA resident/non-resident extraction; confidence; node assembly | `std_info_times(attrs,buf) -> FileTimes`; `data_attr(attrs, buf) -> (runs, resident, size, initialized, sparse)`; keep assembly here |
| 6.6 | [MINOR] `core/ntfs/attribute.rs:84` `iterate` | 95 | resident decode; non-resident decode; loop bookkeeping | `decode_resident(buf, off, len) -> Resident`; `decode_non_resident(buf, off, len, end) -> NonResident` |
| 6.7 | [MINOR] `core/scan/mod.rs:99` `quick_scan` | 78 | pause/cancel handling; record fetch; fixup; corrupt/unused classification; node emission; progress cadence | `fn classify_record(volume, n, buf) -> RecordOutcome {Node(..), Unused, Corrupt, Torn}` — the loop keeps only pause/cancel + callbacks |
| 6.8 | [MINOR] `ipc/results.rs:126` `filter_matches` | 77 | node-id scope; empty-file; search; categories; extensions; origins; size; date | `scope_matches`, `text_matches`, `range_matches` sub-predicates composed by `filter_matches` |
| 6.9 | [MINOR] `ipc/results.rs:554` `start_recovery` | 75 | repair-option gate; selection resolution (nodes vs all+filter); destination validation; handle construction; spawn | `resolve_selection(job, selection) -> Vec<String>`; `spawn_recovery(...)` |
| 6.10 | [MINOR] `ipc/results.rs:363` `path_tree` | 70 | base-path parsing; child aggregation (two branches); TreeNode assembly | `aggregate_children(dtos, base) -> BTreeMap<…>`; `tree_nodes(children, base)` |
| 6.11 | [MINOR] `ipc/state.rs:447` `load_session` | 66 | path resolution; version validation; job hydration (nodes→dtos→index→paths ×4 locks); status finalization; insert | `resolve_session_path(sessions_dir, path)`; `hydrate_job(job, session)`; note: it also always sets status `"completed"` even when the saved session was cancelled/partial (`meta.completed` is ignored at 498) — surface that explicitly when splitting |
| 6.12 | [MINOR] `ipc/results.rs:472` `request_preview` | 61 | node lookup+directory gate; size gate; volume read; text-vs-hex payload shaping | `read_preview_bytes(job, node) -> Vec<u8>`; `shape_preview(bytes, ext) -> PreviewPayload` |

Not flagged (checked): `build_paths` (39) / `resolve_path` (41) — cohesive; `query_results` (35) — single query pipeline; `filter_matches`'s sibling `sort_nodes` (29); `dry_run_repair` (41) — small, but see 5.17 duplication; `start_scan` (26) — fine.

---

## Class 7 — Public API without doc comments; missing `# Errors` / `# Panics`

### 7.1 [MINOR] 178 `pub` items without `///` — breakdown and convention decision

Scripted count (pub fn/struct/enum/trait/const/type without a preceding `///`), excluding the `dw-e2e` binary: **178 total** — `dto.rs` 33, `state.rs` 23, `ntfs/attribute.rs` 19, `ntfs/mod.rs` 15, `results.rs` 14, `scan/mod.rs` 10, `device/mod.rs` 9, `filename.rs` 8, `session/mod.rs` 8, `testkit/lib.rs` 7, `record.rs` 6, `ipc/lib.rs` 5, `runlist.rs` 4, `partitions.rs` 3, `boot.rs` 3, `bitmap.rs` 3, `mft.rs` 3, `error.rs` 2, `raw.rs` 1, `recover/mod.rs` 1, `seed.rs` 1.

Convention decision needed (recorded, not decided here):
- **DTOs (`dto.rs`, 33):** mirror `ui/src/connector/contract.ts` field-for-field; several value-range inline comments already exist (`kind`, `origin`, `state`, `collision`). Honest judgement: field-level `///` on all 33 structs duplicates the contract file and invites drift. Acceptable convention: module doc (exists, dto.rs:1-5) + inline value-range comments + a pointer to contract.ts as the source of truth — write that convention down explicitly.
- **Engine layout constants/fns (`attribute.rs`, `ntfs/mod.rs`, `record.rs`, `filename.rs`, `boot.rs` …):** these are the ones that genuinely need docs — e.g. `pub const ATTR_*` (attribute.rs:8-16), `ROOT_RECORD..BITMAP_RECORD` (ntfs/mod.rs:25-31), `read_u16/32/64` (58-73), `BootSector`'s 10 undocumented pub fields (11-21), `apply_fixup` is the only one with a real doc (77-79). Each parse fn should carry layout citations like the module headers do.
- **IPC surface (`state.rs` 23 + `results.rs` 14):** `AppState`'s command-mirror methods and the free functions (`query_results`, `count_results`, `get_node_detail`, `get_result_tree`, `request_preview`, `start_recovery`) have no docs; they are the crate's only real API for the shell.

### 7.2 [MINOR] `Result`-returning pub fns without `# Errors` sections

All of: `BootSector::parse` (documents what it validates, not what it returns), `runlist::decode`, `filename::parse`, `parse_attr_list`, `MftReader::from_boot/read_record*`, `ClusterBitmap::load`, `SessionStore::*`, `quick_scan` (has a good doc, no `# Errors`), `parse_partitions`, `recover_file`, `read_data`, `AppState::*` where they return `IpcResult`, `query_results`/`request_preview`/`start_recovery`. The convention (thiserror + `# Errors`) is stated nowhere. Fix: adopt "`# Errors` on every `fn … -> Result<…>`" as a crate rule in AGENTS.md and backfill the list above.

### 7.3 [MINOR] Failable-by-panic pub fns without `# Panics`

`AlignedBuf::new` (assert — 3.1), `testkit::build` (two asserts — 3.2), `SeedFile::new/deleted/fragmented` undocumented, `e2e_specs` undocumented.

### 7.4 [MINOR] Undocumented non-obvious pub field: `FileNode.resident: Option<(usize, u32)>`

`scan/mod.rs:38`. The tuple is `(content_offset, content_len)` — discoverable only by reading `node_from_record` (233) and `recover/mod.rs:94`. Same for `runs: Option<Vec<DataRun>>` (why Option). These are the engine's core data contract and deserve field docs more than the DTOs do.

### 7.5 [MINOR] Positive note — docs that do exist are high quality

`quick_scan`, `build_paths`, `probe_ntfs`, `with_ntfs_probes`, `sanitize_name`, `assert_no_overlap`, `apply_fixup`, `namespace_rank/choose`, `iso8601`, module headers of every core file — all accurate, all citing sources. The gap is coverage, not quality.

---

## Class 8 — Private/inline docs that say X while the code does Y

### 8.1 [MAJOR] `dry_run_repair` doc claims an "MFT record 0" check that does not exist

`crates/diskwizard-ipc/src/state.rs:1031-1033`:

```rust
/// Real repair dry-run: boot sector, backup DBR and MFT record 0 checks
/// against the actual volume. The WRITE path (apply/undo) is deliberately
```

The function (1034-1074) checks the boot sector and the backup DBR — there is **no MFT record 0 read anywhere in it**. A maintainer (or a user reading the UI's repair panel copy derived from this) believes the $MFT is validated. Fix: correct the doc, or implement the check if the doc reflects intended behavior (decision needed; doc-fix is behavior-neutral).

### 8.2 [MINOR] Leftover noise comment referencing removed code

`crates/diskwizard-ipc/src/results.rs:921`:
```rust
// lock_compat: placeholder module reference removed below.
```
Nothing is "below". Delete.

### 8.3 [MINOR] `ui/src-tauri` shell docs describe a future that already happened

`ui/src-tauri/src/commands/mod.rs:1-5`:
```rust
//! Thin shell commands for the future real connector adapter.
//!
//! Contract mirror: `RecoveryConnector` (src/connector/contract.ts) — System
//! domain. These commands are the Rust side that `connector/tauri/` will invoke
//! once the engine integration session wires the real bridge.
```
The real bridge **is** wired (T15, commit 49d18b4) — but through the *root* `src-tauri` (identifier `com.heicfast.diskwizard`), not this crate (`com.heicfast.recoverywizard`). `reveal_in_explorer`/`path_exists`/`app_environment` have zero references in `ui/src` (verified: `rg` exit 1). The docs actively misdirect: they imply this crate is on the live path. See 9.6.

### 8.4 [MINOR] Call-site comment overstates what `validate_destination_real` does

`crates/diskwizard-ipc/src/results.rs:586-587`:
```rust
    // Validate destination: real, writable, never the source.
    let (ids, filter_for_all) = ...
```
(immediately before) and the function at 630 takes `_job: &ScanJobHandle` and checks creatable+writable only — the "never the source" half happens later, per-file, in `recover_file → assert_no_overlap`. Fix: reword the comment to say writability here, overlap at recovery time; remove `_job` (9.5).

---

## Class 9 — Dead parameters, ignored arguments, dead code

- **9.1 [MAJOR] `node_from_record` ignores `_volume`** — `scan/mod.rs:179`: `fn node_from_record(_volume: &NtfsVolume, n: u64, buf: &[u8], bitmap: Option<&ClusterBitmap>)`. Confirmed: no use of `_volume` in the body. Either remove the parameter (touching 3 call sites incl. testkit path? — verified: only `quick_scan` calls it) or use it. Suspect from brief: **confirmed**.
- **9.2 [MINOR] `confidence_for` ignores `_is_directory`** — `scan/mod.rs:300`. Confirmed dead; the doc comment above it (296-298) doesn't mention directory state, so remove the param. **Confirmed.**
- **9.3 [MINOR] `parse_mbr` reads `status` then discards it** — `partitions.rs:78` `let status = sector[base];` … `:96` `let _ = status;`. Suspect from brief: **confirmed** — delete both lines (pure removal, no behavior change).
- **9.4 [MAJOR] `scan_failed` ignores `message`** — covered as 4.1 (counted there; cross-reference).
- **9.5 [MINOR] `finish_scan` ignores `_volume`** — `state.rs:908`: `fn finish_scan(state: Weak<AppState>, job: Arc<ScanJobHandle>, status: &str, _volume: Arc<NtfsVolume>)`. Callers pass the live `ntfs` (859, 885). Remove the param or use it; removal is a 2-site mechanical edit.
- **9.6 [MAJOR] The entire `ui/src-tauri` crate is dead code** — separate Tauri app (`Recovery Wizard`, port 1420, identifier `com.heicfast.recoverywizard`) superseded by the root `src-tauri` (`DiskWizard`, port 5173, serves `../ui/dist`). Its three commands are invoked nowhere in `ui/src` or `ui/tests` (rg: no matches). Its `webview_version: String::from("webview2")` (commands/system.rs:56) is a hard-coded "environment" value that is wrong on non-Windows — a simulated number in a product that forbids them. Decision needed: delete the crate, or mark it explicitly as the pre-bridge reference shell. Until decided, at minimum fix the stale docs (8.3).
- **9.7 [MINOR] `testkit/lib.rs:291-299` — `let _ = i;`** — the `enumerate()` index is unused in the second allocation loop; drop `.enumerate()` and the `let _ = i;`.
- **9.8 [MINOR] `core::session::SessionStore` is public engine API with zero product callers** — the IPC layer uses its own JSON `.rsf` format (`state.rs:569-576 SessionFile`). Only `tests/seeded_image.rs` + its own unit tests use it. Not "dead" (tested, public surface, plausibly the roadmap resumable store), but the duplication of session persistence (SQLite vs JSON) is undocumented — record the intended role in the module doc or remove it.
- **9.9 [MINOR] `classify::sniff` has no production caller** — only its own unit test. The doc calls it honest-but-unused; keep only if the preview roadmap (content-based preview) needs it — otherwise gate it `#[cfg(any(test, feature = …))]` or document its roadmap role.
- **9.10 [MINOR] `validate_destination` command ignores `_source_device_id`** — `src-tauri/src/commands.rs:397`. Contract-mandated parameter (connector signature) — cannot remove; document *why* it is unused (overlap check is engine-side per-file) at the parameter.
- **9.11 [OK] `raw.rs:282-285` `_overlapped_shape_note`** — `#[allow(dead_code)]` compile-time reference for the roadmap design, with an explanatory comment. Intentional; fine.

---

## Class 10 — Concurrency-quality smells

### 10.1 [MAJOR] `broadcast_progress` sends to subscribers while holding the `sinks` lock

`crates/diskwizard-ipc/src/state.rs:690-701`:

```rust
    fn broadcast_progress(&self) {
        let event = self.snapshot_progress();
        if let Ok(mut sinks) = self.sinks.lock() {
            sinks.retain(|w| match w.upgrade() {
                Some(s) => {
                    s.send(&event);
                    true
                }
```

`s.send(&event)` runs under the lock. The production sink is `ChannelScanSink` → `tauri::ipc::Channel::send` (serializes + posts into the webview IPC — synchronous work whose latency is bounded only by the webview). A slow or wedged subscriber blocks: every other subscriber, `retain`, and — because `pause_scan`/`resume_scan`/`subscribe_scan` all call `broadcast_progress` (360, 371, 399) — the **pause/resume/subscribe commands themselves**. Fix (behavior-preserving): clone the upgraded `Vec<Arc<dyn …>>` under the lock, send after dropping the guard, then prune dead Weak refs in a second short critical section.

### 10.2 Verified-good: what is *not* held across a scan (recorded to close the brief's question)

`AppState.inner` is **not** held while a scan runs: `start_scan` takes it only to insert the job handle (332-335) and releases before `thread::spawn`; `refresh_devices` runs the whole physical enumeration *before* taking `inner` (199-205); `find_volume` copies out an `Arc<dyn Device>` and returns. The scan thread runs purely on `ScanJobHandle`'s per-field mutexes. This is the right shape — worth a doc comment stating the invariant.

### 10.3 [MINOR] `ImageDevice` file `Mutex` held across seek+read I/O; `RawDevice` scratch `Mutex` across the whole aligned-read loop

`device/mod.rs:79-84`; `raw.rs:217-240`. Judgement: for `ImageDevice` the lock *is* the correctness mechanism (seek+read on the shared `File` pointer — same non-atomicity as `RawDevice`'s seek+read), so this is a single-reader-by-design discipline, not a defect; but it caps engine read concurrency at 1 by construction. Document the intent at both mutexes ("serializes all reads; required for seek+read atomicity; single-reader is deliberate v1 scope").

### 10.4 [MINOR] Pause is a 25 ms sleep-polling loop

`scan/mod.rs:115-117` (quoted in class 5.4). Bounded cost (~40 wakeups/s), correctness fine (cancel wins). A `Condvar` would make it event-driven; if kept, name the constant and document why polling is acceptable. No channels (`std::sync::mpsc`/crossbeam) exist unused anywhere — checked.

### 10.5 [MINOR] Three different lock-poisoning policies in one crate

`state.rs` `lock()` helper → `IpcError`; `state.rs` scan thread → `.expect` (panic); `results.rs` → `into_inner()` recovery. Pick one (recommend `into_inner()` everywhere the guarded data is always readable: plain collections/strings) and apply it crate-wide. Cross-ref 2.1/2.2.

### 10.6 [MINOR] Recovery sinks are strong `Arc`s that are never pruned (asymmetric with scan sinks)

`results.rs:546` `sinks: Mutex<Vec<Arc<dyn RecoveryProgressSink>>>` vs `state.rs:599` `sinks: Mutex<Vec<Weak<dyn ScanProgressSink>>>`. Scans have `unsubscribe_scan` + `retain`-on-upgrade pruning; recoveries have neither (no `unsubscribe_recovery` command exists). Long-lived processes accumulate one sink per subscribe. Fix: mirror the Weak pattern or add the unsubscribe op (contract addition — flag).

### 10.7 [MINOR] `on_node` takes four mutex locks per scanned record

`state.rs:811-814` (quoted in 2.1). On a 1M-record MFT that is 4M lock/unlock round trips on the hot walk. Batching under one guard or collapsing the four parallel collections into one struct behind one lock removes the overhead; refactoring opportunity, no behavior change, covered by 6.4's split.

### 10.8 [MINOR] `query_results`/`count_results` clone the entire `dtos` Vec on every call

`results.rs:253-257`, `283-287`: the full result set is cloned per query (the Tauri shell calls `query_results` on every filter keystroke per the connector). Correct but O(n) per query. Options: filter under a read lock and clone only the page, or snapshot `Arc<Vec<_>>` on scan completion. Performance note; behavior-preserving.

### 10.9 [MINOR] `RecoveryJobHandle::snapshot_progress`/`broadcast_recovery` hardcode `failed_count: 0, skipped_count: 0` (results.rs:871-872, 907-908) while `items` holds the real counts — the progress event under-reports. Informational cross-ref to 4.3; fix = count from `items` under its lock. Also note the two functions duplicate the same event-construction block.

---

## Fix list in priority order (safety → correctness → consistency → cosmetics)

*The rule for this list: no behavior change. Items whose honest fix necessarily changes behavior are marked ⚠ with the specific change; they need an explicit go-ahead and test coverage before landing.*

**Safety / honesty of the unsafe layer**
1. Add `// SAFETY:` comments to the three undocumented `unsafe` blocks in `state.rs:940, 967, 980` (NUL-terminated `wide`, buffer outlives the call, valid out-pointers). Comment-only.
2. Complete the `Send/Sync` SAFETY comment in `raw.rs:46-49` and reword the struct note at `34-36`: name `read_at`'s `scratch` lock as the code maintaining seek+read atomicity. Comment-only.
3. Collapse the duplicated `GetDiskFreeSpaceExW` blocks into one documented helper. Refactor, no behavior change.

**Correctness-adjacent (doc-vs-code truth)**
4. Fix `dry_run_repair`'s doc (state.rs:1031) — remove "MFT record 0" or implement the check (⚠ if implemented). Doc-only version is safe.
5. Delete the dead `checked_add(0)` block in `recover/mod.rs:157-159`. No behavior change.
6. Remove the misleading `ROOT_RECORD` interpolation in the temp-file name (recover/mod.rs:152) — ⚠ changes artifact filename `.dwtmp-5-N` → `.dwtmp-N`; benign but visible on disk.
7. `mft.rs:79` pass `boot.bytes_per_sector` into `data_runs_of_record0` — ⚠ behavior change on 4Kn volumes only (from open-failure to success); needs real-device verification.

**Honesty of the error surface (the product's own invariant)**
8. Stop discarding scan failure reasons: record `message` in `scan_failed` (state.rs:888) — ⚠ additive DTO/ScanState field (wire shape), or minimally `tracing::error!` it; must not stay as-is.
9. Preserve `IpcError.message` in failed `RecoveryItem`s (results.rs:758) — ⚠ additive DTO field; check UI tolerance for new fields.
10. Widen `From<Error> for IpcError` beyond `"unknown"` (lib.rs:54) — ⚠ contract-sensitive codes; requires contract.ts review first.
11. Catalog-migrate `Error::parse` misuses (4.4 table) to `Device`/`Bounds`/`Limit` variants — ⚠ user-visible Display strings change; do as one reviewed change.
12. Add payload to `Error::Runlist{context, offset}` and `Error::Limit{context, value, bound}` — ⚠ enum shape change, internal.

**Panic-surface hygiene**
13. Replace the 18 scan-thread `.expect("job lock")` with `into_inner()` recovery (2.1) — ⚠ only affects already-poisoned runs.
14. `insert_recovery` → return `IpcResult<()>` (2.2) — ⚠ signature change, one call site.
15. `AlignedBuf::new`: validate pow-2 sector in `RawDevice::open` and document `# Panics` (3.1) — ⚠ panic becomes typed error on garbage geometry.
16. `build_paths` unwrap → `expect` with invariant message or `if let` (2.4). No behavior change.

**Dead parameters / dead code (all zero-behavior-change)**
17. Remove `_volume` from `node_from_record`, `_is_directory` from `confidence_for`, `status` lines in `parse_mbr`, `_volume` from `finish_scan`, `_job` from `validate_destination_real`, `let _ = i` in testkit; correct the `validate_destination_real` comment.
18. Decide on `ui/src-tauri` (delete or explicitly label legacy) — blocked on a product decision; fix its stale docs meanwhile.
19. Document `SessionStore`'s intended role vs the `.rsf` JSON format, or remove the module.
20. `RecordingScanSink`/`RecordingRecoverySink`: `unwrap` → `into_inner()`.

**Concurrency**
21. `broadcast_progress`: snapshot sinks under lock, send outside (10.1). Behavior-preserving; verify with bridge tests.
22. Unify the lock-poisoning policy crate-wide (10.5).
23. Document the intentional single-reader mutex discipline (10.3) and the not-held-during-scan invariant (10.2). Comment-only.
24. Name + document the 25 ms pause poll (or Condvar) — ⚠ Condvar swap is a behavioral refinement; constant+comment is free.

**Magic numbers (mechanical, no behavior change; names per class 5)**
25. 5.2-5.22 constant extractions; reuse `ROOT_RECORD` in `node_dto` (5.9); hoist testkit `RS/CS` (5.23); name `400`/`10_000`/`128*1024`/`64*1024`/`500`/`10_000-page`/`26`/`32`/`1024*1024`/`2..10_000` with their source citations.

**Structure / docs (cosmetics)**
26. Function splits per class 6 table (6.1-6.12) — pure refactors behind the existing tests.
27. Backfill `///` docs per class 7 conventions decision (record the DTO convention first), `# Errors` on Result-returning pub fns, `# Panics` on asserting fns.
28. Delete the noise comment `results.rs:921` (8.2).

---

**Verification artifacts:** `cargo clippy --all-targets -- -D warnings` → green (default members: core, ipc, testkit; exit 0, zero warnings) after installing the missing clippy component for toolchain 1.100.1. `src-tauri`/`ui/src-tauri` not compiled on this Linux host per workspace default-members policy.

**No product code was changed during this audit.**
