# DiskWizard Phase-0 — Rust Crate Ecosystem Survey (Agent E)

**Verification date: 2026-11-30.** Every version, license, MSRV, repo URL and release date below was
pulled live from the crates.io HTTP API on this date (`GET /api/v1/crates/<name>` and
`GET /api/v1/crates/<name>/<version>`, User-Agent `diskwizard-crate-survey`). API coverage facts were
checked against docs.rs (windows-sys), the official windows-rs docs mirror (microsoft.github.io/windows-docs-rs),
the Tauri v2 docs, and sqlite.org. No `cargo` was run; no lockfiles were created. Survey toolchain
context: Rust 1.100.1 stable (2026-11-25) — every adopted MSRV below is ≤ 1.100.1.

Survey scripts and raw JSON responses are preserved for audit under
`/home/z/my-project/scripts/` (`dw_crate_survey.py`, `dw_crates_cache.json`, `dw_feature_details.json`,
`dw_docs_checks.sh`, `dw_checks_part2.py`, `dw_checks_part3.py`, `dw_checks_part4.sh`, `dw_checks_part5.sh`).

**Verdict scale** (based on last release date and published status): *alive* = release within ~12 months;
*stale* = 1–3 years; *dormant/abandoned* = >3 years, or explicitly announced unmaintained, or only
pre-releases published. **Decision scale**: ADOPT = pin for scaffold; REFERENCE = read/cite only, not a
dependency; REJECT = do not use.

---

## 1. Raw device I/O (Windows)

All facts verified 2026-11-30 via the crates.io HTTP API.

| crate | latest version (verified 2026-11-30) | license | MSRV | last release | maintenance verdict | decision + reason |
|---|---|---|---|---|---|---|
| windows | 0.62.2 | MIT OR Apache-2.0 | 1.82 | 2025-10-06 | alive (see generation note below) | **ADOPT** — primary Win32 bindings; covers every raw-device API we need (see coverage table) |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | 1.71 | 2025-10-06 | alive (same repo) | **REFERENCE** — same metadata, flat FFI, zero-overhead twin; switch only if the typed crate's cost ever matters |
| windows-version | 0.100.0 | MIT OR Apache-2.0 | 1.95 | 2026-09-03 | alive | **REFERENCE** — Windows version info for runtime OS gating (Win7/Win10 behavior differences); adopt later if needed. Note it rides the new 0.100 generation (MSRV 1.95) |
| windows-versions | NOT ON CRATES.IO (404) | — | — | — | — | — does not exist (verified 2026-11-30) |
| windows-num-versions | NOT ON CRATES.IO (404) | — | — | — | — | — does not exist (verified 2026-11-30); the real crate of this kind is `windows-version` |

**API coverage we require** — symbol presence verified 2026-11-30. For `windows-sys 0.61.2` on
docs.rs (HTTP 200, symbol present in page); for `windows 0.62.2` on the official mirror
`https://microsoft.github.io/windows-docs-rs/doc/...` (HTTP 200, symbol present) — docs.rs itself builds
the `windows` crate with **default features only** (`default = ["std"]`), so all Win32 pages 404 on
docs.rs for that crate; that is a docs-hosting artifact, not missing coverage.

| API we need | module (windows 0.62.2 / windows-sys 0.61.2) | cargo feature flag |
|---|---|---|
| `CreateFileW` (open `\\.\PhysicalDriveN`, `\\.\Volume{GUID}`) | `Win32::Storage::FileSystem` | `Win32_Storage_FileSystem` |
| `FILE_FLAG_NO_BUFFERING` constant | `Win32::Storage::FileSystem` | `Win32_Storage_FileSystem` |
| `DeviceIoControl` | `Win32::System::IO` | `Win32_System_IO` |
| `OVERLAPPED` | `Win32::System::IO` | `Win32_System_IO` |
| `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` | `Win32::System::Ioctl` | `Win32_System_Ioctl` |
| `IOCTL_STORAGE_QUERY_PROPERTY` | `Win32::System::Ioctl` | `Win32_System_Ioctl` |
| `DISK_GEOMETRY_EX` | `Win32::System::Ioctl` | `Win32_System_Ioctl` |
| `STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR` | `Win32::System::Ioctl` | `Win32_System_Ioctl` |

