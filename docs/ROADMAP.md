# DiskWizard — Roadmap (precise deferred scopes)

State as of 2026-12-02 (refreshed by the wiring-stable-release session; see
`worklog.md` for the audit trail, `docs/audits/BUILD-PLAN.md` for the foundation plan,
`worklog/WIRING-PLAN.md` for the in-flight wiring gate). The pre-engine roadmap
(mock-era product plan, preserved in git history at the T4 merge) listed simulated
features; this file now reflects reality. Landed since the 2026-11-30 pass: the SMART
subsystem (worklog/SMART-PLAN.md), the signatures/carrying layer (`crates/diskwizard-core/src/signatures/`),
the recycle flow, LZNT1, EBR/GPT hardening, volume validation, the T17 fidelity
reconciliation — see worklog.md Tasks 13–21. The wiring session (mock removal +
real-data wiring of every UI surface) is IN FLIGHT. **NTFS-first discipline: nothing below is implemented yet; each item
carries its exact scope so a future session can pick it up without
re-discovery.** NTFS done well beats six filesystems done badly.

## What is implemented today (do not re-scope)

- Pure-Rust NTFS engine (`crates/diskwizard-core`): boot/BPB parse, USA fixup
  with torn-record rejection, resident/non-resident attributes, runlists
  (signed LCN deltas, sparse, bounded), $FILE_NAME, $ATTRIBUTE_LIST entry
  parsing, $Bitmap, $MFT bootstrap with $MFTMirr fallback, extent-addressed
  MFT record reads, quick scan (streaming MFT walk, pause via ScanControl,
  monotonic progress, cancellation, orphan/cycle-safe path reconstruction,
  deleted detection + confidence), recovery (fragmented/resident/sparse extent
  reader, collision naming, atomic rename, post-write SHA-256 verification),
  classification. (The core-side SQLite `SessionStore` was removed as dead
  code in the production-hardening session — the shipped session format is
  the bridge's `.rsf` JSON files in `diskwizard-ipc`; evidence in
  docs/audits/AUDIT-DEAD-CODE.md.)
- Partition layer (`partitions.rs`): MBR + GPT enumeration with NTFS
  boot-sector probing as the authoritative detector; `device::OffsetDevice`
  exposes a partition as a volume — the engine scans whole-disk devices
  through their partition tables.
- Windows device layer (`device/raw.rs`, cfg windows): CreateFileW open
  (GENERIC_READ only, share read|write), geometry IOCTLs, sector-aligned
  transfers with an absolute seek before every read (the ReadFile-pointer
  bug found and fixed on real-device validation, run 46498702569) —
  type-checked against windows 0.62.2 for `x86_64-pc-windows-msvc`
  (`scripts/dev/check-windows.sh`) and runtime-validated by the
  `device-e2e` workflow against real VHDs.
- `crates/diskwizard-ipc` + `src-tauri` + `ui/src/connector/tauri`: the FULL
  36-op `RecoveryConnector` contract is wired to the real engine — typed
  commands for request/response, `tauri::ipc::Channel<T>` for the two
  progress streams, server-side result queries/trees/preview, .rsf session
  files, recovery jobs with collision policies, honest typed errors for
  what the engine cannot do yet (health, repair-apply, thumbnails, native
  folder picker). The bridge crate is Tauri-free and fully tested on Linux
  against seeded images; the UI builds with `VITE_CONNECTOR=tauri`
  (typecheck + 145 tests + vite build verified).
- `crates/diskwizard-testkit`: deterministic seeded NTFS images + SHA-256
  ground-truth manifest, the `dw-e2e` device-level runner (plan/scan/recover
  with exit-code-enforced expectations), and the Windows `windows-e2e/*.ps1`
  stages (VHD lifecycle via diskpart, real formatting, real seeding with
  interleaved fragmentation, real deletions, engine-located MFT record
  corruption, quick format) driven by the `device-e2e` workflow.

## Next (in dependency order)

