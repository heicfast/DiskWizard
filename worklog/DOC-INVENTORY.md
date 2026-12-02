# DOC-INVENTORY — every document in the repo, claims vs code

Agent F, Phase-0 read-only survey. Repo state observed 2026-12-02 at HEAD `d3e9457`
(pre-session `60d0424` + the session-start commit). Uncommitted Phase-0 sheets already in
the tree: `worklog/PRODUCT-STATE.md` (modified), `CORE-SURFACE.md`, `MOCK-INVENTORY.md`,
`UI-EXPECTATIONS.md` (new). Method: every doc's header/conclusion read; load-bearing claims
spot-checked against code (`grep`/`ls`/`find`/`git log`); docs merely enumerated are marked
INVENTORIED, docs whose claims were opened against code are marked VERIFIED. Canonical
absences verified with `find . -name "*.md"` (full list captured in this session).

---

## 1. Root-level docs

| Doc | Exists | Status | What it claims vs what code shows |
|---|---|---|---|
| README.md | yes (2,025 B) | **STALE** | VERIFIED against code. README.md:14 claims "SQLite session persistence (WAL, checkpoints)" — the core-side SQLite `SessionStore` was deleted as dead code (docs/ROADMAP.md:33-35 says so explicitly); no `rusqlite` in Cargo.lock (grep verified empty), no `crates/diskwizard-core/src/session/` dir (verified by ls), sessions are `.rsf` JSON files in the bridge (`crates/diskwizard-ipc/src/state.rs:454,468,499,558`). README.md:19 "SMART is now REAL" — VERIFIED: `crates/diskwizard-core/src/smart/{mod.rs,nvme_log.rs,win.rs}` + `device/raw.rs` carry the IOCTL/WMI code; evidence in worklog/VALIDATION/SMART/. Build/workspace claims match Cargo.toml members. One stale sentence is the only defect. |
| ARCHITECTURE.md | **MISSING** | — | absent (verified by find). Equivalent content: docs/ADR/0001-engine-foundation.md, the one-paragraph architecture in AGENTS.md:10-18, worklog/CORE-STATE.md / CORE-SURFACE.md, ui/docs/ARCHITECTURE.md (UI-side). |
| BUILD.md | **MISSING** | — | absent (verified by find). Equivalent: README.md "Build" section, worklog/BUILD-PLAN.md (§6 documents the default-members/CI split), Cargo.toml:1-14 comments. |
| TESTING.md | **MISSING** | — | absent (verified by find). Equivalent: AGENTS.md "Verification" section, ui/docs/TESTING.md (UI-side only), tests/bench/README.md, worklog/BASELINE.md. |
| RELEASE.md | **MISSING** | — | absent (verified by find). Equivalent: .github/workflows/release.yml (10 workflows exist, verified by ls), the T15 release chain in worklog.md (run 46857674647, v0.1.0-dev.1 published). |
| SECURITY.md | **MISSING** | — | absent (verified by find). Nearest equivalents: docs/ADR/0002-privilege-model.md (UAC/least-privilege), deny.toml (license/advisory gates), self-signed signing honesty in worklog.md T15. No dedicated threat-model/signing/disclosure doc exists anywhere. |
| SCOPE.md | **MISSING** | — | absent (verified by find). Equivalent: docs/ROADMAP.md ("precise deferred scopes", 201 lines) + README.md "Scope discipline" sentence. |
| CONTRIBUTING.md | yes (6,505 B) | CURRENT | VERIFIED spot-checks: quality-gates commands match scripts/ and workflows; "one shell src-tauri" matches code (ui/src-tauri absent — verified by ls); naming rules match the AUDIT-NAMING.md lineage it cites; docs/WINDOWS-API.md row-rule cross-reference exists. |
| AGENTS.md | yes (3,711 B) | CURRENT | VERIFIED: layering paragraph matches the tree (ui/, src-tauri/, crates/diskwizard-{core,ipc,testkit} — verified by ls); "old ui/src-tauri shell was removed" matches reality (dir absent); cited files (worklog/PRODUCTION-PLAN.md, docs/ROADMAP.md, worklog/AUDIT-DEAD-CODE.md) all exist. |
| Cargo.toml | yes | CURRENT (one gap) | VERIFIED: members/default-members/exclude match the crates tree; **no `description` field exists** (workspace.package has only version/edition/license) — a `cargo metadata` description will be empty; minor, note for the stable release. |
| rust-toolchain.toml | yes | CURRENT | VERIFIED: channel pinned `1.100.1` with an in-session verification comment (2026-11-30); consistent with the workspace. |