Feature flags confirmed present in the crates.io feature maps of windows 0.62.2 (674 features) and
windows-sys 0.61.2 (247 features). Verified URLs (all HTTP 200 on 2026-11-30):
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/Storage/FileSystem/fn.CreateFileW.html`
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/System/IO/fn.DeviceIoControl.html`
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/System/IO/struct.OVERLAPPED.html`
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/System/Ioctl/constant.IOCTL_DISK_GET_DRIVE_GEOMETRY_EX.html`
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/System/Ioctl/constant.IOCTL_STORAGE_QUERY_PROPERTY.html`
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/System/Ioctl/struct.DISK_GEOMETRY_EX.html`
- `https://docs.rs/windows-sys/0.61.2/windows_sys/Win32/System/Ioctl/struct.STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR.html`
- Same seven paths under `https://microsoft.github.io/windows-docs-rs/doc/windows/...` for the `windows` crate, plus
  `.../Win32/Storage/FileSystem/constant.FILE_FLAG_NO_BUFFERING.html`.

**Rename warning:** there is **no `Win32_Storage_Ioctl` feature** in current releases. The IOCTL/geometry
types live under `Win32::System::Ioctl` / feature `Win32_System_Ioctl`. Verified: `Win32_Storage_Ioctl` is
absent from the feature maps of windows 0.59.0, 0.60.0, 0.61.3, 0.62.2 and windows-sys 0.59.0, 0.60.2,
0.61.2, and the old module path (`Win32/Storage/Ioctl/...`) returns 404 on docs.rs for 0.61.2. Tutorials
predating the windows 0.59 / windows-sys 0.59 generation (late 2024) that use `Win32::Storage::Ioctl` are
outdated.

**windows-rs generation note (verified 2026-11-30):** the umbrella crates `windows` (0.62.2) and
`windows-sys` (0.61.2) were last published 2025-10-06, while the windows-rs family crates
(`windows-core`, `windows-registry`, `windows-result`, `windows-strings`, `windows-version`) cut a new
**0.100.0 generation on 2026-09-03** (MSRV 1.95). `windows 0.62.2` still depends on
`windows-core ^0.62.2` (+ `windows-collections ^0.3.2`, `windows-future ^0.3.2`, `windows-numerics ^0.3.1`
— from the crates.io dependencies endpoint), so pinning 0.62.2 is self-consistent. The project is clearly
active (family generation shipped Sept 2026; ~124M / ~552M 90-day downloads). Expect a matching
`windows` umbrella release on the 0.100 line; re-verify at scaffold.

---

## 2. NTFS parsing candidates

All facts verified 2026-11-30 via the crates.io HTTP API. Honest production assessment: **none of these
is a battle-tested recovery engine.** Every live candidate had its first crates.io releases in 2026, and
usage (recent downloads) is in the hundreds-to-thousands range. DiskWizard implements its own pure-Rust
parser (per the foundation prompt); these crates are study material at most.

