# ADR 0002 — Privilege model: requireAdministrator at launch, typed at the boundary

Status: Accepted.
Date: 2026-12-01.
Owners: production-hardening session (audit: docs/audits/AUDIT-PRIVILEGE.md;
plan: docs/audits/PRODUCTION-PLAN.md §D-P).

## The request under review

> "Run the entire application as administrator so nothing has permission
> problem."

## The senior review (why blanket elevation was rejected as a philosophy)

The request was evaluated, not blindly implemented. **Blanket elevation as a
design philosophy is rejected.** The reasoning, point by point:

1. **It breaks UAC's purpose.** UAC exists so that applications run with the
   least privilege needed and that privilege boundaries are visible to the
   user. A codebase that treats elevation as a global setting rather than a
   scoped, deliberate boundary loses the ability to reason about what runs
   privileged. Microsoft's CreateFileW documentation gates exactly one thing
   behind administrative privileges here — raw device access
   (`\\.\PhysicalDriveN`) — and nothing else this product does.
2. **It degrades the standard-user experience silently.** At the time of the
   audit, this was not hypothetical: the app had **no elevation anywhere**
   (asInvoker, de-facto, by omission — both build scripts were bare
   `tauri_build::build()`), and the standard-user experience was the worst
   possible one: every one of the 32 `CreateFileW(GENERIC_READ)` probes on
   `\\.\PhysicalDrive0..=31` failed with `ERROR_ACCESS_DENIED`, each
   failure was logged at DEBUG level and skipped, and `list_devices`
   returned a confident, empty list. The UI rendered "No drives found —
   Connect a drive and refresh". No way to tell "no disks" from "not
   elevated" from "all opens failed". Silent failure — the exact failure
   mode the request was trying to avoid.
3. **It encourages over-privileged code.** If everything runs elevated,
   nothing distinguishes the operations that need elevation, and the
   codebase accretes privileged assumptions in places that never needed
   them (the audit found the destination-overlap guard, session writes and
   recovery writes all work fine for standard users today — the right
   answer is to keep it that way, visibly).
4. **It increases attack surface.** The product's UI is a WebView
   application. Every elevation level granted to the whole process is
   granted to the webview, the IPC surface, and every line of UI code —
   widening the blast radius of any future compromise. Privilege should be
   scoped to the code that demonstrably needs it.

**The correct general principle is: elevate precisely when raw disk access
is required; run everything else as the standard user; make every privilege
requirement enforced, typed, and visible at one boundary.**

## The decision for this product

**The product ships with a `requireAdministrator` application manifest on
the product shell (`src-tauri`): Windows shows one UAC prompt at launch,
the process runs elevated for its lifetime, and there is exactly one
elevation point — the manifest — and none anywhere else.**

### Why this is the right choice *for this product, now*

Applying the principle honestly means asking: how much of this application
actually works unelevated?

- **7 of 37 commands genuinely require administrative privileges**
  (AUDIT-PRIVILEGE §1–2: `list_devices`, `get_device_info`,
  `refresh_devices`, `start_scan`, `request_preview`, the read side of
  `start_recovery`, `dry_run_repair` — all funnel into
  `CreateFileW(GENERIC_READ)` on `\\.\PhysicalDriveN`, which Microsoft's
  CreateFileW documentation gates behind administrative privileges for
  physical drive access).
- **Those 7 include the application's entry point and entire purpose.**
  The first screen of the 3-step flow is device enumeration. A user who
  cannot elevate cannot use the product at all — there is no meaningful
  unelevated session to protect by deferring the prompt.
- **"Elevate precisely when raw device access is required" therefore
  degenerates to "elevate at launch"** for every real session of this
  product as it exists today.

The alternative mechanism — an out-of-process elevated helper (unelevated
UI + elevated helper binary for raw I/O only, its own manifest, a narrow
typed IPC across the privilege boundary, brokered lifetime management) —
was evaluated and **deferred with explicit trigger conditions** (below).
Doing it now would add a second privilege boundary and a second IPC surface
to a connector bridge that landed hours before this session (49d18b4),
before non-elevated surfaces exist that would justify the machinery. A
mis-scoped helper added at this stage would be security theater: more
boundary code, the same effective privilege.

