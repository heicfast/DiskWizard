# DiskWizard — Windows NTFS recovery engine

DiskWizard is a Windows NTFS file-recovery engine and desktop app: a pure-Rust NTFS
core (`crates/diskwizard-core`) behind the merged Tauri 2 + React UI (`ui/`,
from [recovery-wizard-ui-new](https://github.com/heicfast/recovery-wizard-ui-new),
history preserved).

**Current state (honest):** engine foundation complete and tested on Linux against
deterministic synthetic NTFS images — boot/BPB parse, USA fixup (torn records
rejected), attribute iteration (resident + non-resident), runlist decode (signed LCN
deltas, sparse), $FILE_NAME (parent refs, namespaces), $Bitmap, MFT walk with
extent-addressed record reads + $MFTMirr fallback, quick scan with tree
reconstruction (orphans/cycles), deletion detection + confidence, recovery with
byte-identical SHA-256 verification, SQLite session persistence (WAL, checkpoints).
Windows raw-device layer (`crates/diskwizard-core/src/device/raw.rs`) is written and
cited but is compile-verified only on Windows CI — see `worklog.md` for exactly what
is and is not validated.

Scope discipline: NTFS only, no carving/imaging/VSS (docs/ROADMAP.md). SMART is now REAL: hybrid IOCTL (NVMe health log + ATA attributes) + WMI reliability counters (worklog/SMART-PLAN.md; hardware validation evidence worklog/VALIDATION/SMART/).
Phase-0 research with per-claim citations lives in `worklog/`; the plan is
`worklog/BUILD-PLAN.md`. Reference projects (TestDisk, Sleuth Kit, ntfs-recover,
mft-rescue, halim-recovery, sectorforge) were studied with agents and re-implemented
from understanding with citations — no code copied.

## Build

```bash
rustup show          # installs the pinned toolchain from rust-toolchain.toml
cargo test           # engine + testkit (default members)
cargo test --workspace  # full workspace incl. src-tauri (Windows: full app shell)
```

The UI (pnpm + Node 24): `cd ui && pnpm install && pnpm build`.
The Tauri shell: `cargo build -p diskwizard-app` (frontend build config in
`src-tauri/tauri.conf.json`).
