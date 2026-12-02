> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/AUDIT-PRIVILEGE.md`.
> Point-in-time privilege audit; the decisions live on in docs/ADR/0002-privilege-model.md.
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# AUDIT-PRIVILEGE — Privilege model, current state (Audit Agent E)

- **Scope**: every operation in the product tree — 37 `#[tauri::command]`s in the shipped shell
  (`src-tauri`), the `diskwizard-ipc` bridge, the `diskwizard-core` engine, the UI connector, both
  Tauri shells' packaging/manifests, capabilities, CI workflows, and git history of elevation code.
- **HEAD**: `f2df3d5` (branch `main`, clean tree — verified `git rev-parse HEAD` + `git status`).
- **Method**: full-source read of every relevant file with `file:line` citations; exhaustive
  token search (`requireAdministrator|asInvoker|highestAvailable|requestedExecutionLevel|runas|`
  `ShellExecute|elevat|UAC|admin|allowElevation|app_manifest|WindowsAttributes`) over the working
  tree *and* `git log --all -S`; Microsoft-doc grounding fetched live from learn.microsoft.com
  (CreateFileW, Naming a File, Application Manifests) on the audit date; tauri-build 2.8.0's default
  manifest verified from source at tag `tauri-build-v2.8.0`. No product code changed.
- **Date**: 2026-12-01.

---

## 1. Central findings

### 1.1 Nothing in the current tree requests elevation — the app is de-facto `asInvoker`

**Baseline claim: CONFIRMED.** Exhaustive search over the working tree (excluding `worklog/`,
evidence PNGs/JSON, lockfiles) finds **zero** elevation requests in product code, packaging, or CI:

- **Manifests**: both Tauri build scripts are the plain default — `src-tauri/build.rs:1-3` and
  `ui/src-tauri/build.rs:1-3` are bare `tauri_build::build();`. No
  `tauri_build::Attributes`, no `.windows_attributes(...)`, no `.app_manifest(...)` anywhere
  (rg over the tree: the only hits for those tokens are this worklog's own session prompt and
  `worklog.md:42` history notes).
- **tauri-build default**: tauri-build 2.8.0 (Cargo.lock:3163-3164) embeds
  `crates/tauri-build/src/windows-app-manifest.xml` by default (lib.rs:360:
  `app_manifest: Some(include_str!("windows-app-manifest.xml").into())`), and that default file
  contains **no `<trustInfo>/<requestedExecutionLevel>` node at all** — only the
  Common-Controls dependency (verified from the upstream source at tag `tauri-build-v2.8.0`).
  Consequence: the exe carries no UAC fragment → Windows starts it with the invoker's token; a
  standard user's launch is never elevated, and there is no UAC prompt at launch. Microsoft
  "Application Manifests" (learn.microsoft.com/en-us/windows/win32/sbscs/application-manifests,
  verified 2026-12-01) defines the levels — `asInvoker`: "The application runs at the same
  permission level as the process that started it" — and notes omitting the node leaves legacy
  file/registry virtualization enabled; the practical effect here is asInvoker-equivalent with no
  elevation request.
- **tauri.conf.json**: root `src-tauri/tauri.conf.json` (bundle targets `nsis`, no elevation
  fields) and `ui/src-tauri/tauri.conf.json:42-51` (nsis `installMode: "both"`, no elevation
  fields). No MSIX config exists in the current tree — the old `packaging/msix/` was deleted
  (see §5).
- **Capabilities**: `src-tauri/capabilities/default.json` = `core:default` only;
  `ui/src-tauri/capabilities/default.json` = `core:default` + dialog/opener/window permissions.
  Nothing elevation-related (these are Tauri IPC permission sets, not OS privileges).
- **CI / PowerShell**: no `runas`, no `ShellExecute`, no elevation in `.github/workflows/*.yml`
  or `crates/diskwizard-testkit/windows-e2e/*.ps1`.
- **UI**: no admin-shield remnant. The old root demo app's splash "with breathing logo + admin
  shield" (`worklog.md:17`) is gone with that app; current `ui/src` has no splash at all — the
  router mounts straight into `HomePage` (`ui/src/app/router.tsx:31`). The only `Shield*` icons in
  the UI are lucide icons on the Health/Repair/Backup pages, unrelated to elevation. The only
  "elevat*" hits in `ui/src` are CSS shadow tokens (`--surface-elevated`).
- **No elevation seam in the backend**: no `is_elevated`, no `restart_as_admin`, no
  `CheckTokenMembership`/`IsUserAnAdmin` anywhere in `crates/`, `src-tauri/`, `ui/src-tauri/`
  (rg: no match). No retry-with-elevation anywhere (there is nothing to retry with — verified).

