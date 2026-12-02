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
byte-identical SHA-256 verification, `.rsf` JSON session files in the bridge
(`crates/diskwizard-ipc/src/state.rs` — no SQLite; the old core-side SessionStore
was removed as dead code, see docs/ROADMAP.md).
Windows raw-device layer (`crates/diskwizard-core/src/device/raw.rs`) is
runtime-validated by the `device-e2e` workflow against real VHDs and
clippy-checked for msvc from Linux (`scripts/dev/check-windows.sh`) — see
`worklog.md` for exactly what is and is not validated. The full 36-op
`RecoveryConnector` contract is wired to the real engine through
`crates/diskwizard-ipc` + `src-tauri` (39 commands, Channel-based streaming —
ARCHITECTURE.md). Inside the Tauri shell the UI always talks the real engine (runtime
detection); the deterministic mock simulator serves browser dev/preview
and the test suite. Production builds EXCLUDE the simulator at build time
(vite mock-exclusion → a throwing stub); `VITE_CONNECTOR=mock` /
`pnpm build:mock` opts in for dev preview and e2e. The shipped bundle
contains no simulator code.

Scope discipline: NTFS only, no carving/imaging/VSS (docs/ROADMAP.md, SCOPE.md). SMART is now REAL: hybrid IOCTL (NVMe health log + ATA attributes) + WMI reliability counters (worklog/SMART-PLAN.md; hardware validation evidence worklog/VALIDATION/SMART/).
Phase-0 research with per-claim citations lives in `worklog/`; the plan is
`docs/audits/BUILD-PLAN.md`. Reference projects (TestDisk, Sleuth Kit, ntfs-recover,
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
