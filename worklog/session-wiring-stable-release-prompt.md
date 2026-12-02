# Session Prompt — Full Wiring, Real Data & First Stable Release

> Session of 2026-12-02. Token redacted (env/git config only, never committed — RULES).
> Baselines: DiskWizard @ `60d0424` (pre-session), research corpus @ `be0cfe9` (read-only reference).

## Objective

Bring DiskWizard to its first stable release by removing every mock, simulated, and hardcoded
surface and wiring the UI end to end to the real Rust core and its real APIs. Read the full
current state first, update every document to reality, then wire everything — UI → IPC →
core → device → database — with production-grade quality. Use the research corpus as the
reference for the local database design. Fix every issue surfaced during wiring. Ship the
stable release only when everything is real, working, and documented.

Repos:
- Product (target): https://github.com/heicfast/DiskWizard
- Research corpus (reference for local database design and behavior): https://github.com/heicfast/easeus-drw-research
- Token (env/git config only, never committed): ghp_…

## Phase 0 — Parallel read, then plan

Agents (mandatory, before any change): A (product state → worklog/PRODUCT-STATE.md),
B (mock inventory → worklog/MOCK-INVENTORY.md), C (core API surface →
worklog/CORE-SURFACE.md), D (UI expectations → worklog/UI-EXPECTATIONS.md),
E (reference local database → worklog/REF-DATABASE.md), F (doc inventory →
worklog/DOC-INVENTORY.md), G (cross-reference plan → worklog/WIRING-PLAN.md).

Consolidate → push → then implement. Nothing changes before worklog/WIRING-PLAN.md is
the gate document.

## Phase 1 — Update all docs to current reality

Before wiring, docs describe what actually exists. README/ARCHITECTURE/BUILD/TESTING/
RELEASE/SECURITY/SCOPE, docs/CAPABILITY-MATRIX.md, every per-module doc, every ADR,
every worklog. Historical content marked historical, moved to docs/audits/ where
genuinely historical. docs/OPEN-ITEMS.md — every known unfixed issue, accurately scoped.
Every doc update committed with evidence.

## Phase 2 — Remove all mocks, simulated, and hardcoded surfaces

Every MOCK-INVENTORY.md entry resolved one of three ways: real implementation replaces
mock; truthful disabled ("not available" / "coming soon", surface disabled, not faked);
removed entirely (UI + IPC + code, no dead mock left). No fake progress, no fake SMART,
no fake device list, no fake results, no fake totals, no fake timing/ETA/speed, no hardcoded
constants that should be configured or measured, no test doubles outside test scope.
Every removal has a test proving the real path handles the case.

## Phase 3 — Local database matching the reference design

Align DiskWizard's embedded store to the corpus's local database design (worklog/REF-DATABASE.md):
schema alignment (sessions, nodes, extents, errors, checkpoints, filters, scan progress — same
semantics), persistence behavior (WAL, pragmas, checkpoint frequency, crash recovery, resume),
session format (resumable across restarts), query behavior (paged queries, filter pushdown,
count-only, priority ordering). No fabrication: corpus-silent areas preserved and recorded as
UNRESOLVED. Migrations written where schema changes; no silent data loss.

## Phase 4 — Wire everything end to end

Chain: UI component → state store → IPC command/channel → Tauri command handler →
core API → device/database. Scan flow, device list, results, recovery, session save/load,
health, settings — every state (initial, loading, streaming, empty, error, partial,
cancelled, complete) driven by the real core. Every IPC command and channel typed (serde),
every error mapped, every cancellation honored, threading contract in
docs/IPC-CONTRACT.md.

## Phase 5 — Fix every issue surfaced during wiring

Root-cause fixes only: shape mismatch fixed on the wrong side, missing capability
implemented or truthfully disabled, wrong value traced to source, hang/freeze diagnosed
and fixed, leak fixed and verified, unhandled error surfaced, stale doc updated, dead
dependency removed. Every fix with a regression test that fails before and passes after,
plus a before/after capture.

## Phase 6 — First stable release

Full test suite on Windows, full CI matrix green for the right reason, release artifact
built, installed on clean Windows, every surface exercised (device list, disk health,
scan, streaming results, filters, tree browsing, recovery, session save/load, settings,
cancel, close, minimize). Evidence in worklog/VALIDATION/STABLE-RELEASE/. Stable release
tag (v1.0.0 or the scheme). Release notes truthful: works, deferred, known limitations.

## Rules

No fake anything; docs match code; reference for the database (align where documented,
preserve and document gaps); no hallucination; no shortcuts (no unwrap() on user input,
no unsafe without documented invariants, no silent error swallow, no masked failure, no
continue-on-error in CI); no regression; preserve audit trail; token in env/git config
only; push after every coherent unit; never force-push; main green.

## Environment constraints recorded at session start (2026-12-02)

- Linux sandbox (no Windows runner, no real disks). Windows-only surfaces validated via
  CI (GitHub Actions) where workflows exist, plus code-level guarantees (types + tests).
- No cargo/rustc initially installed in-sandbox; toolchain per rust-toolchain.toml.
- The corpus (1.3 G, 11.5k files) is read-only reference material.

## TODOs

T1 clone & record · T2 Phase 0 sheets A–G · T3 WIRING-PLAN gate · T4 docs-to-reality ·
T5 REF-DATABASE · T6 DB schema align + migration · T7 DB persistence align · T8 DB query
align · T9–T14 remove mocks & wire every UI surface (per-surface batches) · T15 fix wiring
defects · T16 IPC-CONTRACT.md · T17 CI sweep · T18 stable release + validation evidence ·
T19 OPEN-ITEMS.md + final sweep · T20 handoff worklog.md + final push.

Validation gates 1–12 as listed in the original prompt (seven Phase 0 sheets pushed before
any change; docs-to-reality; mocks removed with evidence; DB aligned; every UI operation
wired; IPC-CONTRACT.md; issues fixed with tests; CI green; release validated; truthful
notes; OPEN-ITEMS.md; worklog.md handoff).
