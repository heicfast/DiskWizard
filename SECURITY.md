# SECURITY.md — the security posture of DiskWizard as it ships today

An honest statement about the current product (dev-stage, v0.1.0): what its
privilege model is, what it deliberately never does to user data, and where
the real gaps are (self-signed signing, no disclosure policy). Every claim
cites the code or document it was read from.

## Privilege model: one UAC prompt, typed at the boundary

- The app ships with a **`requireAdministrator` application manifest** embedded
  by `tauri_build::WindowsAttributes::app_manifest`
  (`src-tauri/build.rs:7-10`; the manifest itself is
  `src-tauri/windows-app-manifest.xml`, `requestedExecutionLevel` at line 28).
  Windows shows exactly one UAC prompt at launch; there is no other elevation
  point — no `runas`, no retry loops (`docs/ADR/0002-privilege-model.md:54-57`,
  `112-118`).
- **Why elevation is required:** the product's entry point is raw-volume
  enumeration. `CreateFileW` on `\\.\PhysicalDriveN` is gated behind
  administrative privileges by Microsoft's documentation; the commands that
  funnel into it (device listing, scan, preview, recovery-read, repair
  dry-run) were 7 of the 37 audited commands (`docs/ADR/0002-privilege-model.md:64-70`).
  Blanket elevation was evaluated and rejected as a philosophy; for this
  product "elevate precisely when raw disk access is required" degenerates to
  "elevate at launch" (ADR 0002 §"Why this is the right choice").
- **Access-denied is a typed state, never a silent empty list.** When the
  process is not elevated, every probe fails with `ERROR_ACCESS_DENIED`, the
  enumeration classifies it (`device/raw.rs:382-386`), and the bridge surfaces
  a typed `device-permission` error the UI renders as "elevation required"
  (`crates/diskwizard-core/src/device/raw.rs:1-26`; ADR 0002:119-127).

## Read-only on source media