### 1.2 THE CENTRAL DEFECT: a standard user gets a silent empty device list

A non-elevated user cannot distinguish **"no disks"**, **"not elevated"**, and **"every open
failed"**. Exact trace, every hop verified:

1. `RawDevice::open` calls `CreateFileW(PCWSTR, GENERIC_READ.0,
   FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0), None, OPEN_EXISTING,
   FILE_FLAGS_AND_ATTRIBUTES(0), None)` on `\\.\PhysicalDriveN`
   (`crates/diskwizard-core/src/device/raw.rs:56-71`). For a standard user every one of these
   calls fails with `ERROR_ACCESS_DENIED` (Microsoft CreateFileW docs — see §1.3) and is converted
   to `Error::Io(... "CreateFileW({path}): {e}")` (raw.rs:71).
2. `enumerate_physical_drives()` probes `\\.\PhysicalDrive0..=31` and **swallows every failure**:
   `Err(_) => tracing::debug!(path, "physical drive not openable; skipping")` (raw.rs:268-274).
   Access-denied is logged at DEBUG level — invisible in a default release build — and the loop
   simply yields fewer/no descriptors. The OS error code is discarded; the failure is
   indistinguishable from "drive slot empty".
3. `diskwizard_core::device::list_devices()` on Windows is just that function
   (`crates/diskwizard-core/src/device/mod.rs:194-203`) → `Ok(Vec::new())` for a standard user.
4. `diskwizard-ipc`: `AppState::list_devices → refresh_devices_if_needed → refresh_devices →
   enumerate_physical` (`crates/diskwizard-ipc/src/state.rs:247-249, 308-312, 199-206`). The
   `#[cfg(windows)]` loop body (state.rs:56-97) never executes over an empty set, so zero
   partition probes, zero `$Bitmap` reads. Result: `Ok(Vec<Device>)` — an **empty list, typed as
   success**.
5. `src-tauri/src/commands.rs:44-47` (`list_devices`) returns it as `Ok(vec![])`.
6. The real adapter passes it through verbatim: `listDevices: async () => [...(await
   call<readonly Device[]>('list_devices'))]` (`ui/src/connector/tauri/tauri-connector.ts:160`).
   `wrapError` (tauri-connector.ts:83-94) only maps thrown errors — a successful empty array is
   not an error.
7. `useDevices` (`ui/src/queries/devices.ts:5-10`) is a plain query — it succeeds with `[]`.
   `HomePage` derives `devices = devicesQuery.data ?? []` → `physical = []`
   (`ui/src/features/device-selection/home-page.tsx:77-81`).
8. Because `physical.length === 0`, the page renders the generic empty state: `EmptyState` with
   `t('home.emptyTitle')` / `t('home.emptyBody')` and a Refresh button
   (home-page.tsx:178-190). Copy: **"No drives found — Connect a drive and refresh, or choose a
   specific folder to search."** (`ui/src/i18n/en.ts:104-105`; zh-CN equivalent).
9. The refresh loop re-runs the same chain and returns `[]` again — the user can click forever.

**The dead contract surface that was designed for exactly this case**: the connector contract has
`DeviceStatus = 'ok' | 'permission-denied' | 'disconnected' | 'locked'`
(`ui/src/connector/contract.ts:41`) and `ConnectorErrorCode 'device-permission'` (contract.ts:58;
listed as a mappable code in tauri-connector.ts:48) — but **the real backend never produces either
one** (rg `device-permission|permission-denied` over `crates/`, `src-tauri/`, `ui/src-tauri/`:
no match). Every `Device`/`Volume` the IPC layer builds carries a hardcoded `status: "ok".into()`
(state.rs:273 and state.rs:291). Only the mock connector fabricates the state
(`ui/src/connector/mock/mock-connector.ts:284-285, 356-357`, surfaced by the dev panel's
`'permission-denied'` scenario, `ui/src/features/dev-panel/dev-panel.tsx:25`). The home page even
has the ready-made UI for it — the lock-icon warning banner `t('home.permissionDenied')` =
"Access needs administrator approval" (home-page.tsx:192-196, 227-232;
`ui/src/i18n/en.ts:102`, zh-CN:103 `需要管理员权限`) — and the i18n key
`errors.devicePermission` ("The system denied access to this device", en.ts:469) — all
unreachable against the real engine. The IPC type system currently cannot express "N drives
exist but all opens were denied": `enumerate_physical_drives` erases that fact before the first
DTO is built.

**Related honesty gaps on the same boundary** (same root cause — OS errors discarded):