This is the industry pattern for dedicated recovery tools: EaseUS Data
Recovery Wizard, DiskGenius, R-Studio and DMDE all prompt UAC at launch,
because their first screen is device enumeration. (Reference products,
cited for pattern only — no affiliation, no code.)

### Trade-offs accepted (stated honestly)

- **The whole process, webview included, runs elevated.** The blast-radius
  argument against blanket elevation applies to the manifest choice too;
  the mitigation is that the elevated surface is a *decided, visible,
  single* boundary (the manifest) rather than a philosophy, and the
  evolution path below is already specified.
- **The UAC prompt is the entry experience.** Every launch prompts
  (standard users with admin credentials: consent; standard users
  without: credentials; declined: the OS states the app was blocked —
  Windows' own honest message, no custom dialog to get wrong).
- **Standard-user operations still work as standard-user code.** Sessions,
  results queries, preview-from-session, recovery to user-writable
  destinations, mount points, free-space checks — none of it opens a
  device handle (proven by the Linux bridge tests, which run all of it
  with no device namespace at all). Running inside an elevated process
  does not change that they do not *require* elevation.

## The boundary discipline (what "typed at the boundary" means)

1. **One elevation point.** The manifest. No `ShellExecute`/runas anywhere,
   no elevation retry loops, no scattered privilege checks — verified by
   grep and enforced by review (AUDIT-PRIVILEGE §5: the git history shows
   the old requireAdministrator stack was removed with the mock app in
   ebd69f4; this ADR re-introduces it deliberately and narrowly).
2. **Access-denied is a typed state, never a silent empty list.** The
   engine's device enumeration classifies `ERROR_ACCESS_DENIED`
   (`HRESULT 0x80070005`) per probe and reports it; the bridge maps it to
   the connector contract's existing `device-permission` code +
   `permission-denied` device status with an i18n reason key; the UI
   renders it. Belt and suspenders: if the process is ever run unelevated
   (compatibility flags, `runas /trustlevel`, a future packaging change),
   the user gets "raw device access was denied — the app requires
   elevation" instead of an empty device wall.
3. **The device layer is the only privileged code.** `CreateFileW`,
   `ReadFile`, `DeviceIoControl` and friends live in `device/raw.rs` and
   the system domain of the bridge; every call, its contract, its error
   surface and its privilege requirement is listed in
   `docs/WINDOWS-API.md`.

## Validation

- **Elevated path (the shipped path):** proven on every
  `device-e2e.yml` run — a Windows runner, elevated, opens
  `\\.\PhysicalDrive2` through the full stack against real VHDs and
  recovers byte-identical files (run IDs recorded in worklog.md).
- **Manifest presence:** the e2e workflow asserts the built
  `diskwizard.exe` embeds `requireAdministrator` (binary string check on
  the release build) — the elevation config cannot silently regress.
- **Access-denied classification:** unit-tested
  (`ERROR_ACCESS_DENIED` HRESULT classification + the bridge's mapping to
  `device-permission`), so the unelevated path is verified at the unit
  level even though GitHub's runners cannot run unelevated (documented
  testing gap, AUDIT-PRIVILEGE §6).
- **Standard-user operations:** proven without any device handle by the
  Linux bridge suite (8 tests, seeded images; sessions/results/recovery
  run entirely through `ImageDevice`, no `\\.\` namespace).

## Evolution triggers (when the helper model becomes the right answer)

Revisit this decision — split the privileged device layer into an
out-of-process helper — when any of these land:

1. Non-elevated sessions become a primary flow (e.g. browsing/resuming
   saved `.rsf` sessions and viewing recovered output without scanning —
   the parallel core-support workstream's results database makes this
   materially more valuable);
2. the app gains a resident background mode (watching for device
   insertion) rather than launch-to-scan;
3. deep scan/camera imaging arrives (long-running privileged I/O where a
   per-operation helper with a scoped broker is the established pattern).

When triggered, the split is: UI + bridge stay unelevated; `device/raw.rs`
moves behind a helper with its own `requireAdministrator` manifest, a
narrow typed IPC (open/read/close/geometry only), and lifetime brokered
by the shell. The engine's `Device` trait boundary is exactly where that
cut happens — that is why the layering in ADR 0001 is load-bearing.