- Source volumes are opened `GENERIC_READ` **only**, with
  `FILE_SHARE_READ | FILE_SHARE_WRITE` (a read-only scanner must not displace
  the OS's mounted-volume access), `OPEN_EXISTING`, buffered
  (`crates/diskwizard-core/src/device/raw.rs:98-108`).
- There is **no write path to scanned devices**: no `WriteFile` and no
  `GENERIC_WRITE` anywhere in the engine sources (grep-verified), and the
  engine holds only the read-side `Device` trait
  (`crates/diskwizard-core/src/recover/mod.rs:4-5`). Repair **apply** is
  deferred and returns a typed `not-implemented` error rather than writing
  (`src-tauri/src/commands.rs:404-416`).

## Data safety during recovery

Recovery writes only to the user-chosen destination, never back to the source
(`crates/diskwizard-core/src/recover/mod.rs:210-252`):

- **Destination-overlap guard:** canonical-path equality check between
  destination and source → typed `DestinationOverlapsSource` error
  (`recover/mod.rs:26-35`; volume-level check is a documented roadmap item).
- **Collision-free naming and name sanitization** for Windows-invalid
  characters (`recover/mod.rs:38-69`).
- **Atomic writes:** content is written to a `.dwtmp-<root>-<record>` temp
  file and atomically renamed into place (`recover/mod.rs:223-230`).
- **Post-write SHA-256 verification:** the written file is re-read and hashed;
  the outcome reports `verified` only when the hash and byte count match the
  source-side hash (`recover/mod.rs:231-245`).

## Supply chain

- **cargo-deny** gates licenses and advisories in CI (`ci.yml:20-24`):
  advisories deny known-vulnerable and yanked versions (`deny.toml:8-12`);
  the license allowlist is permissive-only (MIT/Apache/BSD/Unicode/Zlib/CC0/0BSD)
  plus an explicitly reviewed MPL-2.0 entry for the transitive tauri/wry path
  (`deny.toml:14-38`); wildcard licenses are denied (`deny.toml:44`); sources
  must be crates.io or the local workspace — unknown registries and git
  sources are denied (`deny.toml:50-55`).
- **UI dependencies** install from the committed pnpm lockfile with
  `--frozen-lockfile` in every CI job that builds the UI (`e2e.yml:24`,
  `release.yml:25`).

## Code signing reality

Dev releases are signed with a **self-signed development certificate created
inside the release runner** — subject "CN=DiskWizard Development Signing
(self-signed, NOT for production)" (`release.yml:42`). This is clearly labeled
development signing and is **not production signing**: a self-signed cert
cannot chain-validate, so users see "Unknown publisher" and a SmartScreen
warning; the release gate is structural (every exe signed by exactly the
created cert) and the chain status is recorded truthfully in
`signing-note.txt` (`release.yml:29-56`). Production code signing with a real
identity is an open item.

## Network posture

- **The engine and shell make no network calls.** No HTTP client crate
  (reqwest/ureq/hyper) appears in any crate manifest or source
  (grep-verified; `crates/diskwizard-core/Cargo.toml` deps are
  thiserror/serde/sha2/hex/tracing plus the cfg(windows) `windows` and `wmi`
  crates; `diskwizard-ipc` and `diskwizard-testkit` are equally minimal;
  `src-tauri/Cargo.toml:15` pulls `tauri` 2.13.0 with no extra features).
- The `wmi` crate talks to the **local** WMI service over COM for SMART
  reliability counters — not a network protocol.
- **No telemetry.** The only "telemetry" string in the Rust sources is a
  comment about WMI SMART counters (`src-tauri/src/commands.rs:338`). Logging
  is a local ring buffer in the UI (`ui/src/lib/logger.ts`), and diagnostics
  export is user-initiated.
- Tauri capabilities are minimal: `core:default` only
  (`src-tauri/capabilities/default.json:6`); the frontend is bundled from
  `../ui/dist` (`src-tauri/tauri.conf.json:10`). Known gap, stated honestly:
  `security.csp` is `null` (`src-tauri/tauri.conf.json:22-24`) — the app loads
  no remote content, but no CSP defense-in-depth is configured.
- The one outbound call in the release pipeline is the **CI signing step's**
  RFC 3161 timestamp server (`release.yml:46`) — infrastructure, not app
  behavior.

## unsafe discipline

- `unsafe` is confined to the Win32 FFI call sites in
  `crates/diskwizard-core/src/device/raw.rs`,
  `crates/diskwizard-core/src/smart/win.rs`, and
  `crates/diskwizard-ipc/src/state.rs` (grep-verified; other "unsafe" hits are
  the NVMe `unsafe_shutdowns` field name). The engine's allocation utilities
  are deliberately unsafe-free (`crates/diskwizard-core/src/device/mod.rs:138`).
- **`device/raw.rs` documents every block with a `// SAFETY:` comment naming
  the invariants and the code that maintains them** (e.g. the `Send`/`Sync`
  HANDLE/file-pointer/Mutex rationale at `raw.rs:67-87`); the main FFI calls
  in `win.rs` and `state.rs` carry SAFETY comments as well. Small remaining
  blocks rely on rationale comments or surrounding context only (e.g. the
  `GetDiskFreeSpaceExW` call at `state.rs:1086`) — a gap against the hard
  project rule that every unsafe block carries a SAFETY comment
  (`CONTRIBUTING.md:88-89`).
- The only `unsafe impl`s are `Send`/`Sync` for `RawDevice`, documented at
  `crates/diskwizard-core/src/device/raw.rs:67-87`.

## Reporting a security issue

Report via GitHub issues: **https://github.com/heicfast/DiskWizard/issues**
(repo per `worklog.md:32`). Plain statement of today's practice: the project
has **no coordinated-disclosure policy, no SLAs, and no security contact
beyond the issue tracker** yet. If you are reporting something sensitive,
keep in mind that everything in the tracker is public.