- `scan_failed` sets `FailureInfo.code: "unknown"` and literally drops the engine message
  (`let _ = message;`, state.rs:888-902), so even an elevated user whose device errors mid-scan
  gets an unexplained "failed".
- `ScanProgressEvent.device_connected` is hardcoded `true` (state.rs:622), so the scan page's
  "device lost" state (`progress?.deviceConnected === false && status === 'paused'`,
  `ui/src/features/scan-progress/scan-progress-page.tsx:78`) can never trigger.

### 1.3 What actually requires admin — the evidence chain + Microsoft citations

**Every raw-device-touching operation requires an elevated token.** The single kernel boundary is
`CreateFileW` on `\\.\PhysicalDriveN` with `GENERIC_READ` (raw.rs:60-70). Microsoft grounding
(fetched live 2026-12-01):

- **CreateFileW**, "Opening a volume or a drive (direct access, DASD)" remarks,
  learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew:
  > "The following requirements must be met for such a call to succeed: **The caller must have
  > administrative privileges.** … The dwCreationDisposition parameter must have the
  > OPEN_EXISTING flag."
  
  Also: "When opening a physical drive *x:*, the *lpFileName* string should be the following
  form: `\\.\PhysicalDriveX`. Hard disk numbers start at zero."
- **Naming a File**, learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file:
  > "The `\\.\` prefix will access the Win32 device namespace instead of the Win32 file
  > namespace. This is how access to physical disks and volumes is accomplished directly,
  > without going through the file system."

The repo's own `worklog/PLATFORM-DOCS.md` §1.1 (verified 2026-11-30) already records the same
quote; this audit re-verified it against the live page.

**Operations that hit that boundary today** (all fail for a standard user *at enumeration time*,
before the operation even starts):

| Operation | Chain to `\\.\PhysicalDriveN` |
|---|---|
| `list_devices`, `refresh_devices`, `get_device_info` | commands.rs:44-60 → state.rs:247-249/199-206/51-99 → device/mod.rs:194-203 → raw.rs:266-276 probe loop → raw.rs:56-71 `CreateFileW`; plus partition probes (`partitions.rs:56-130` reads at LBA 0/GPT header/boot sectors) and `$Bitmap` used-bytes reads (state.rs:116-124) on the *second* per-device open kept in the registry (state.rs:57-60) |
| `start_scan` | commands.rs:64-71 → state.rs:316-342 `find_volume` (device gone → `device-gone` if enumeration was empty) → `run_scan`: `NtfsVolume::open` (boot-sector read at 0, ntfs/mod.rs:93-98) + `quick_scan` MFT walk — every read via the held raw handle |
| `request_preview` | commands.rs:166-174 → results.rs:472-532 → `recover::read_data` (recover/mod.rs:72-135) → `volume.device.read_at` → raw handle |
| `start_recovery` (read side) | commands.rs:228-245 → results.rs:554-628 → `recover_file` → `read_data` (recover/mod.rs:139-161). *Write side is user-destination files — no admin, see §1.4* |
| `dry_run_repair` | commands.rs:318-324 → state.rs:1034-1074: `find_volume` + `dev.read_at` boot sector at volume offset (state.rs:1038-1040) + backup DBR at last sector (state.rs:1051-1058) |

Note the enumeration-time coupling: because devices enter the registry only through successful
`CreateFileW` opens, a standard user never even reaches these commands with a valid id — they fail
earlier with `device-gone` (state.rs:239-243).

**Operations that need no elevation** (verified — the standard-user-safe set): everything that
only touches the job registry, in-memory indexes, `%APPDATA%`, and user-writable destinations —
see the full table in §2.

### 1.4 Writers/destinations — all standard-user-suitable (by construction)

- **Sessions**: `sessions_dir` = Tauri `app_data_dir().join("sessions")`
  (`src-tauri/src/lib.rs:48-56`), i.e. `%APPDATA%\com.heicfast.diskwizard\sessions` on Windows —
  per-user Roaming, standard-user-writable. `save_session` does `create_dir_all` +
  `std::fs::write` of JSON `.rsf` files (state.rs:411-445); `list_sessions`/`load_session`/
  `get_session_meta` read the same tree (state.rs:447-547). No absolute-path requirement; the UI
  only ever passes bare names or `null` (`ui/src/queries/sessions.ts` → saveSession with `null`,
  `ui/src/features/results-explorer/results-explorer.tsx`).