1. **Deep scan.** Scope (CORRECTED + evidence-pinned 2026-12-02 — the vendor
   surface is NOT a FILE-stride walk): the engine deep pass is the
   bitmap-gated free-space sector sweep that JUMPS whole in-use clusters and
   walks free space at sector granularity (FUN_18000c890 @
   NTFSSearchDLL_decompiled.c :9500-9696), the **RSTR-page anchor**
   (restart-page magic + wide "NTFS" at +0x90 + the 8-element tail pattern,
   :9580-9590 — $LogFile physically follows $MFT, so RSTR hits anchor the
   lost MFT region), the **INDX 8-sector block claim** (contiguous INDX
   staging, fixup, index-entry walk with sequence-half file-ref equality,
   run-map translation, dedup — FUN_18000b4c0 @ :8586-8790), and the deep
   finalize's region merge (FUN_18000a040 @ :7602-7791; the USN injection for
   found regions at :7781 pairs with the USN module once ported). Evidence:
   worklog/REF-DEEP-SCAN.md Part 1 (this session's code-pinned extraction) +
   worklog/DEEPSCAN-SEMANTICS.md (the sibling's independent pinning). The
   external-OSS FILE-stride walk (ntfs-recover scanner.rs:314-358) is prior
   art only. Merge with quick scan via weighted monotonic progress, streamed
   like quick scan, cancellable, checkpointed in the `.rsf` session format;
   fills the `raw`/`File Path Lost` surfaces the connector already models.
   A dedicated session — the port-surface-ext session deferred it rather
   than leave a partial port.
2. **$ATTRIBUTE_LIST following.** Entry parsing is implemented and unit
   tested (`ntfs/mft.rs`); scope: follow entries to extension records for
   $DATA runs with depth limit 4 + visited-set cycle guard, sorted by
   start_vcn.
3. **Native folder picker.** The tauri-plugin-dialog (rfd) currently
   conflicts with tauri 2.13's webkit2gtk on Linux dependency resolution
   (would break every root cargo command), so `pickDirectory` honestly
   returns null and the destination dialog uses typed paths +
   `validateDestination`. Re-add the plugin when its GTK dep resolves, or
   implement `IFileDialog` via the windows crate (Windows-only picker).
4. **Overlapped sliding-window reader + unbuffered sweep.** Scope:
   FILE_FLAG_NO_BUFFERING handle + N-slot OVERLAPPED reads with
   completion-driven refill (design note in `device/raw.rs`); 16 MiB read-size
   sweep against a physical device — no throughput claims until measured.

   *Scope correction (2026-12-02, worklog/DEEPSCAN-SEMANTICS.md):* no
   whole-volume FILE-signature stride scan exists anywhere in the vendor
   corpus — the vendor's complete-scan surfaces are the RSTR/$LogFile-
   anchored MFT locator (`FUN_18000c890` @ decompile :9452-9880), the
   orphaned-record sweep reading records from candidate files' data runs
   (`FUN_18001a980` @ :20957-21046), and the $MFTMirr cross-reference; the
   FILE+fixup stride walk is external OSS prior art only (ntfs-recover
   `scanner.rs:314-358`, mft-rescue — REF-NTFS-DEEP). A deep-scan port
   evidence-splits accordingly: the vendor surfaces port as vendor-cited
   behavior; the stride walk, if ported at all, is an external-prior-art
   divergence to record here, never a "vendor" claim.

   *Recycle flow (2026-12-02, DONE at the engine core — the D19 follow-up
   deferral):* `scan/recycle.rs` — the $I parser, the flip-rule twin
   pairer, name restoration, the consuming dedup (RECYCLE-SEMANTICS;
   PARITY-DELTAS D26). Remaining deferred with precise scope: the
   result-group presentation contract (the "Recycle Bin" group node, the
   display-path insertion, the empty-state copy) — prose-level in the
   corpus, port only with a UI-contract decision.

## Deferred explicitly (out of NTFS-foundation scope)

- **Other filesystems** — FAT12/16/32, exFAT, ext2/3/4, HFS+, Btrfs, ZFS,
  ReFS: partition-layer enumeration first (MBR/GPT incl. backup structures —
  DONE for MBR+EBR+GPT hardening @ 8657e52; reference models cited in
  `worklog/REF-FORENSIC.md` + `worklog/REF-PARTITION-EXT.md`), then one
  filesystem at a time behind the same `Device` + scan/recover traits (the
  sibling session's PORT-MATRIX-2 §9 claims FAT + exFAT next; their
  REF-FAT/REF-EXFAT sheets are the evidence base).
- **Carving** — the signature layer now exists (T17 @ this commit:
  `crates/diskwizard-core/src/signatures/` — the raw_signs registry,
  the dual magic dispatch, and the 8 grammar validators; entry surface
  `classify::sniff`). The carving PIPELINE itself (raw-sector walking,
  candidate anchoring, the reference's 106-analyser class census beyond
  the 8 documented validators, fragmentation handling) is deferred; the
  ported identification surface is what the deep-scan walker consumes
  (item 1), and reference validator patterns are cited in
  `worklog/REF-FORENSIC.md`.
- **Repair ops** ($MFT data-run reconstruction, in-place patch) — the
  connector carries `dryRunRepair`/`applyRepair`/`getUndoLog`/`undoRepairs`;
  the algorithm is studied and cited (delta-grouping, `REF-NTFS-DEEP.md`,
  repairer.rs:179-290). Returns typed not-available until implemented. The
  old product plan's "advanced repairing" items (photo/document/video repair)
  remain product intent only — no code exists.
- **VSS, LVM/LDM, imaging** (SMART shipped 2026-12-02: worklog/SMART-PLAN.md) (ddrescue-style mapfile — reference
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


## Clean-room port session deferrals (Task 13, docs/audits/PORT-MATRIX.md P1/P2 rows)

Precise scope, each port is a coherent unit for a follow-up session (every
input is already extracted and cited in the Phase-0 sheets):

1. **T14 — result groups ("Reconstructed" + "File Path Lost")**: the DRWUI
   result-group model (type 7 "Reconstructed", type 0x18 "File Path Lost",
   "Unimportant Files" — worklog/REF-NTFS.md §8) is documented at the
   group-label level; the ENGINE-side semantics of which nodes land in
   "Reconstructed" (beyond the synthetic root) are not documented. Needs the
   deep-scan/lost-MFT walker (ROADMAP item 1) + the USN backfill chain
   (REF-NTFS §7) first.
2. **T15 — FilterFolder junk filter + PriorityDisplayType ordering**: DONE
   @ 5857c2d (the parallel continuation session) — the verbatim lists ported
   (is_junk_folder/is_junk_file, priority_rank), junk suppression wired into
   the results query (filter_matches); PARITY-DELTAS D16/D17.
3. **T16 — FileFilter.xml category classifier**: DONE @ 5857c2d — the
   1,481-extension membership in 8 categories is the generated table behind
   classify::category, verified against the mechanically generated census
   (membership_matches_the_corpus_census).
4. **T17 — signature registry + grammar validators**: DONE @ e0a347b,
   reconciled to the code-pinned scan-time semantics the same session
   (T17-SEMANTICS @ 6e64e03) —
   `crates/diskwizard-core/src/signatures/` (the full 139-entry raw_signs
   registry machine-generated from the shipped JSON + loader/parse
   semantics + match surface; the dual magic registries u32 4CC + u16 LE
   with dispatch and the documented type-IDs; the 8 grammar validators);
   entry surface classify::sniff re-based on the registry dispatch.
   PARITY-DELTAS D20-D24 record the interpretation boundaries, the
   doc-internal inconsistencies, and the code-pinned reconciliation
   (D24: first-match-wins, KB gates, the pinned tail placement, the
   4CC→u16→list order, the corrected validator details).
5. **T11 middle-band probes + up-only re-grade + parent propagation**: the
   DRWUI deep-pass device/fs probes are UNRESOLVED (PORT-MATRIX §5.5); the
   up-only re-grade + same-type-parent propagation are preview-time
   behaviors (PARITY-DELTAS D7/D8).
6. **Dedicated recycle-bin flow (the reference's recycle result group)**:
   the corpus documents the endpoints — recycle-folder recognition
   (FUN_18002e5b0 @ :37388-37403), the SID/twin tests (FUN_180044490 @
   :53987), the recycle list partitioner (FUN_1800369e0 @ :43544), and the
   dedicated UI flow (IRecycleBinNode2UI → CRecycleBinRecoveryController,
   "$I…/$R… info/restore" — fat-exfat-engine-internals.md:39) — but not the
   collection mechanics. Scope: a recycle group in the results layer built
   from the recycle-family nodes (already reachable via the filter
   exemption, PARITY-DELTAS D19), $I-record parsing to restore ORIGINAL
   paths for recycled files (the Vista+ 544-byte $I format: version,
   file size, deletion time, original path UTF-16), and the $R-twin mapping
   the e2e matcher already models. Deferred as its own coherent unit — the
   results layer it lands in now exists (the T15/T16 filtering work @
   5857c2d); the corpus does not document the collection mechanics, so the
   port needs its own extraction pass first.
7. **USN journal backfill chain, deep scan, other filesystems, carving,
   imaging/VSS**: unchanged ROADMAP deferrals; precise scope in
   docs/audits/PORT-MATRIX.md §4.
