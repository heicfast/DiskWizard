# DiskWizard — NTFS Recovery Engine Foundation — Session Prompt

Saved verbatim from the session kickoff, token redacted. Read twice before starting each phase.

```
Senior systems engineer (25+ years), Rust systems programming, Windows storage internals, NTFS filesystem parsing, Tauri 2 desktop architecture.

Build DiskWizard — a production-grade Windows NTFS file-recovery engine and desktop application. Ship NTFS-only first, to exacting quality, then extend. The UI exists (demo/mock); build the real Rust core behind it, remove every mock, and prove correctness on real Windows with seeded NTFS volumes. No scope creep. No mocked recovery. No slop.

Repos:
- UI to merge (demo/mock): https://github.com/heicfast/recovery-wizard-ui-new.git
- Reference projects (study with parallel agents, re-implement from understanding, cite algorithms):
  - https://github.com/cgsecurity/testdisk.git
  - https://github.com/sleuthkit/sleuthkit.git
  - https://github.com/mjgil-rust/ntfs-recover.git
  - https://github.com/hasithahaththella/mft-rescue.git
  - https://github.com/htoklu/halim-recovery.git
  - https://github.com/terraseraph/sectorforge.git
- New repo to create: https://github.com/heicfast/DiskWizard
- GitHub token (env/git config only, never committed; user will rotate after session): ghp_[REDACTED — stored only in the local git credential store; never committed]
- Target platform: Windows 7 SP1 through Windows 11, x64.
- Current stable Rust (Nov 2026): 1.99.1 (released 15 Oct 2026); verify at scaffold, pin exact in `rust-toolchain.toml`. MSRV rises per dependency needs but targets current stable.

Read every repository end to end with parallel agents before writing a line. Every claim is a source citation or a captured measurement. No hallucination. No shortcuts.
```

Phase 0 — Parallel read, then plan

Agents (mandatory, before any code):

· A — Mock UI repo: full inventory — pages, states, IPC surface consumed, mock backend shape, assets, build config, every invoke() call. → worklog/UI-SURFACE.md
· B — ntfs-recover + mft-rescue: the MFT-corruption recovery pipeline — brute-force FILE record scan at 1024-byte boundaries, fixup application, $FILE_NAME/$DATA parsing, directory-tree reconstruction with orphan and cycle handling, resumable .rntfs index format, $MFT data-run reconstruction and in-place patch. → worklog/REF-NTFS-DEEP.md
· C — Sleuth Kit + TestDisk: the forensic filesystem-abstraction model (mmls/fls/icat/blkls), partition-layer parsing (MBR, GPT, backup structures), and TestDisk/PhotoRec's deep-scan heuristics and carving validators. → worklog/REF-FORENSIC.md
· D — Halim Recovery + SectorForge: UI behaviors, scan flow, real-time streaming cadence, progress model, result tree, filters, deleted-only reconstruction, and SectorForge's ddrescue-style imaging. → worklog/REF-UX-STREAMING.md
· E — Rust ecosystem survey: evaluate current crates for raw device I/O (overlapped/IOCP, FILE_FLAG_NO_BUFFERING, aligned buffers), NTFS parsing (ntfs-ng, ntfs-core, ntfs-reader, atlas-ntfs, exhume_ntfs), and embedded storage (SQLite via rusqlite vs redb vs sled — prefer SQLite for durability). Record crate name, version, license, MSRV, maintenance status. → worklog/RUST-CRATES.md
· F — Reference & platform documentation: Microsoft docs for raw disk access (CreateFileW on \\.\PhysicalDriveN, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_STORAGE_QUERY_PROPERTY for physical sector size, FILE_FLAG_NO_BUFFERING alignment rules), NTFS on-disk structures (boot sector, $MFT, $MFTMirr, attributes, runlists, $Bitmap, $UsnJrnl, $LogFile), and Tauri 2 IPC patterns (Commands for request/response, Events for notifications, Channels for high-frequency progress streaming). Cite every reference. → worklog/PLATFORM-DOCS.md
· G — Cross-reference and plan: consolidate A–F into a build plan — crate choices, module boundaries, the exact IPC contract between Rust core and existing UI, and the phase ordering. → worklog/BUILD-PLAN.md