## 2. docs/ tree (all 9 files inventoried; key claims verified)

| File | Lines | Status | Notes |
|---|---|---|---|
| docs/ADR/0001-engine-foundation.md | 47 | CURRENT | Decision record, retro-written; layering matches the code tree (VERIFIED by ls of crates/ui/src-tauri). |
| docs/ADR/0002-privilege-model.md | 170 | CURRENT | requireAdministrator manifest exists (`src-tauri/windows-app-manifest.xml`, verified by ls); rejects blanket elevation; self-consistent. |
| docs/ADR/0003-clean-room-port.md | 107 | CURRENT | Clean-room rules; corpus licensing state; consistent with deny.toml and worklog/PORT-MATRIX.md. |
| docs/BENCHMARKS.md | 7 | placeholder (intentional) | States numbers come only from real runs; `tests/bench/results/` does not exist yet (verified by ls) — so the placeholder is truthful, not stale. |
| docs/LICENSING-ARCHITECTURE.md | 103 | **STALE/mock** | Self-declared: "Everything below is **mocked** in this session" (line ~5). No license/activation/posture code exists in crates/ or src-tauri (grep for license/activation/posture in Rust sources: no hits). It documents a DiskGenie-borrowed paywall posture that the current product does not implement — either mark MOCK-ONLY prominently or treat as design-intent for a future session. |
| docs/PARITY-DELTAS.md | 622 | CURRENT | DIVERGENCE/PRESERVE ledger vs the reference corpus (be0cfe9); entry D1's torn-record behavior cross-checks with the engine's USA-fixup path (INVENTORIED header/conclusion; per-entry code spot-checks not re-run this pass). |
| docs/ROADMAP.md | 201 | CURRENT | VERIFIED against code: explicitly notes the core-side SQLite SessionStore removal ("the shipped session format is the bridge's `.rsf` JSON files", matching state.rs:454-558); implemented-features list matches core src layout (classify/device/ntfs/recover/scan/signatures/smart all present — verified by ls). Dated 2026-11-30; SMART landing (12-02) is acknowledged in README but the roadmap's "not implemented" set should get one refresh pass after this session. |
| docs/WINDOWS-API.md | 91 | CURRENT | Every-Win32-call registry; crate pin `windows 0.62.2` consistent with the device layer (raw.rs holds the IOCTL calls — verified by grep). Per CONTRIBUTING.md rule it must grow with every new API — process risk, not staleness. |