- **Recovery destinations**: user-chosen. `validate_destination` (commands.rs:393-440) and
  `validate_destination_real` (results.rs:630-639) probe writability with a real
  `.dw-probe-<pid>` file; `recover_file` does `create_dir_all` + `.dwtmp-0-<record>` temp +
  atomic rename + post-write SHA-256 verify (recover/mod.rs:139-183). All std::fs against the
  destination — standard-user-fine for any user-writable path. **No path assumptions break for
  standard users**: nothing writes to Program Files, `C:\Windows`, or any machine location (rg
  over all write sites; the only machine namespace touched is `\\.\PhysicalDriveN` read-only).
  A standard user picking an admin-only destination gets an honest typed
  `destination-unwritable` / `errors.destinationUnwritable` (commands.rs:411-419).
- **Mount points / free space**: `GetLogicalDrives` + `GetDiskFreeSpaceExW` (state.rs:933-1009) —
  ordinary Win32 APIs, no elevation.
- **`open_path`**: spawns `explorer.exe` (state.rs:1013-1029) — standard-user operation.
- **Registry / services / drivers: none.** `get_driver_status` honestly reports no kernel driver
  (commands.rs:370-380); no `reg` access, no service install, no scheduled tasks anywhere.

---

## 2. Full operation inventory — 37 commands × privilege × standard-user outcome

Legend — **Priv**: `ADMIN` = requires an elevated token at some hop (the `\\.\PhysicalDriveN`
boundary or a registry handle that can only be obtained through it); `USER` = works for a
standard user; `PLATFORM` = platform-dependent/Windows-only behavior. "Std-user outcome" = what
the **current** build actually does when the process runs unelevated on Windows with disks
present.

| # | Command (`src-tauri/src/commands.rs`) | Priv | Std-user outcome today | Evidence |
|---|---|---|---|---|
| 1 | `list_devices` (44) | ADMIN | **Silent `Ok([])`** → UI "No drives found" (§1.2) | §1.2 chain |
| 2 | `get_device_info` (49) | ADMIN | `Err device-gone` "device not found" (enumeration empty) | state.rs:301-306 |
| 3 | `refresh_devices` (57) | ADMIN | Silent `Ok([])` (re-runs the same denied sweep) | state.rs:199-206, commands.rs:58-60 |
| 4 | `start_scan` (64) | ADMIN (device handle + reads) | `Err device-gone` "target device/volume not found" | state.rs:316-321, 239-243 |
| 5 | `pause_scan` (79) | USER | `Err scan-not-found` (no scans can exist) | state.rs:352-362, 344-350 |
| 6 | `resume_scan` (84) | USER | `Err scan-not-paused` | state.rs:364-373 |
| 7 | `cancel_scan` (89) | USER | `Err scan-not-running` | state.rs:375-388 |
| 8 | `get_scan_state` (94) | USER | `Err scan-not-found` | state.rs:390-393 |
| 9 | `subscribe_scan_progress` (102) | USER | `Err scan-not-found` | state.rs:395-401 |
| 10 | `unsubscribe_scan_progress` (111) | USER | `Err scan-not-found` | state.rs:403-407 |
| 11 | `get_result_tree` (121) | USER (in-memory) | `Err scan-not-found` | state.rs:344-350; results.rs:341- |
| 12 | `query_results` (132) | USER | `Err scan-not-found` | results.rs:246- |
| 13 | `get_node_detail` (144) | USER | `Err scan-not-found` | results.rs:294- |
| 14 | `count_results` (154) | USER | `Err scan-not-found` | results.rs:282- |
| 15 | `request_preview` (166) | ADMIN (device reads) | No scan possible → `Err scan-not-found`; after loading an old session → `Err preview-missing-data` ("the scan source volume is no longer open") | results.rs:472-532, 497-508 |
| 16 | `get_thumbnail` (176) | USER | `Ok(None)` — honest null, no renderer | commands.rs:176-185 |
| 17 | `save_session` (189) | USER | Works (no scan exists → `Err scan-not-found`; auto-save path only fires on scans) | state.rs:411-445; finish_scan state.rs:924-927 |
| 18 | `list_sessions` (198) | USER | **Works** — reads `%APPDATA%...\sessions` | state.rs:514-535; lib.rs:48-56 |
| 19 | `load_session` (203) | USER | **Works** — parses `.rsf`, rebuilds in-memory tree (no device re-open) | state.rs:447-512 |
| 20 | `get_session_meta` (218) | USER | Works for user-readable files | state.rs:537-547 |
| 21 | `start_recovery` (228) | ADMIN (read side) / USER (write side) | No scan → `Err scan-not-found`; loaded session → `Err unknown` "the scan source volume is no longer open" | results.rs:554-628, 588-593; recover/mod.rs:139-183 |
| 22 | `cancel_recovery` (253) | USER | `Err unknown` "recovery job not found" | state.rs:551-557 |
| 23 | `get_recovery_state` (260) | USER | `Err unknown` | state.rs:551-557 |
| 24 | `get_recovery_items` (269) | USER | `Err unknown` | state.rs:551-557 |
| 25 | `subscribe_recovery_progress` (280) | USER | `Err unknown` | state.rs:551-557 |
| 26 | `get_recovery_report` (294) | USER | `Err unknown` | state.rs:551-557 |
| 27 | `get_health` (305) | USER (typed refusal) | `Err health-unavailable` — SMART deferred, no device access | commands.rs:305-316 |
| 28 | `dry_run_repair` (318) | ADMIN (boot/DBR device reads) | `Err device-gone` (registry empty) | state.rs:1034-1074; §1.3 |
| 29 | `apply_repair` (326) | USER (typed refusal) | `Err not-implemented` — engine is read-only on sources | commands.rs:326-338 |
| 30 | `get_undo_log` (346) | USER | `Ok([])` (no repairs ever applied) | commands.rs:346-349 |
| 31 | `undo_repairs` (351) | USER | `Err not-implemented` | commands.rs:351-360 |
| 32 | `get_driver_status` (370) | USER | `installed:false, running:false` — honest static | commands.rs:370-380 |
| 33 | `get_app_info` (382) | USER | static info | commands.rs:382-391 |
| 34 | `validate_destination` (393) | USER | Works for any user-writable dest; honest `errors.destinationUnwritable`/`errors.outOfSpace` otherwise | commands.rs:393-440; state.rs:933-959 |
| 35 | `pick_directory` (447) | USER | `Ok(None)` — dialog plugin dropped (rfd/webkit2gtk conflict) | commands.rs:442-450 |
| 36 | `list_mount_points` (452) | USER | Works (GetLogicalDrives + GetDiskFreeSpaceExW) | state.rs:963-1009 |
| 37 | `open_path` (457) | USER | Works for user-accessible paths (spawns explorer) | state.rs:1013-1029 |