Consolidate → push → then implement. Nothing is written before the plan is committed and pushed.

Phase 1 — Repo creation and UI merge

· Create heicfast/DiskWizard (public, MIT unless a reason to differ — document the choice).
· Merge the existing mock UI repository into DiskWizard/ui/ preserving git history (subtree merge or git filter-repo --to-subdirectory-filter ui then merge --allow-unrelated-histories).
· Remove every mock/simulated backend from the UI. The UI's IPC surface becomes the contract the Rust core implements.
· Repository structure (adapt to what the UI actually is; this is a starting point):

```
DiskWizard/
├── Cargo.toml                     # workspace root
├── rust-toolchain.toml            # pinned stable
├── src-tauri/                     # Tauri 2 shell, IPC commands
│   ├── Cargo.toml
│   ├── src/
│   │   ├── main.rs
│   │   ├── commands/              # #[tauri::command] surface, thin
│   │   ├── ipc/                   # request/response types, error mapping
│   │   └── lib.rs
│   └── tauri.conf.json
├── crates/
│   ├── diskwizard-core/           # pure Rust, no Tauri — the engine
│   │   ├── src/
│   │   │   ├── device/            # raw device open, geometry, sector read
│   │   │   ├── ntfs/              # boot, mft, attributes, runlists, bitmap
│   │   │   ├── scan/              # quick scan, deep scan, orchestrator
│   │   │   ├── recover/           # extent reader, writer, verification
│   │   │   ├── session/           # SQLite-backed resumable session
│   │   │   ├── classify/          # file type, category, confidence
│   │   │   └── error.rs
│   │   └── Cargo.toml
│   └── diskwizard-testkit/        # seeded NTFS image builder, ground truth
├── ui/                            # merged React 19 + TS + Vite frontend
├── tests/
│   ├── integration/               # seeded-image end-to-end
│   └── fixtures/                  # generator scripts, expected manifests
├── docs/
└── .github/workflows/
```

· No mock remains in src-tauri/ or ui/. Test doubles, if any, live only in diskwizard-testkit and are never shipped.

Phase 2 — Engine foundation (NTFS only)

Build the Rust core as a pure library, no Tauri dependency, so it is testable on Windows and (where feasible) on Linux against image files.

Device layer

· Open \\.\PhysicalDriveN and \\.\Volume{GUID} via CreateFileW (through the windows crate) with FILE_FLAG_NO_BUFFERING where safe, FILE_SHARE_READ | FILE_SHARE_WRITE as needed, and GENERIC_READ only.
· Query geometry via IOCTL_DISK_GET_DRIVE_GEOMETRY_EX for total size and logical sector size; query physical sector size via IOCTL_STORAGE_QUERY_PROPERTY (STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR). Every unbuffered transfer is aligned to physical sector size in both offset and length — a misaligned unbuffered read on NVMe can take a several-fold throughput slow path.
· Read path: aligned buffers, large reads (start at 16 MiB, sweep to confirm), overlapped I/O with a sliding window of outstanding requests, completion-driven refill. Target: saturate the device, not serialize it.
· Bounded, cancellable, error-mapped. No silent zero-fill. No retry loop that hides a dead sector.

NTFS parser