Canonical names the session expects — existence check (all verified by `find`):
- `docs/CAPABILITY-MATRIX.md` — **ABSENT**. Closest equivalent: worklog/PRODUCT-STATE.md (coverage percentages per subsystem, rewritten 2026-12-02) and ui/docs/IMPLEMENTATION-STATUS.md (UI-side).
- `docs/IPC-CONTRACT.md` — **ABSENT**. Closest equivalent: `ui/src/connector/contract.ts` (the actual source of truth), ui/docs/CONNECTOR-CONTRACT.md, `crates/diskwizard-ipc/src/dto.rs`, round-trip tests in `crates/diskwizard-ipc/tests/bridge.rs` (verified present by ls).
- `docs/OPEN-ITEMS.md` — **ABSENT**. The current session prompt (worklog/session-wiring-stable-release-prompt.md, echoed in worklog.md's session-start entry) explicitly commits to creating it for surfaces that cannot be validated from this Linux sandbox.
- `docs/audits/` — **ABSENT**. Equivalent content lives in worklog/AUDIT-{DEAD-CODE,NAMING,PRIVILEGE,QUALITY,WINDOWS-API}.md (5 files).

## 3. worklog/ — 72 top-level .md files (the session brief said 69: the delta is exactly the three new Phase-0 sheets CORE-SURFACE.md, MOCK-INVENTORY.md, UI-EXPECTATIONS.md, uncommitted) + VALIDATION/ (20 files). One line each; verdicts from header+conclusion reads plus the spot-checks above.

Key state sheets (deep-checked):
- `PRODUCT-STATE.md` — full product state sheet, just rewritten by agent A — **CURRENT** (cites file:line against the 2026-12-02 tree).
- `CORE-STATE.md` — engine/IPC/shell state documented 2026-11-30 at `49d18b4+845139c` — **STALE**: it predates the SMART subsystem landing (crates/diskwizard-core/src/smart/ now exists) and the session-format change; superseded by CORE-SURFACE.md but still the only doc of the IPC four-stage scan machine — merge its live content into CORE-SURFACE then mark historical.
- `CORE-SURFACE.md` — agent C's fresh public-API surface sheet (2026-12-02, uncommitted) — **CURRENT**; its gap list (thumbnail→None, raw-tree empty, serial `""`) is the Phase-4 wiring input.
- `DB-SURVEY.md` — **STALE (worst offender)**: Part 1 (DB-SURVEY.md §1.1) describes `crates/diskwizard-core/src/session/mod.rs` rusqlite SessionStore with WAL pragmas — that module is **gone** (dir absent, no rusqlite in Cargo.lock); its Part 2+ (redb/sled/sled-alpha survey with fetched sources) is still valid research.
- `UI-SURFACE.md` — **STALE** in one verified spot: its conclusion says "The repo still contains a second, thin dev shell at `ui/src-tauri/`" — that directory no longer exists (verified by ls); body line numbers also pin `49d18b4..845139c`. Otherwise the page/element inventory remains the UI demand list.
- `MOCK-INVENTORY.md` — every mock/simulated value, agent B, new — **CURRENT** (uncommitted).
- `UI-EXPECTATIONS.md` — Phase-4 wiring contract from the UI side, new — **CURRENT** (uncommitted).
- `SMART-MATRIX.md` — OS×transport availability, 2026-12-02, runner evidence committed — **CURRENT**.
- `SMART-REMAINING.md` — SMART integration map at `7228d75`, 2026-12-02 — **CURRENT** (its UNRESOLVED/R-items feed the future docs/OPEN-ITEMS.md).
- `SMART-PLAN.md` — the SMART subsystem gate doc; README:19 cites it — **CURRENT**.
- `STREAMING-MODEL.md` — streaming/progress model, agent C, 2026-11-30 — **CURRENT** (its current-state hops cite state.rs paths that still exist; Tauri `tauri::ipc::Channel` transport confirmed by AGENTS.md:35-36 and CONTRIBUTING.md item 8).
- `FILTER-MODEL.md` — every UI filter vs bridge reality, 2026-11-30 — **CURRENT with drift risk** (filter DTOs in dto.rs/contract.ts unchanged since; line numbers may drift after Phase 4).
- `AUDIT-DEAD-CODE.md` — dead/duplicate-code audit at HEAD `f2df3d5` — HISTORICAL-SAFE-TO-ARCHIVE (self-pinned tree; its removals are already applied — e.g. ui/src-tauri is gone).

Plans and gates:
- `BUILD-PLAN.md` (150L) — engine-foundation gate doc, executed — HISTORICAL-SAFE-TO-ARCHIVE (still cited by README/Cargo.toml comments for the CI split — keep the citations alive if archived).
- `PRODUCTION-PLAN.md` (103L) — production-hardening plan, executed (T15 shipped) — HISTORICAL-SAFE-TO-ARCHIVE.
- `CORE-SUPPORT-PLAN.md` (55L) — core-support session gate, executed — HISTORICAL-SAFE-TO-ARCHIVE.
- `PORT-MATRIX.md` (311L) + `PORT-MATRIX-2.md` (55L) — clean-room port plan + extension, executed (ADR-0003 companion) — HISTORICAL-SAFE-TO-ARCHIVE.
- `BENCHMARK-PLAN.md` (94L) — benchmarking session gate, executed (bench-* workflows exist) — HISTORICAL-SAFE-TO-ARCHIVE.
- `COMPARISON.md` (10L) — placeholder "to be filled ONLY from a real run" — STALE-by-intent; fold into docs/BENCHMARKS.md or delete.

Research sheets (corpus be0cfe9, read-only; no code claims to go stale — KEEP as reference):
- `DEEPSCAN-SEMANTICS.md` (539L) — what the corpus documents about DEEP/COMBINE scan.
- `RECYCLE-SEMANTICS.md` (522L) — reference recycle-bin behavior.
- `PRODUCT-BEHAVIOR.md` (313L) — reference product-behavior inventory for parity diffing.
- `PRODUCT-HEALTH-SURFACE.md` (316L) — disk-health/SMART surface inventory.
- `PRODUCT-SURFACE.md` (283L) — test-relevant product surface.
- `T17-SEMANTICS.md` (270L) — raw_signs.json signature-engine semantics (code-pinned).
- `PLATFORM-DOCS.md` (281L) — verified platform reference sheet.
- `REFERENCE-TOOLS.md` (619L) — TestDisk/Sleuth Kit/ntfs-recover etc. survey.
- `RUST-CRATES.md` (251L) — Rust crate ecosystem survey (agent E).
- `SCENARIOS.md` (770L) — benchmark scenario matrix.
- `METRICS.md` (585L) — measurement methodology (cited by docs/BENCHMARKS.md).
- `CI-ENVIRONMENT.md` (503L) — what windows-latest runners can/cannot do.
- `BASELINE.md` (716L) — bench baseline versioning/regression-gate strategy (tree `b27fb7e`).
- `PERF-BASELINE.md` (399L) — measured scan baseline (tree `f2df3d5`; numbers pinned to that tree).
- `TREE-REFERENCE.md` (638L) — NTFS directory-tree reconstruction study.
- REF-* (22 files, all corpus/Microsoft-doc research): REF-ATA-SMART, REF-BITLOCKER, REF-DEEP-SCAN, REF-EXFAT, REF-FAT, REF-FORENSIC, REF-GRADING, REF-INVENTORY, REF-LOADERS, REF-NTFS-DEEP (1,104L), REF-NTFS-MISC, REF-NTFS, REF-NTFSLIB, REF-NVME-LOG, REF-PARAMETERS, REF-PARTITION-EXT, REF-RECYCLE, REF-RUST-CRATES, REF-SCAN, REF-SIGNATURES, REF-USN-JOURNAL, REF-USN, REF-UX-STREAMING, REF-VOLUME-CHECK, REF-WMI-COUNTERS — all KEEP (research, corpus-pinned, timeless).

Session prompts (archived redacted, per AGENTS.md protocol — KEEP, historical by design):
`session-benchmarking-prompt.md`, `session-clean-room-port-prompt.md`, `session-diswizard-foundation-prompt.md`, `session-dw-core-support-prompt.md`, `session-production-hardening-prompt.md`, `session-reference-alignment-prompt.md`, `session-smart-implementation-prompt.md`, `session-wiring-stable-release-prompt.md` (the current session — ACTIVE).

Remaining audits (point-in-time, self-pinned — HISTORICAL-SAFE-TO-ARCHIVE): `AUDIT-NAMING.md` (144L, 21 findings, all fixed per CONTRIBUTING.md), `AUDIT-PRIVILEGE.md` (469L), `AUDIT-QUALITY.md` (557L), `AUDIT-WINDOWS-API.md` (266L — per-call verification trail behind docs/WINDOWS-API.md).

## 4. worklog/VALIDATION/ — evidence inventory (20 files, verified by find)

- `SMART/` — README.md (evidence index), T16-TEST-MACHINE-RUNBOOK.md (the outstanding real-machine validation), `runner-2c55ae4/` with EVIDENCE-SUMMARY.md + ground-truth-{counters,disks,physicaldisks}.txt + smartctl-pd0..pd8.txt — the committed Azure-runner SMART evidence backing README:19 and SMART-MATRIX.md.
- `lznt1/README.md` (56L) — LZNT1 decompression port validation.
- `p0/README.md` (23L) — P0 port validation.
- `partitions-ext/README.md` (67L) — EBR chain walk + GPT hardening validation.
- `signatures/README.md` (136L) — T17 signature-registry validation.
- `volume-check/README.md` (54L) — NTFS volume validation.
All CURRENT as evidence records (they document runs that happened; nothing to go stale). What does NOT exist yet: real-hardware (NVMe/SATA/USB/SD) SMART evidence — that is the user's T16 part per the runbook.

## 5. Session histories

- `worklog.md` (root, 118,527 B) — multi-agent log, append-only. **CURRENT**: last entry is "Session wiring-stable-release (2026-12-02) — start", exactly the 19 lines commit `d3e9457` added (verified with `git show --stat d3e9457`: worklog.md +19, session prompt +108). Prior entry closes the SMART session with the shipped v0.1.0-dev.1 release chain.
- `ui/worklog.md` (ui repo history, last "Session 6 — 2026-10-24" at ui/worklog.md:899) — predates the merge into DiskWizard; historical log of the standalone UI repo (D1–D8 mock-era fixes). HISTORICAL-SAFE-TO-ARCHIVE; do not append product-session entries there (the root worklog.md is the live one per AGENTS.md).
- `ui/worklog/` — 4 session prompts (session-4-audit, session-audit, session-experience, session-ui-mock) — historical prompts, KEEP.
- Git note: pre-session HEAD was `60d0424`; the only new commit is `d3e9457` (session start); the three new worklog sheets are untracked and PRODUCT-STATE.md is modified (git status verified).

## 6. ui/docs/ + ui/README.md

- `ui/README.md` (89L, "Recovery Wizard UI") — UI-side readme; pnpm/Node 24 flow matches ui/package.json scripts (INVENTORIED; consistent with root README's UI section).
- `ui/docs/` — 20 + 6 adr files. Generation note (verified by ls): there are **case-duplicate pairs** — `VISUAL-SPEC.md` (123L) vs `visual-spec.md` (102L), `SCREENSHOT-MANIFEST.md` (122L) vs `screen-manifest.md` (107L), plus standalone lowercase `component-inventory.md` — i.e. a Session-4 uppercase set and an older lowercase set coexist; on case-insensitive filesystems (Windows!) these collide. One set should be merged/deleted.
- Per-file (one line each): ACCEPTANCE.md (Session-4 verdict grid), ARCHITECTURE.md (UI arch — CURRENT), AUDIT-REPORT.md (full-repo+corpus audit), CONNECTOR-CONTRACT.md (UI contract doc; real source of truth is ui/src/connector/contract.ts), DESIGN-SYSTEM.md, EXPERIENCE-SPEC.md (reference experience layer), IMPLEMENTATION-STATUS.md (experience-layer tracker — drift risk after Phase 4 wiring), INTERIM-ASSETS.md, MOTION-SPEC.md, ROADMAP.md (UI roadmap — pre-merge era, drift risk), SCREENSHOT-MANIFEST.md, TESTING.md (UI testing), UI-MAP.md (224L pages map), VISUAL-ACCEPTANCE.md, VISUAL-SPEC.md, plus adr/001 router, 002 react-compiler, 003 preview-rendering-boundary, 004 procedural-mock-index, 005 dependency-resolution, 007 theme-token-adoption, 008 lost-data-flow (no 006 — not missing anything canonical, numbering simply skips). All are mock-era/Session-4-era docs: accurate for the UI repo lineage, but their connector claims describe the mock-connector world; after Phase 4 wiring they need a refresh pass. Verdict: CURRENT-as-UI-history, refresh needed post-wiring; the three lowercase duplicates: DELETE after merging content.

## 7. Canonical doc set the stable release REQUIRES

| Required doc | Present? | Where the equivalent lives today |
|---|---|---|
| README | **PRESENT** (stale line 14: SQLite claim) | — |
| ARCHITECTURE | **MISSING** | docs/ADR/0001 + AGENTS.md paragraph + worklog/CORE-SURFACE.md |
| BUILD | **MISSING** | README "Build" + worklog/BUILD-PLAN.md §6 + Cargo.toml comments |
| TESTING | **MISSING** | AGENTS.md "Verification" + ui/docs/TESTING.md + tests/bench/README.md |
| RELEASE | **MISSING** | .github/workflows/release.yml + worklog.md T15 entries |
| SECURITY | **MISSING** | docs/ADR/0002 (privilege) + deny.toml; no threat-model/signing doc exists |
| SCOPE | **MISSING** | docs/ROADMAP.md (201 lines of precise deferred scopes) |
| docs/CAPABILITY-MATRIX.md | **MISSING** | worklog/PRODUCT-STATE.md + ui/docs/IMPLEMENTATION-STATUS.md |
| docs/IPC-CONTRACT.md | **MISSING** | ui/src/connector/contract.ts + ui/docs/CONNECTOR-CONTRACT.md + ipc dto.rs + bridge.rs |
| docs/OPEN-ITEMS.md | **MISSING** | planned by this session (session prompt); raw material in SMART-REMAINING.md UNRESOLVED items |
| docs/audits/ | **MISSING** | worklog/AUDIT-*.md (5 files) |

7 of 11 canonical docs are missing; the content for 6 of them exists in scattered equivalent locations (only SECURITY has no real equivalent beyond the privilege ADR).

## 8. Summary table (action per doc)

| Doc | Status | Action |
|---|---|---|
| README.md | STALE (SQLite sentence) | UPDATE |
| AGENTS.md, CONTRIBUTING.md, rust-toolchain.toml, Cargo.toml | CURRENT | KEEP (add Cargo description field) |
| docs/ADR/0001-0003, WINDOWS-API.md, PARITY-DELTAS.md, ROADMAP.md | CURRENT | KEEP (ROADMAP gets one refresh after this session) |
| docs/BENCHMARKS.md | truthful placeholder | KEEP until a real bench-full run |
| docs/LICENSING-ARCHITECTURE.md | STALE (describes mocked paywall, no code exists) | MARK-HISTORICAL (or prominently re-label MOCK-ONLY) |
| worklog/PRODUCT-STATE, CORE-SURFACE, MOCK-INVENTORY, UI-EXPECTATIONS, SMART-MATRIX, SMART-REMAINING, SMART-PLAN, STREAMING-MODEL, FILTER-MODEL | CURRENT | KEEP |
| worklog/CORE-STATE.md | STALE (pre-SMART, pre-rsf tree) | UPDATE (merge into CORE-SURFACE) then MARK-HISTORICAL |
| worklog/DB-SURVEY.md | STALE (Part 1 describes deleted SessionStore) | UPDATE (drop Part 1; Part 2 crate survey still valid) |
| worklog/UI-SURFACE.md | STALE (ui/src-tauri claim; old line numbers) | UPDATE (remove dead-shell claim, refresh pins) |
| worklog/COMPARISON.md | placeholder | DELETE (fold into docs/BENCHMARKS.md) |
| worklog REF-*/semantics/research sheets (~40 files) | research, corpus-pinned | KEEP |
| worklog AUDIT-* (5), executed plans/gates (BUILD/PRODUCTION/CORE-SUPPORT/PORT*/BENCHMARK-PLAN), session prompts (8) | point-in-time records | MARK-HISTORICAL+ARCHIVE (prompts: KEEP per protocol) |
| worklog/VALIDATION/** (20 files) | evidence records | KEEP |
| worklog.md (root) | CURRENT | KEEP (append-only) |
| ui/worklog.md + ui/worklog/ prompts | pre-merge history | MARK-HISTORICAL+ARCHIVE |
| ui/README.md + ui/docs/* uppercase set | UI-history accurate, refresh post-wiring | KEEP (refresh after Phase 4) |
| ui/docs/{visual-spec.md, screen-manifest.md, component-inventory.md} lowercase set | duplicate-generation | DELETE (merge into uppercase twins first) |
| ARCHITECTURE/BUILD/TESTING/RELEASE/SECURITY/SCOPE, docs/CAPABILITY-MATRIX, docs/IPC-CONTRACT, docs/OPEN-ITEMS, docs/audits/ | MISSING | CREATE-MISSING (7 docs; OPEN-ITEMS is already committed to in the session prompt) |

Counts by action: KEEP ~75 (incl. ~40 research sheets, 20 VALIDATION files, ADRs, prompts, current state sheets) · UPDATE 5 (README, CORE-STATE, DB-SURVEY, UI-SURFACE, ROADMAP-refresh) · MARK-HISTORICAL/ARCHIVE ~17 (audits, executed plans, ui history, LICENSING-ARCHITECTURE) · DELETE 4 (COMPARISON.md + 3 lowercase ui/docs duplicates) · CREATE-MISSING 10 files/dirs (6 root docs + CAPABILITY-MATRIX + IPC-CONTRACT + OPEN-ITEMS + audits/).