| crate | latest version (verified 2026-11-30) | license | MSRV | last release | maintenance verdict | decision + reason |
|---|---|---|---|---|---|---|
| ntfs | 0.4.0 | MIT OR Apache-2.0 | 1.60 | 2023-06-13 | abandoned (no release in 3.5 y) | **REFERENCE** — ColinFinck's classic clean read-only parser; excellent on-disk-structure reference (boot, MFT, attributes), not a dependency |
| ntfs-ng | 0.1.2 | MIT OR Apache-2.0 | 1.99 | 2026-10-27 | alive (0.1.0/0.1.1/0.1.2 all 2026-10-25..27) | **REFERENCE** — brand-new 0.1.x (3 releases in 3 days); cite its zero-copy records + parallel MFT scan approach, do not depend on it |
| ntfs-core | 0.10.0 | Apache-2.0 | 1.85 | 2026-11-12 | alive (steady 0.9.6 → 0.10.0 cadence since Jul 2026) | **REFERENCE** — healthiest candidate ("pure-Rust from-scratch reader, MFT, attributes, indexes, data runs, over any Read+Seek"), but young; our engine needs deleted-record/deep-scan semantics beyond a reader |
| ntfs-reader | 0.6.0 | MIT OR Apache-2.0 | 1.88.0 | 2026-10-01 | alive (5 releases Sep–Oct 2026) | **REFERENCE** — steady monthly releases; scope is "read MFT and USN journal" only |
| atlas-ntfs | 26.0.2-a (pre-release tag; only 2 versions ever, both 2026-11-25) | MIT OR Apache-2.0 | 1.88 | 2026-11-25 | alive but unproven (7 downloads/90d; **no stable release exists**) | **REJECT** — pre-release-only versioning, single-day double release, near-zero usage; at most skim its LZNT1/ADS/reparse-point claims later |
| exhume_ntfs | 0.3.1 | **GPL-3.0-only** | 1.92 | 2026-11-27 | alive (family-wide releases 2026-10/11) | **REJECT as dependency — GPL-3.0-only is incompatible with an MIT product binary**; REFERENCE-only for parsing behavior/algorithms (no code copying) |
| exhume-ntfs | (same crate as exhume_ntfs — crates.io canonicalizes `-`/`_`) | — | — | — | — | same row as above |
| exhume_ntfs_base | NOT ON CRATES.IO (404) | — | — | — | — | does not exist (verified 2026-11-30) |

**Disambiguation (important):** there are **two unrelated "exhume" projects**.
1. `exhume_ntfs` (repo `github.com/forensicxlab/exhume_ntfs`) — DFIR artifact-extraction family from the
   `forensicxlab` org. The crates.io search for "exhume" (2026-11-30) shows the whole active family, all
   updated 2026-10-26 / 2026-11-27: `exhume_artefacts` 0.6.1, `exhume_indexer` 0.7.0, `exhume_grep` 0.3.1,
   `exhume_filesystem` 0.7.1, `exhume_body` 0.7.0, `exhume_partitions` 0.5.0, `exhume_agent` 0.4.1,
   `exhume_apfs` 0.3.0, `exhume_exfat` 0.3.0, `exhume_extfs` 0.3.0, `exhume_lvm` 0.3.0, `exhume_ntfs` 0.3.1.
   This is the one the survey cares about. GPL-3.0-only — reference only.
2. `exhume` (repo `github.com/sniner/exhume`, v0.6.0, 2026-07-21, GPL-3.0-or-later, 6 downloads/90d) — a
   completely different "resumable disk imaging and rescue tool (friendlier dd / dd_rescue)". Not an
   NTFS parser; effectively unused. Do not confuse it with the forensicxlab family.

Repo-level activity (stars, pushed_at) could not be fetched — GitHub API returned 403 (rate-limited
unauthenticated) for all 9 attempts; see "Unverified / gaps". crates.io release dates above are
themselves proof of repo pushes.

---

## 3. Embedded storage

All facts verified 2026-11-30 via the crates.io HTTP API.