· Boot sector: validate $NTFS     OEM ID, bytes-per-sector, sectors-per-cluster, MFT cluster, MFTMirr cluster, clusters-per-file-record.
· MFT read: open $MFT via its own data runs; handle fragmented MFT by addressing through extents (refuse a record straddling two extents rather than stitch from the wrong place — see ntfs-recover's approach in worklog/REF-NTFS-DEEP.md). Fall back to $MFTMirr when primary is corrupted.
· Record parsing: USA fixup (validate the USN at the end of each sector, restore originals, reject torn records), attribute header parsing, resident and non-resident attributes, runlist decoding with signed LCN deltas, $ATTRIBUTE_LIST following with depth and cycle limits, $FILE_NAME namespace handling, $DATA named streams, $Bitmap for cluster allocation state.
· Deleted detection: allocated-bit clear on the record, $FILE_NAME parent reference, extent viability check against $Bitmap and file size.
· No libfsntfs DLL dependency. Pure Rust parsing from the on-disk structures. Evaluate ntfs-ng and ntfs-core as either dependencies or reference implementations; if adopted, cite the version and license; if re-implemented, cite the algorithm.

Scan orchestrator

· Quick scan: MFT walk — parse every record, emit live and deleted files, reconstruct parent chain into a tree, stream results as found. Real-time, monotonic progress from records processed vs total records.
· Deep scan: raw sector scan for orphaned FILE records and filesystem remnants, then optional carving of known formats (deferred to Phase 5 — NTFS-first).
· Progress: weighted and monotonic across quick → deep. Percentage from actual work done, not hard-coded. Never jumps to 75%.
· Cancellation: every stage cancels cleanly, partial results preserved.
· Streaming: results delivered to the IPC boundary as discovered, bounded queue with backpressure, throttled UI updates.

Recovery

· Extent reader: reconstruct file data from decoded runs (including fragmented files and resident data), read via the same aligned device layer.
· Writer: destination validation (hard refusal if destination overlaps source), collision naming, path reconstruction, atomic writes, post-write SHA-256 verification against the source extent.
· Never write to the source disk.

Session persistence

· SQLite (rusqlite) with WAL mode, tuned pragmas, paged queries. Schema: nodes (record number, parent, name, size, timestamps, attributes, deleted flag, confidence, extents), scan state (stage, checkpoint, errors), session metadata.
· Checkpoints after each scan batch; resume from the last valid checkpoint; corrupt-checkpoint handling with fallback to the previous valid one or a clear error.

Phase 3 — IPC contract and UI rewire

· Define the IPC surface in src-tauri/src/ipc/ as typed request/response structs (serde), matching what the UI already expects. Every command returns Result<T, AppError>; every error maps deterministically from the engine's error type.
· Commands for request/response (device list, scan start, session load). Events for fire-and-forget notifications. Channels (tauri::ipc::Channel<T>) for high-frequency progress and streaming results — this is the correct primitive for progress and result streaming in Tauri 2, not polling, not events.
· Rewire every UI call site to the real command. Remove every mock. Every loading, empty, error, and partial state in the UI is driven by the real engine.
· No invoke() remains in the UI that is not backed by a real command.

Phase 4 — Validation

Seeded ground truth (non-negotiable):

· diskwizard-testkit generates deterministic NTFS VHDX/VHD images on a Windows runner, formatted NTFS, seeded with known files across categories and sizes, with a JSON manifest recording path, size, SHA-256, timestamps, and attributes.
· Deletion scenarios: recycle-bin delete, permanent delete, delete folder, quick format, MFT-record corruption. For each, capture the expected recoverability characteristics.
· The engine is run against each image; recovered files compared byte-for-byte against the manifest; recovered tree compared against the expected tree.
· Metrics captured: recall, precision, F1, name/path preservation, timestamp preservation, scan time, recovery time, throughput, peak memory, cancellation responsiveness.

Real Windows:

· Every test runs on Windows 7 SP1, Windows 10, and Windows 11 (GitHub runners where possible; document any platform not coverable in CI). Device-level tests use real or simulated disks on the runner.
· The UI, running as a built Tauri app with the real Rust core, is exercised end to end against seeded data. No mock. No fake progress. No fake results.

CI:

· ci.yml (Linux + Windows): cargo fmt --check, cargo clippy -- -D warnings, cargo test, cargo build --release.
· e2e.yml (Windows): build the Tauri app, run the seeded-image end-to-end suite, capture results and artifacts.
· fuzz.yml: fuzz the MFT parser, attribute parser, and runlist decoder with cargo-fuzz. No crash, no panic, no unbounded loop.
· Every workflow green for the right reason. No continue-on-error. No skipped stage without a recorded reason.

Phase 5 — Defer explicitly

Do not implement until NTFS is proven end to end: FAT/exFAT/ext4/HFS+/Btrfs/ZFS/ReFS; carving beyond a placeholder signature registry; VSS; LDM; SMART; imaging; preview. Track each in docs/ROADMAP.md with a precise scope. NTFS done well beats six filesystems done badly.

Non-negotiable constraints

· NTFS first, only. No other filesystem parser in this session. No carving in this session. No SMART, no imaging, no preview beyond what the mock UI already displays and the engine can truthfully back.
· No mock in the product. Every UI call hits the real engine. Test doubles only in diskwizard-testkit, never shipped.
· No fake progress, no fake results, no fake enumeration. Every user-visible value derives from the real engine.
· No hallucination. Every algorithm citation is a reference file + function or a spec section. Every NTFS constant is verified against Microsoft's on-disk documentation or a validated reference implementation. Every performance claim is a captured measurement.
· No shortcuts. No unsafe block without a documented invariant and a test that proves it. No unwrap() on user-controllable input. No integer arithmetic without bounds check at a parse boundary. No recursion without a depth limit.
· Latest stable everything. Rust toolchain at current stable, every crate at latest stable at scaffold, verify before pinning.
· Read-only on the source. The engine never writes to the device it is scanning. The writer writes only to a validated destination.
· Preserve audit trail. Worklogs and ADRs are committed.
· Token in env/git config only.
· Push after every coherent unit. Never force-push. main green.

Validation gates

1. Repo created with the UI merged, history preserved, mocks removed.
2. Engine foundation complete: device layer, NTFS parser, MFT walk, fixup, attributes, runlists, $Bitmap, deleted detection — every one proven by a unit test against a synthetic record.
3. Scan pipeline complete: quick scan emits real deleted and live files on a seeded NTFS image, streams them to the UI, weighted monotonic progress, clean cancellation.
4. Recovery complete: fragmented and resident files recovered byte-identical to the seed manifest, verified by SHA-256.
5. Session persistence complete: save, kill, resume, partial results preserved.
6. IPC complete: every UI call wired to a real command; no mock remains.
7. End-to-end on Windows: seeded NTFS image, quick scan, results streamed, files recovered, hashes match — captured on Windows 10 and Windows 11 (Windows 7 documented for coverage or documented as CI-limited with the reason).
8. Full CI green on Linux and Windows for the right reason.
9. Fuzz smoke: no crash on the MFT, attribute, and runlist parsers.
10. Docs updated: architecture, build, testing, and roadmap reflect the actual state.

Deliverables

1. worklog/UI-SURFACE.md, worklog/REF-NTFS-DEEP.md, worklog/REF-FORENSIC.md, worklog/REF-UX-STREAMING.md, worklog/RUST-CRATES.md, worklog/PLATFORM-DOCS.md, worklog/BUILD-PLAN.md — Phase 0 context sheets, pushed before any code.
2. heicfast/DiskWizard created, UI merged with history, mocks removed, workspace scaffolded, CI baseline green.
3. diskwizard-core: device layer, NTFS parser, scan orchestrator, recovery, session persistence — pure Rust, fully tested.
4. diskwizard-testkit: seeded NTFS image generator, manifest, comparison harness.
5. Tauri IPC layer: typed commands, progress channels, error mapping.
6. UI rewired to the real engine; every mock gone.
7. End-to-end validation on Windows: seeded image, scan, stream, recover, verify — captured in worklog/VALIDATION/.
8. Full CI green on Linux and Windows.
9. docs/ — architecture, build, testing, roadmap.
10. worklog.md — chronological handoff with every SHA, every CI link, every validation artifact, every deferred item with precise scope.
11. All pushed with reference-citing and evidence-citing messages.

TODOs (spawn 20+, complete 19, spawn 20 more)

· T1: Clone the mock UI repo; save this prompt (redacted); create heicfast/DiskWizard; record commits; worklog entry.
· T2: Spawn agents A–G; read every repository and the platform docs end to end; produce the seven Phase 0 context sheets; push.
· T3: Consolidate worklog/BUILD-PLAN.md; push as the gate document.
· T4: Merge the mock UI into DiskWizard/ui/ with history; scaffold the workspace; push.
· T5: Remove every mock from the UI; inventory every invoke() call; push.
· T6: Crate survey — evaluate raw I/O, NTFS parsing, SQLite crates; pin exact versions; push worklog/RUST-CRATES.md.
· T7: Device layer — open, geometry, physical sector size, aligned read, overlapped sliding window; unit tests; push.
· T8: NTFS boot sector and $MFT bootstrap; unit tests against synthetic boot + record 0; push.
· T9: Record parser — USA fixup, attribute header, resident/non-resident, runlist decode; unit tests; fuzz harness; push.
· T10: $Bitmap, $FILE_NAME, $ATTRIBUTE_LIST; unit tests; push.
· T11: Deleted detection and confidence grading; unit tests; push.
· T12: Quick scan — MFT walk, tree reconstruction, streaming results; seeded-image validation; push.
· T13: Session persistence — SQLite schema, checkpoints, resume; push.
· T14: Recovery — extent reader, writer, overlap refusal, hash verification; seeded-image byte comparison; push.
· T15: IPC layer — typed commands, progress channels, error mapping; wire every UI call; push.
· T16: diskwizard-testkit — seeded NTFS image generator, deletion scenarios, manifest, comparison; push.
· T17: End-to-end validation on Windows 10 and 11; capture artifacts; push.
· T18: Full CI sweep — Linux and Windows green; fuzz smoke; fix every red; push.
· T19: Docs — architecture, build, testing, roadmap; update every doc to reality; push.
· T20: Handoff — worklog.md complete with every SHA, CI link, validation artifact, deferred item with precise scope; final push.

Final reminder

· NTFS only. Done well. Proven on real Windows with seeded ground truth. Everything else is deferred with a precise scope.
· No mock in the product. The UI speaks to the real engine or it does not ship.
· No hallucination. Every NTFS constant verified against Microsoft docs or a validated reference. Every algorithm cited. Every performance claim measured.
· No shortcuts, no unwrap() on user input, no unsafe without a documented invariant and a test.
· Latest stable Rust and every crate. Pin exact. Verify at scaffold.
· Work long-horizon. Commit and push often. main green at every push.
· Save this prompt to worklog/session-diswizard-foundation-prompt.md (token redacted), read twice, start T1.

Good luck.
```

## Session-observed corrections to this prompt (recorded at T1)

These are captured measurements/observations from the actual environment, made before any code was written. Where the prompt's assumptions disagree with observed reality, reality is recorded here and followed.

- **Rust stable is 1.100.1 (2026-11-25), not 1.99.1.** Verified by rustup in this session (`rustc 1.100.1 (20ddd0171 2026-11-25)`). The prompt itself mandates "verify at scaffold, pin exact", so `rust-toolchain.toml` pins 1.100.1.
- **Windows 7 SP1**: current stable Rust dropped Windows 7 in 1.78+. Covering Win7 with a current toolchain requires the tier-3 `x86_64-win7-windows-msvc` target or an older pinned toolchain; documented as CI-limited in docs/ROADMAP.md rather than silently claimed.
- **Sandbox is Linux (Debian 13 userspace, 5.10 kernel), no root, no FUSE.** NTFS seeding on Linux therefore uses real `mkntfs` (ntfs-3g built from source, GPLv2, used ONLY as an external build tool — no code copied into this MIT repo) plus deterministic record-level surgery for deletion scenarios, which produces the exact on-disk state of a deleted record (in-use flag clear, clusters freed in $Bitmap). Real deletions through the filesystem happen on the Windows runner (T17).
