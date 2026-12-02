# docs/audits/ — historical archive

Point-in-time audit sheets and executed session plan documents. Everything here
is **historical**: each file's content pins the tree of the day it was written
and is not maintained. Living equivalents:

| Archived file | What it was | Living successor |
|---|---|---|
| `AUDIT-DEAD-CODE.md` | Dead/duplicate-code audit (tree `f2df3d5`); removals since applied | this repo tree + `CONTRIBUTING.md` |
| `AUDIT-NAMING.md` | Naming audit; all 21 findings fixed | `CONTRIBUTING.md` naming rules |
| `AUDIT-PRIVILEGE.md` | Privilege audit | `docs/ADR/0002-privilege-model.md` |
| `AUDIT-QUALITY.md` | Quality audit (drove production hardening) | `AGENTS.md` quality gates |
| `AUDIT-WINDOWS-API.md` | Win32 call verification trail | `docs/WINDOWS-API.md` |
| `BUILD-PLAN.md` | Engine-foundation gate plan (executed) | `BUILD.md` |
| `PRODUCTION-PLAN.md` | Production-hardening plan (executed) | `AGENTS.md` + worklog.md Tasks 9–11 |
| `CORE-SUPPORT-PLAN.md` | Core-support session gate (executed) | `worklog/WIRING-PLAN.md` |
| `PORT-MATRIX.md` / `PORT-MATRIX-2.md` | Clean-room port matrices (executed) | `docs/ADR/0003-clean-room-port.md`, `docs/PARITY-DELTAS.md`, `docs/ROADMAP.md` |
| `BENCHMARK-PLAN.md` | Benchmarking session gate (executed) | `docs/BENCHMARKS.md`, `tests/bench/` |
| `CORE-STATE.md` | Engine/IPC/shell state sheet (2026-11-30, tree `49d18b4`) — G1–G22 gap assessment of that day | `worklog/CORE-SURFACE.md` (absorbed the `run_scan` stage machine as §12) |

Archived by the wiring-stable-release session (2026-12-02) from `worklog/` with
`git mv` (history preserved). Session prompts stay in `worklog/` per the
archiving protocol in `AGENTS.md`; research/`REF-*` sheets stay in `worklog/`
because they are active corpus references, not history.