| crate | latest version (verified 2026-11-30) | license | MSRV | last release | maintenance verdict | decision + reason |
|---|---|---|---|---|---|---|
| rusqlite | 0.43.0 | MIT | 1.89.0 | 2026-11-15 | alive (4 releases in the last month: 0.41.0 2026-10-24 → 0.43.0 2026-11-15; 71.4M downloads/90d) | **ADOPT** — SQLite via `features = ["bundled"]` (compiles SQLite into the binary; confirmed in the 0.43.0 feature map: `bundled → ["libsqlite3-sys?/bundled", "modern_sqlite"]`); WAL journal mode enabled per-connection at runtime with `PRAGMA journal_mode=WAL` (SQLite semantics verified at https://www.sqlite.org/wal.html; `Connection::pragma_update` present in rusqlite 0.43.0 docs). The project's "SQLite for durability" preference stands: decades of crash testing, WAL, tooling, paged queries |
| redb | 5.0.0 | MIT OR Apache-2.0 | 1.90 | 2026-11-18 | alive (fast cadence 4.4.0 → 5.0.0 within ~6 weeks; 7.5M downloads/90d) | **REFERENCE** — healthy pure-Rust embedded KV store, but loses the durability argument to SQLite for our session-store use case; keep as the fallback if SQLite ever fails us |
| sled | 1.0.0-alpha.124 (pre-release; last **stable** is 0.34.7 of 2021-09-12) | MIT OR Apache-2.0 | none declared | 2024-10-11 (last alpha) | dormant — no release of any kind in >2 years, stable line untouched since 2021 | **REJECT** — abandoned in practice; the project's "prefer SQLite" decision is correct |

Note on rusqlite 0.43.0 defaults: `default = ["cache", "ffi-sqlite-wasm-rs"]` — pin
`default-features = false, features = ["bundled"]` deliberately so Windows builds vendor SQLite and do
not pull the wasm sqlite bridge. A `wal` feature flag also exists in the 0.43.0 feature map (`hooks`
enables it); the operative WAL switch remains the runtime PRAGMA.

---

## 4. Hashing & serialization

All facts verified 2026-11-30 via the crates.io HTTP API.

| crate | latest version (verified 2026-11-30) | license | MSRV | last release | maintenance verdict | decision + reason |
|---|---|---|---|---|---|---|
| sha2 | 0.11.3 | MIT OR Apache-2.0 | 1.88 | 2026-11-30 (same day; 0.11.2 of 2026-11-25 is **yanked**) | alive (RustCrypto; 432.6M downloads/90d) | **ADOPT** — SHA-256 for post-recovery verification. Caveats: 0.11.3 is a same-day fix for a yanked 0.11.2; the 0.11 line is stable since 2026-03-25. Battle-tested fallback line if 0.11.3 misbehaves: 0.10.9 (2025-04-30). 0.11 defaults are `["alloc", "oid"]`; there is no `std` feature flag in the 0.11 line |
| hex | 0.4.3 | MIT OR Apache-2.0 | none declared | 2021-03-03 | feature-frozen (5.7 y) but complete and stable (232.5M downloads/90d) | **ADOPT** — de-facto standard hex codec; nothing to maintain. See MSRV-gaps note |
| serde | 1.0.229 | MIT OR Apache-2.0 | 1.56 | 2026-07-18 | alive | **ADOPT** — IPC/session type derivation |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | 1.71 | 2026-10-11 | alive | **ADOPT** — manifest (testkit ground truth) + IPC payloads |
| bincode | 3.0.0 | MIT | 1.85.0 | 2025-12-16 | **ABANDONED — final release is a tombstone.** Verified by unpacking `bincode-3.0.0.crate` from static.crates.io: `src/lib.rs` is a single `compile_error!("https://xkcd.com/2347/");` and the README announces "Bincode is now unmaintained … No further releases will be published", recommending `wincode` (bincode-compatible), `postcard`, `rkyv`. Repo README points to sourcehut | **REJECT** — the latest version does not even compile by design; the last functional release is 2.0.1 (2025-03-10). Successors all verified alive: postcard 2.0.0-rc.2 (2026-11-29, MSRV 1.85 — latest is an RC), wincode 0.6.3 (2026-10-13, anza-xyz), rkyv 0.8.18 (2026-08-05). DiskWizard needs no compact binary format now (SQLite + JSON cover persistence and IPC); revisit `wincode`/`postcard` if a binary index format is ever wanted |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | 1.77 | 2026-09-23 | alive | **ADOPT** — typed error enums for engine/ipc layers |
| tracing | 0.1.44 | MIT | 1.65.0 | 2025-12-18 | alive (tokio-rs) | **ADOPT** — structured scan/recover telemetry |
| uuid | 1.29.3 | Apache-2.0 OR MIT | 1.89.0 | 2026-11-17 | alive | **ADOPT** — session/scan ids; features `v4`, `v7`, `serde` confirmed in the 1.29.3 feature map (`v5`, `v6` also present) |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 | 1.65 | 2026-10-21 | alive | **ADOPT** — mmap of image files / large artifacts on the Linux dev path |
| chrono | 0.4.45 | MIT OR Apache-2.0 | 1.62.0 | 2026-06-04 | alive (chronotope) | **ADOPT** — timestamps. serde support via optional `serde` dependency (verified in the 0.4.45 crate package; pin with `features = ["serde"]`). NOTE: the crates.io API feature map for 0.4.45 omits the implicit `serde` feature — a reporting quirk, the tarball Cargo.toml is authoritative |
| time | 0.3.55 | MIT OR Apache-2.0 | 1.88.0 | 2026-08-01 | alive | **REFERENCE** — equally maintained (serde + `serde-human-readable` features confirmed); we choose chrono for ecosystem ubiquity and lower MSRV; either works |
| rand | 0.10.4 | MIT OR Apache-2.0 | 1.85 | 2026-11-15 | alive (0.10 stable line since 2026-02-08; 702.4M downloads/90d) | **ADOPT** — testkit determinism: seed via `SeedableRng::seed_from_u64` (verified on docs.rs 0.10.4); `StdRng` is `ChaCha12Rng` (verified on docs.rs). Defaults `["std","std_rng","sys_rng","thread_rng"]`. Rule for the testkit: construct explicitly seeded `StdRng`/`ChaCha12Rng`, never `thread_rng()` |

---

## 5. Tauri 2 stack

All facts verified 2026-11-30 via the crates.io HTTP API.

| crate | latest version (verified 2026-11-30) | license | MSRV | last release | maintenance verdict | decision + reason |
|---|---|---|---|---|---|---|
| tauri | 2.13.0 | Apache-2.0 OR MIT | 1.92 | 2026-11-28 | alive (2.12.x throughout Nov 2026; note `max_version` is 3.0.0-alpha.6 of 2026-11-06 — we stay on 2.x) | **ADOPT** — app shell. `tauri::ipc::Channel` **confirmed present in 2.x**: https://docs.rs/tauri/2.13.0/tauri/ipc/struct.Channel.html (HTTP 200, verified 2026-11-30) and documented for high-frequency streaming at https://v2.tauri.app/develop/calling-rust/ (verified 2026-11-30) |
| tauri-build | 2.8.0 | Apache-2.0 OR MIT | 1.92 | 2026-11-28 | alive (in lockstep with tauri) | **ADOPT** — build-script support for the src-tauri app crate |
| tauri-plugin-dialog | 2.8.4 | Apache-2.0 OR MIT | 1.90 | 2026-10-28 | alive (current file-dialog plugin; 3.0.0-alpha.4 exists, we take 2.x) | **ADOPT** — native open/save dialogs + folder picker for scan-source selection |
| tauri-plugin-opener | 2.7.3 | Apache-2.0 OR MIT | 1.90 | 2026-11-10 | alive | **REFERENCE** — open/reveal in Explorer; adopt when that UI surface is actually wired (confirm against Agent A's UI inventory first) |

---

## 6. Fuzzing

All facts verified 2026-11-30 via the crates.io HTTP API.

| crate | latest version (verified 2026-11-30) | license | MSRV | last release | maintenance verdict | decision + reason |
|---|---|---|---|---|---|---|
| cargo-fuzz | 0.13.2 | MIT OR Apache-2.0 | none declared | 2026-06-09 | alive (rust-fuzz) | **ADOPT (as tooling, not a dependency)** — it is a cargo **subcommand** bin crate: installed with `cargo install cargo-fuzz` (verified in its README), never a `[dependencies]` entry; drives `cargo fuzz init/run` for the MFT/attribute/runlist fuzz targets |
| libfuzzer-sys | 0.4.13 | (MIT OR Apache-2.0) AND NCSA | none declared | 2026-06-04 | alive (rust-fuzz) | **ADOPT** — the library the fuzz targets depend on (added automatically by `cargo fuzz init`); license includes LLVM libFuzzer's NCSA — dev-only, does not infect the shipped app. See MSRV-gaps note |

---

## PINNED FOR SCAFFOLD

Exact starting pins (all "latest stable" per the foundation prompt, re-verify at scaffold):

```toml
# diskwizard-core
windows   = "0.62.2"   # features: ["Win32_Storage_FileSystem", "Win32_System_IO", "Win32_System_Ioctl"]
rusqlite  = "0.43.0"   # default-features = false, features = ["bundled"]; WAL via PRAGMA journal_mode=WAL
sha2      = "0.11.3"
hex       = "0.4.3"
serde     = { version = "1.0.229", features = ["derive"] }
serde_json = "1.0.154"
thiserror = "2.0.21"
tracing   = "0.1.44"
uuid      = { version = "1.29.3", features = ["v4", "v7", "serde"] }
memmap2   = "0.9.12"
chrono    = { version = "0.4.45", features = ["serde"] }
rand      = "0.10.4"

# src-tauri
tauri              = "2.13.0"
tauri-build        = "2.8.0"
tauri-plugin-dialog = "2.8.4"

# tooling (not Cargo [dependencies])
cargo-fuzz     = 0.13.2   # cargo install cargo-fuzz
libfuzzer-sys  = 0.4.13   # dev dep of the fuzz targets, managed by cargo fuzz init
```

Not pinned, recorded for later: `windows-sys` 0.61.2 (fallback bindings), `windows-version` 0.100.0
(OS gating), `tauri-plugin-opener` 2.7.3 (reveal-in-Explorer), `redb` 5.0.0 (storage fallback),
`time` 0.3.55 (timestamp alternative), `wincode` 0.6.3 / `postcard` (bincode successors, only if a
binary format is ever wanted).

## Latest versions with NO MSRV declared (`rust_version` absent on crates.io)

- `hex` 0.4.3 — released 2021, pre-dates common MSRV declarations; trivial, dependency-free crate.
- `cargo-fuzz` 0.13.2 and `libfuzzer-sys` 0.4.13 — rust-fuzz crates do not declare MSRV; both are
  dev/tooling-side only, built with our pinned 1.100.1 toolchain.
- `sled` 1.0.0-alpha.124 — rejected anyway.

All ADOPTED pins above declare an MSRV; the highest adopted MSRV is tauri 1.92 — comfortably below the
1.100.1 toolchain.

---

## Unverified / gaps

- **GitHub API blocked:** all 9 unauthenticated `api.github.com` calls returned HTTP 403 (rate limit)
  during this survey (NTFS candidate repos, forensicxlab org listing, microsoft/windows-rs activity).
  Repo-level facts (stars, pushed_at, archived status, issue counts) are therefore NOT verified; repo
  activity was inferred from crates.io release dates, which are proof of pushes but not of repo health
  beyond publishing.
- **windows umbrella gap:** `windows` 0.62.2 / `windows-sys` 0.61.2 (2025-10-06) lag one generation
  behind windows-rs's family crates at 0.100.0 (2026-09-03). Unknown as of 2026-11-30 whether/when a
  `windows` 0.100 umbrella ships, or what its feature-flag layout will be. Re-verify at scaffold; the
  0.62.2 pin is self-consistent (depends on `windows-core ^0.62.2`).
- **sha2 0.11.3 released today (2026-11-30)**, immediately after 0.11.2 was yanked (2026-11-25). It is
  the newest stable, but watch for a follow-up; the fallback line is 0.10.9 (2025-04-30).
- **docs.rs cannot serve the `windows` crate's Win32 pages** (built with default features only, `default
  = ["std"]`): use `https://microsoft.github.io/windows-docs-rs/` for that crate's API docs. Verified
  2026-11-30; expected still to be true at scaffold.
- **chrono 0.4.45:** the crates.io API feature map omits the implicit `serde` feature; serde support was
  verified from the crate package itself (optional `serde` dependency, `[package.metadata.docs.rs]
  features = ["serde"]`). Confirm `chrono = { features = ["serde"] }` resolves at scaffold.
- **postcard's latest is 2.0.0-rc.2 (RC, 2026-11-29)** — its stable 1.x line was not enumerated (only
  relevant if a binary format is wanted later).
- **NTFS candidates' internals** (test coverage, parser completeness, corruption tolerance) were not
  audited — the GitHub API block plus the "keep it light" docs.rs budget mean these crates were judged on
  crates.io metadata, release cadence, descriptions and licenses only. Agent B's deep-dive (REF-NTFS-DEEP)
  covers ntfs-recover/mft-rescue source, which complements this section.
- **`tauri-plugin-opener` relevance** depends on whether the UI (Agent A's inventory) actually exposes
  "reveal in Explorer"; not pinned until that is known.
- `atlas-ntfs` versioning ("26.0.x-a", no stable release) is unusual; if it is ever referenced, pin the
  exact pre-release tag and document why.