Command count verified: 37 `#[tauri::command]`s (rg count) and 37 entries in
`tauri::generate_handler!` (`src-tauri/src/lib.rs:58-96`).

**Secondary shell still in-tree** (legacy, not in the root cargo workspace — root `Cargo.toml`
members are `crates/*` + `src-tauri` only): `ui/src-tauri` ("Recovery Wizard" 0.3.4,
`com.heicfast.recoverywizard`, its own Cargo package + pnpm workspace). Its 3 commands —
`reveal_in_explorer` (explorer spawn), `path_exists` (fs stat), `app_environment` (static)
(`ui/src-tauri/src/commands/system.rs:14-58`) — are all USER-level, no elevation. It is not the
shipped product shell and CI does not build it.

**Tally**: exactly **7 of 37 commands require elevation** (#1 `list_devices`, #2 `get_device_info`,
#3 `refresh_devices`, #4 `start_scan`, #15 `request_preview`, #21 `start_recovery` read-side,
#28 `dry_run_repair`) and **30 are standard-user-suitable** — including the sessions family
(#17-20) and the results family (#11-14) that form the "standard user keeps browsing old scans"
surface the session prompt describes. Note the coupling: all 7 fail for a standard user *at
enumeration time* (#1-#4, #28 via the empty registry; #15, #21 via `device-gone`/missing volume),
never with a privilege-specific error.

---

## 3. Standard-user experience walkthrough (what a non-elevated user actually sees)

### Step 1 — Device selection (`/`, HomePage)

- App launches (no UAC prompt — no manifest, §1.1). `useDevices` runs → `Ok([])` (§1.2) → after
  the skeleton (home-page.tsx:145-156) the page renders the generic empty state:
  **"No drives found — Connect a drive and refresh, or choose a specific folder to search."**
  with a Refresh action (home-page.tsx:178-190). No lock icon, no admin hint — the
  `permissionDenied` banner (home-page.tsx:227-232) requires a `permission-denied` device that
  can never exist (§1.2).
- Refresh: `refresh_devices` → same `Ok([])`; the user can loop forever.
- "Specify a location" quick targets: Recycle Bin / Desktop send `targetId`
  `vol-recycle-bin` / `vol-desktop` (home-page.tsx:52-53, 270-279) — the real backend has no such
  ids → `device-gone` → red toast (`toast.error`, home-page.tsx:94-98). This misfires for
  everyone, elevated included (IPC-boundary assumption: virtual ids unimplemented server-side).
- "Choose Folder": opens a fake Windows-style picker over `physical` volumes — there are none, so
  the dialog renders empty; even confirmed, `pick_directory` returns `null` (commands.rs:448-450)
  and nothing happens.
- "Recent sessions" (from a previous elevated run): **works** — `list_sessions` reads
  `%APPDATA%` and `load_session` rebuilds the tree with no device access (state.rs:514-535,
  447-512); the user lands on a completed scan's results.

### Step 2 — Scan progress (`/scan/:deviceId/live`)

- Unreachable by device for a standard user (no device id to click; the Scan button is disabled
  with nothing selected, home-page.tsx:353-361). A resumed session jumps straight to a completed
  state (`load_session` marks `completed`/`done`, state.rs:498-499) — the live-scan page then
  renders the results surface.
- Had a scan started and the device been yanked or reads denied mid-scan, the UI would show a
  "failed" state — but with `code: "unknown"` and the message discarded (`let _ = message;`,
  state.rs:888-902) — an honesty defect, not privilege-specific.

### Step 3 — Results / Recovery (`/results/:scanId`, `/recover/:scanId`)

- Browsing a loaded session works fully (results tree/filter/sort/count are in-memory over the
  `.rsf` data — #11-14, USER).
- **Preview fails**: `request_preview` requires the live volume handle (`job.volume`), which
  `load_session` never restores → typed `preview-missing-data` / `preview.reason.missingData`
  (results.rs:497-508); the pane shows the localized reason
  (`ui/src/features/preview/preview-pane.tsx:221-227`).
- **Recovery fails before any writing**: `start_recovery` requires the same live volume
  (results.rs:588-593) → `Err unknown` "the scan source volume is no longer open". The
  destination picker itself would work fine for a standard user (`list_mount_points` #36,
  typed path input, `validate_destination` #34 — real probe write + free-space check), and the
  write path is user-destination std::fs throughout (recover/mod.rs:139-183) — the code is
  standard-user-ready; only the missing volume blocks it.

**Net**: a standard user today gets a misleading "No drives found" wall, can browse/resume past
sessions, but can neither preview nor recover from them — with no message anywhere mentioning
elevation as the cause.

---

## 4. IPC boundary assumptions (verified)

- **Assumes enumeration succeeded**: every device-targeting command (`start_scan`, `dry_run_repair`,
  preview/recovery via scan jobs) assumes `target_id` resolves in a registry that can only be
  populated by successful admin `CreateFileW` opens. Failure mode is uniformly `device-gone`
  (state.rs:239-243) — factually true (the device *is* effectively gone from this process's view)
  but misleading (the real cause is privilege).
- **No retry-with-elevation anywhere.** Verified by the exhaustive search in §1.1: no `runas`, no
  `ShellExecuteW`, no elevation seams, nothing to retry with.
- **Mid-scan device loss**: reads fail inside `run_scan` → `scan_failed` → status `failed`, code
  `unknown`, message dropped (state.rs:888-902); `device_connected` hardcoded `true`
  (state.rs:622) makes the UI's device-lost banner unreachable.
- **The UI assumes nothing about admin** except the dead contract surface (`DeviceStatus
  'permission-denied'`, `ConnectorErrorCode 'device-permission'`, the `home.permissionDenied` and
  `errors.devicePermission` i18n keys — designed, localized in en+zh-CN, and unproducible through
  the real adapter; only `MockConnector` emits them, mock/dev only).

---

## 5. Git history — the removed `requireAdministrator` elevation stack

The current "no elevation anywhere" state is not accidental: an earlier, complete elevation
contract existed and was removed with the superseded demo app. All content below verified via
`git show b32e899:...` / `git log --all -S ...`.

- **`b32e899` (2026-10-17) — "Milestone 2: Tauri 2 scaffold with UAC elevation…"** — the old root
  app *requested elevation at launch*:
  - `src-tauri/build.rs` (old tree) embedded a full Windows app manifest with
    `<requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>` via
    `tauri_build::try_build(Attributes::new().windows_attributes(WindowsAttributes::new().app_manifest(manifest)))`,
    commented: "The app manifest requires administrator at launch: raw disk access
    (\\.\PhysicalDriveX, NTFS MFT, BitLocker FVE) cannot work unelevated. Windows shows the UAC
    consent prompt on open — the product contract."
  - `packaging/msix/AppxManifest.xml`: `<rescap:Capability Name="runFullTrust"/>`,
    `<rescap:Capability Name="allowElevation"/>`, `internetClient` (MSIX packaging).
  - Commands: `is_elevated` (a **stub that always returned `true`** even then —
    `src-tauri/src/platform/win/mod.rs`: "the runtime token check lands with the core") and
    `restart_as_admin` (stub: `// SIMULATED — core TODO: ShellExecuteW "runas" + exit(0)`),
    old `app.rs:40-56`.
  - UI side: splash with admin shield ("splash with breathing logo + admin shield",
    `worklog.md:17`); mock hooks `simulate_admin_decline` → `admin-restart-failed` event for
    UAC-decline UX (`src/mock/commands.ts:539-540` at b32e899).
  - CI: `.github/workflows/msix-build.yml` built the elevated MSIX.
- **`ebd69f4` (2026-11-30) — "remove: superseded root demo UI + mock src-tauri shell (T4)"** —
  deleted the entire old root app **including the elevation stack**: old `src-tauri/build.rs`
  (requireAdministrator manifest), `packaging/msix/AppxManifest.xml` (allowElevation),
  `msix-build.yml`, and the mock commands ("All removed files remain reachable in git history").
  Elevation was removed wholesale rather than migrated — the removal predates the real shell by
  hours the same day.
- **`49d18b4` (2026-11-30 20:35) — "feat(T15): UI connector→IPC bridge"** — created the *current*
  real `src-tauri` (37 commands, `diskwizard-ipc` bridge) with a **plain `tauri_build::build()`**
  build script → tauri-build's default manifest, **no requestedExecutionLevel** (§1.1). No
  elevation decision was made for the real shell; it inherited "unelevated" by omission.
- **`f2df3d5` (HEAD, T1)** — archived the production-hardening prompt that mandates the
  `docs/ADR/0002-privilege-model.md` decision (session prompt §Phase 3; `worklog.md:124`).
  `docs/ADR/` does not exist yet — this audit feeds it.

Timeline: elevation existed from 2026-10-17 (b32e899) until 2026-11-30 (ebd69f4); **zero
elevation in the current tree** (HEAD f2df3d5) — and, notably, the removed stack was itself only
half-real (stubbed `is_elevated`/`restart_as_admin`, splash-only UX).

---

## 6. Testing gap — CI never exercises the standard-user path

GitHub `windows-latest` runners run in the **Administrators group** (the repo's own harness says
so: `crates/diskwizard-testkit/windows-e2e/common.ps1:3` — "Runs on windows-latest runners
(elevated)"). Therefore every device-touching test runs **elevated** and every
`CreateFileW(GENERIC_READ)` on `\\.\PhysicalDriveN` succeeds:

- **`ci.yml`** (ubuntu + windows): fmt/clippy/test/build. The `diskwizard-ipc` bridge tests run
  against **seeded images via `register_image`** (`crates/diskwizard-ipc/tests/bridge.rs:36,54`)
  — the `ImageDevice` path, which needs zero privileges. Proves engine logic; proves nothing
  about privilege.
- **`e2e.yml`** (windows-latest): full workspace test + UI build with `VITE_CONNECTOR=tauri`.
  Build/type/test coverage only; no device enumeration is executed.
- **`device-e2e.yml`** (windows-latest): the real-device suite — VHDs attached with diskpart,
  real NTFS volumes, `dw-e2e --device \\.\PhysicalDriveN` (`phase1-3.ps1:16-17`, `dw-e2e.rs:41`
  `RawDevice::open(path)` directly). This proves the **elevated** raw path end-to-end (byte-identical
  recovery) — but *because the runner is elevated*, the `ERROR_ACCESS_DENIED` branch of
  `RawDevice::open` is never taken, `enumerate_physical_drives`' skip path is never taken, and the
  empty-list shape is never asserted.
- **Nothing** in any workflow: runs the app or engine as a limited/standard user (no `runas /user`,
  no `psexec -l`, no created non-admin account, no restricted-token process), inspects or asserts
  a UAC manifest (`mt.exe`/`sigcheck` absent), or tests the standard-user session-browsing
  surface against the real backend.

**Proven by CI**: elevated raw-device correctness (scan/recover byte-verified on real NTFS),
Linux bridge logic, builds. **Not proven**: that a standard user gets any intelligible behavior
at all — the single most common real-world launch mode is completely untested, and the current
behavior in that mode is the silent defect of §1.2.

---

## 7. Inventory — every namespace/file/device the product touches

| Namespace / location | Access | API / call site | Privilege |
|---|---|---|---|
| `\\.\PhysicalDrive0..=31` (probe range) | Read-only, `GENERIC_READ`, share `\|FILE_SHARE_WRITE`, `OPEN_EXISTING` | `CreateFileW` raw.rs:56-71; probe loop raw.rs:268-269; second open per drive state.rs:58-60 | **Admin required** (DASD) |
| `\\.\PhysicalDriveN` geometry/alignment | IOCTL on the same handle | `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX`, `IOCTL_STORAGE_QUERY_PROPERTY` raw.rs:130-190 | Admin (handle-gated) |
| `%APPDATA%\com.heicfast.diskwizard\sessions\auto_*.rsf` | Create/write/read | std::fs, state.rs:411-547; dir from `app_data_dir` src-tauri lib.rs:48-56 | User |
| User-chosen destination dirs + `.dw-probe-<pid>` probes | Create/write/delete | commands.rs:400-420, results.rs:630-639 | User (dest-dependent) |
| Destination files: `.dwtmp-0-<record>` → sanitized final name (atomic rename) | Create/write/rename/read-back | recover/mod.rs:149-176, results.rs:719-724 | User (dest-dependent) |
| Mounted drive letters (`C:\` etc.) | Enumerate + free-space query | `GetLogicalDrives`, `GetDiskFreeSpaceExW` state.rs:933-1009 | User |
| `explorer.exe` child process | Spawn | `std::process::Command` state.rs:1016-1018 | User |
| Tauri IPC (`invoke` + `tauri::ipc::Channel`) | In-process | commands.rs passim | User |
| Registry / services / drivers / scheduled tasks / Program Files / `C:\Windows` | **None** | `get_driver_status` reports no driver (commands.rs:370-380) | — |

---

## 8. Decisions required (input to `docs/ADR/0002-privilege-model.md`)

1. **Where elevation is enforced, once**: (a) `requireAdministrator` manifest at launch (the
   b32e899 model — legitimate for a dedicated recovery tool, simplest, but blanket elevation and
   UAC-prompt-at-launch for every session-browse), (b) `asInvoker` app + out-of-process elevated
   helper with its own manifest (industry standard; elevation only where raw device access is
   required), or (c) hybrid (asInvoker + per-operation helper). The session prompt pre-selects
   "elevate precisely when raw disk access is required" — the ADR must confirm the mechanism and
   name the single consent point. No `ShellExecute runas` outside that entry point, no retry
   loops (prompt §Phase 3).
2. **How access-denied surfaces at the device boundary**: keep `enumerate_physical_drives`
   swallowing errors (unacceptable — §1.2) vs. distinguishing "zero disks" from "opens denied"
   (`ERROR_ACCESS_DENIED`/`ERROR_PRIVILEGE_NOT_HELD` → typed `device-permission` +
   `DeviceStatus 'permission-denied'` — both already exist in the contract and the UI's banner +
   i18n keys are ready but dead). Decide whether the split happens in `diskwizard-core`
   (descriptor-level error taxonomy) or `diskwizard-ipc`.
3. **What the standard-user landing experience is**: hard block with elevation instructions vs.
   degrade-to-sessions (the sessions/results surface works today for standard users by
   construction — decide whether that is a *supported* mode or an accident to preserve
   deliberately). Includes: whether preview/recovery from a *loaded* session (currently
   impossible — no live volume, `preview-missing-data` / `unknown`) should work via the helper.
4. **Helper contract specifics** (if option b): which operations cross the boundary (the 7 admin
   commands of §2), IPC shape (named pipe / job-object child / per-op spawn), lifetime, and how
   UI requests the single elevation (and what a UAC *decline* maps to — the dead
   `device-permission` code and the old `admin-restart-failed` mock pattern are prior art).
5. **Error fidelity alongside the privilege fix**: `scan_failed` must stop discarding messages
   (`state.rs:888-902`) and `device_connected` must be real (state.rs:622) — otherwise the
   elevation fix still ships an "unknown failed" wall on the elevated path.
6. **CI validation of both paths** (prompt gate 6: "validation proves both paths"): add a
   standard-user (non-elevated) Windows job (limited token / non-admin account) asserting the
   typed access-denied path and the empty-vs-denied distinction; keep device-e2e as the elevated
   proof; decide how the elevated-helper consent flow is tested without interactive UAC (at
   minimum, document the gap).
7. **Packaging note**: NSIS `installMode: "both"` (ui shell conf:45; root bundles nsis) — a
   per-machine install requires elevation at *install* time; the ADR should decouple installer
   elevation from app elevation and state which install modes are supported.

---

## 9. Conclusion

Today the product is a `requireAdministrator`-free, `asInvoker`-by-default app whose entire
value path (device enumeration → scan → preview → recover) sits behind a single admin-only
kernel boundary (`CreateFileW` on `\\.\PhysicalDriveN`), with no elevation request, no
elevation code, no UAC story — and whose only failure mode for the most common unprivileged
launch is a silent, mislabeled empty device list. The contract, the UI banner, and the i18n
strings for the honest denial path already exist but are dead. The ADR must pick the elevation
mechanism, make the device boundary truthful, and prove both user modes in CI.

*No product code was changed during this audit.*
