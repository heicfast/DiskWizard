# ADR 0001 — Engine foundation: pure-Rust NTFS core behind a typed bridge

Status: Accepted (records the decision set the repository already executes;
written down retroactively in the production-hardening session so the ADR
series starts with the architecture it builds on).

Date: 2026-12-01

## Context

DiskWizard began as a UI-complete product with a simulated core (milestones
1–4, preserved in git history), then received a real engine
(`crates/diskwizard-core`, session "NTFS recovery engine foundation"), a
real device layer validated against real VHDs on Windows runners, and the
full connector bridge (`crates/diskwizard-ipc` + `src-tauri` commands +
the TS adapter — commit 49d18b4).

## Decision

1. **Pure-Rust NTFS engine**, no FFI parsers, no libfsntfs — re-implemented
   from documented on-disk layouts and cited reference implementations
   (worklog/PLATFORM-DOCS.md, REF-NTFS-DEEP.md, REF-FORENSIC.md).
2. **Layering:** `ui/` (React) talks only to the connector contract
   (`ui/src/connector/contract.ts`); `src-tauri` is a thin typed shell;
   `diskwizard-ipc` is the Tauri-free bridge (testable on Linux against
   seeded images); `diskwizard-core` is the engine. The engine never leaks
   past the bridge; the bridge never leaks into the shell.
3. **One shell** (`src-tauri`, the workspace member) — the mock-era
   `ui/src-tauri` shell was removed as dead code (production-hardening
   session, evidence in docs/audits/AUDIT-DEAD-CODE.md).
4. **Honest typed errors over simulated data:** operations the engine
   cannot truthfully back return typed errors (`not-implemented`,
   `health-unavailable`), never fabricated values.
5. **NTFS-first discipline** (docs/ROADMAP.md): one filesystem done well
   before any others; deep scan, $ATTRIBUTE_LIST following, and the
   overlapped reader are explicitly scoped roadmap items.

## Consequences

- The bridge is fully testable on Linux; only Win32 calls live in
  `cfg(windows)` blocks, linted for the Windows target before every push
  (`scripts/dev/check-windows.sh`).
- Real-volume validation runs on GitHub Windows runners against real VHDs
  (`device-e2e.yml`) — the layer that found the seek-pointer,
  runlist-endianness, cache-coherency, and initialized-size bugs.
- ADR 0002 decides the privilege model for the raw-device layer this
  architecture implies.
