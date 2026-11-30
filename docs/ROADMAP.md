# DiskWizard — Roadmap (precise deferred scopes)

State as of 2026-11-30, session "NTFS recovery engine foundation" (see
`worklog.md` for the audit trail and `worklog/BUILD-PLAN.md` for the plan this
executes). The pre-engine roadmap (mock-era product plan, preserved in git
history at the T4 merge) listed simulated features; this file now reflects
reality. **NTFS-first discipline: nothing below is implemented yet; each item
carries its exact scope so a future session can pick it up without
re-discovery.** NTFS done well beats six filesystems done badly.

## What is implemented today (do not re-scope)

- Pure-Rust NTFS engine (`crates/diskwizard-core`): boot/BPB parse, USA fixup
  with torn-record rejection, resident/non-resident attributes, runlists
  (signed LCN deltas, sparse, bounded), $FILE_NAME, $ATTRIBUTE_LIST entry
  parsing, $Bitmap, $MFT bootstrap with $MFTMirr fallback, extent-addressed
  MFT record reads, quick scan (streaming MFT walk, monotonic progress,
  cancellation, orphan/cycle-safe path reconstruction, deleted detection +
  confidence), recovery (fragmented/resident/sparse extent reader, collision
  naming, atomic rename, post-write SHA-256 verification), SQLite session
  store (WAL, checkpoints, resume), classification.
- Windows device layer (`device/raw.rs`, cfg windows): CreateFileW open
  (GENERIC_READ only, share read|write), geometry IOCTLs, sector-aligned
  transfers — type-checked against windows 0.62.2 for
  `x86_64-pc-windows-msvc` (`scripts/dev/check-windows.sh`) and compiled by
  Windows CI.
- `crates/diskwizard-testkit`: deterministic seeded NTFS images + SHA-256
  ground-truth manifest; Linux CI runs the full engine suite against them
  (33 tests).

## Next (in dependency order)

1. **Windows runtime validation of the device layer.** Scope: run
   `\\.\PhysicalDriveN` reads against an attached VHD on the Windows runner
   (diskpart `create vdisk`/`attach vdisk`, format NTFS, seed, delete); assert
   byte-identical recovery through the raw path, not the image path. This is
   gate 7 of the session plan and the only remaining engine risk: the raw
   layer is compile-verified, not yet runtime-verified on hardware.
2. **UI connector bridge (T15).** Scope: implement the UI's 35-op
   `RecoveryConnector` contract (`ui/src/connector/contract.ts:631`) in
   `src-tauri` — commands for request/response, `tauri::ipc::Channel<T>` for
   `onScanProgress`/`onRecoveryProgress`/node batching (Tauri 2 docs:
   Channels, not events, for high-frequency streaming); build the real
   `VITE_CONNECTOR=tauri` bridge in `ui/src/connector/` (today it is a
   not-implemented proxy stub — `worklog/UI-SURFACE.md`). Map every contract
   op to a typed command; error surface via `AppError {kind, message}`.
   Ops the engine cannot truthfully back yet (repair, previews, thumbnails)
   return typed `not-available` — never simulated data.
3. **Deep scan.** Scope: raw-sector scan for orphaned FILE records
   (record-size stride + fixup+header validation — ntfs-recover
   `scanner.rs:314-358` and mft-rescue fixup-required filter, cited in
   `worklog/REF-NTFS-DEEP.md`, incl. its must-fix list), merged with quick
   scan via weighted monotonic progress, streamed like quick scan, cancellable,
   checkpointed in the session store.
4. **$ATTRIBUTE_LIST following.** Entry parsing is implemented and unit
   tested (`ntfs/mft.rs`); scope: follow entries to extension records for
   $DATA runs with depth limit 4 + visited-set cycle guard, sorted by
   start_vcn.
5. **Overlapped sliding-window reader + unbuffered sweep.** Scope:
   FILE_FLAG_NO_BUFFERING handle + N-slot OVERLAPPED reads with
   completion-driven refill (design note in `device/raw.rs`); 16 MiB read-size
   sweep against a physical device — no throughput claims until measured.

## Deferred explicitly (out of NTFS-foundation scope)

- **Other filesystems** — FAT12/16/32, exFAT, ext2/3/4, HFS+, Btrfs, ZFS,
  ReFS: partition-layer enumeration first (MBR/GPT incl. backup structures —
  reference models cited in `worklog/REF-FORENSIC.md`), then one filesystem
  at a time behind the same `Device` + scan/recover traits.
- **Carving** — only a placeholder signature registry exists
  (`classify::sniff`: png/jpeg/pdf/zip magic). Full carving (validators,
  fragmentation handling) is deferred; reference validator patterns are
  cited in `worklog/REF-FORENSIC.md`.
- **Repair ops** ($MFT data-run reconstruction, in-place patch) — the
  connector carries `dryRunRepair`/`applyRepair`/`getUndoLog`/`undoRepairs`;
  the algorithm is studied and cited (delta-grouping, `REF-NTFS-DEEP.md`,
  repairer.rs:179-290). Returns typed not-available until implemented. The
  old product plan's "advanced repairing" items (photo/document/video repair)
  remain product intent only — no code exists.
- **VSS, LVM/LDM, SMART, imaging** (ddrescue-style mapfile — reference
  design cited in `worklog/REF-UX-STREAMING.md`), **preview/thumbnails**,
  **licensing/BitLocker/UAC** (the old root UI had them; the v0.3.4 connector
  contract has no home for them — decision needed before wiring: the UI work
  of milestones 1–4 that surfaced them is superseded but kept in history).
- **Windows 7 SP1 target** — current stable Rust cannot target it (tier-1
  floor raised to Win10 in Rust 1.78; `x86_64-win7-windows-msvc` is tier-3
  without prebuilt std). Covering Win7 requires pinning an old toolchain or
  the tier-3 target with a self-built std; documented as CI-limited, not
  silently claimed.
- **MSIX/NSIS bundling + UI screenshot tours** — the old repo's packaging/MSIX
  workflows were removed with the superseded layout; rebuild against the new
  structure after T15.
