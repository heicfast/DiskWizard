# Session prompt — Production hardening, senior review & performance (token redacted)

Saved at session open per worklog protocol. The GitHub token was provided in-band
for env/git-config use only; it is redacted here and never committed.

---

Senior systems engineer (25+ years), Rust production code, Windows application
architecture, security and privilege model, storage performance engineering, code
quality ownership.

Take DiskWizard from "functionally working" to "production grade." Perform a
senior-level review of the entire codebase and fix every defect the review
surfaces: naming inconsistencies, code quality issues, dead code, duplicate code,
Windows API misuse, and privilege model. Then rebuild sector scanning for maximum
throughput using proper multithreading — with before/after measurements proving
the improvement — without sacrificing correctness or quality.

One important directive requires critical evaluation, not blind compliance: the
request is to run the entire application as administrator so nothing has
permission problems. A senior developer knows this is the wrong default.
Elevation-when-needed is the industry standard; blanket elevation breaks UAC's
purpose, degrades the standard-user experience, encourages over-privileged code,
and increases attack surface if the app is ever compromised. The correct model is:
elevate precisely when raw disk access is required, run unelevated otherwise, and
structure the code so all operations that do not need elevation work for standard
users. This session will document the senior review of the request, implement the
correct privilege model, and prove it works — with an honest, evidence-based
writeup of why blanket elevation was rejected.

Repos:
- Product: https://github.com/heicfast/DiskWizard
- GitHub token (env/git config only, never committed): [REDACTED]

Read the entire repository end to end with parallel agents before changing
anything. Every claim is a captured measurement or a source citation. No
hallucination. No shortcuts.

## Phase 0 — Parallel audit, then plan

Agents (mandatory, before any change):

- A — Naming and consistency audit → worklog/AUDIT-NAMING.md
- B — Code quality audit → worklog/AUDIT-QUALITY.md
- C — Dead and duplicate code → worklog/AUDIT-DEAD-CODE.md
- D — Windows API audit (CreateFileW share/access flags,
  FILE_FLAG_NO_BUFFERING alignment, IOCTL_* buffer sizes, DuplicateHandle,
  handle leaks, GetLastError capture) → worklog/AUDIT-WINDOWS-API.md
- E — Privilege model audit → worklog/AUDIT-PRIVILEGE.md
- F — Performance baseline on a seeded NTFS image → worklog/PERF-BASELINE.md
- G — Cross-reference consolidation → worklog/PRODUCTION-PLAN.md

Consolidate → push → then fix. Nothing is changed before the plan is committed
and pushed.

## Phase 1 — Naming, quality, dead code

- Naming: one convention per category (crates diskwizard-*, PascalCase types,
  snake_case verb-first functions, SCREAMING_SNAKE_CASE constants, verb-first
  snake_case IPC commands); CONTRIBUTING.md codifies it.
- Quality: every unsafe block documented with invariants; no unwrap() in
  production paths; error types carry context; public APIs documented with
  # Errors / # Panics; magic numbers become named constants; single
  responsibility. No behavior change.
- Dead/duplicate code: every removal evidenced.
- Every commit passes cargo fmt --check, cargo clippy -- -D warnings,
  cargo test, cargo deny check (deny.toml added).

## Phase 2 — Windows API correctness

- Handle management: single owner with Drop; no leak on any path; handle-count
  test across a full scan-and-recover cycle.
- CreateFileW semantics: FILE_SHARE_READ|FILE_SHARE_WRITE on devices;
  GENERIC_READ only on source media; FILE_FLAG_NO_BUFFERING only with verified
  physical-sector alignment, otherwise reopen buffered.
- IOCTL_*: correct buffers and lpBytesReturned; errors mapped with GetLastError
  captured immediately.
- Alignment: unbuffered transfers verified sector-aligned at runtime; fall
  back to buffered when unverified.
- docs/WINDOWS-API.md: every API, contract, error surface, privilege
  requirement.

## Phase 3 — Privilege model (senior review + correct implementation)

The senior review of "run everything as admin" is documented in
docs/ADR/0002-privilege-model.md. The application launches unelevated; standard
users keep browsing/sessions/results/recovery-to-writable-destinations; elevation
is requested only where raw device access is required. Two correct mechanisms:
requireAdministrator manifest (legitimate for a dedicated recovery tool) or an
out-of-process helper with its own manifest. Pick per the IPC architecture;
document trade-offs honestly. No hidden elevation, no ShellExecute runas outside
the designated entry point, no retry loops. Elevation is a boundary, not a
fallback. Validation on both paths.

## Phase 4 — Multithreading and sector scan performance

- Overlapped I/O sliding window with completion-driven refill; CPU-parallel
  parsing bounded to available parallelism; single-writer result stream through
  bounded channels; no lock held across I/O; no Mutex on the hot path.
- Read-size sweep (1/4/8/16/32 MiB) and queue-depth sweep (1..32): pick the
  plateau, document in worklog/PERF-TUNING.md.
- Alignment re-verified after concurrency changes.
- Cancellation within bounded latency; partial results preserved.
- Pooled buffers; bounded memory at multi-million-record scans.
- Before/after for every change, same hardware, same image; revert regressions.
  Final numbers in docs/PERFORMANCE.md.
- CI regression gate on throughput and latency against a committed baseline.

## Rules

- No behavioral change beyond the fixes required; no regression; no
  hallucination; no shortcuts; no cosmetic churn; no fake green; preserve audit
  trail; token in env/git config only; push after every coherent unit; never
  force-push; main green.

## Validation gates (summary)

1. Phase-0 sheets produced; defects resolved or scoped in docs/OPEN-ITEMS.md.
2. Naming codified; deviations fixed; no lints disabled.
3. clippy -D warnings, fmt --check, deny check green; unsafe documented;
   unwrap() gone from production paths.
4. Dead code removed with evidence; cargo tree clean.
5. Windows API audit complete; docs/WINDOWS-API.md published; no handle leaks.
6. Privilege model per ADR; validation proves both paths.
7. Multithreading implemented; PERF-TUNING.md before/after.
8. All metrics meet or beat baseline; none regressed.
9. CI regression gate enforces the baseline.
10. Full Windows CI green for the right reason.
11. E2E on Windows 10 and 11: seeded image, scan, stream, recover, hashes match.
12. Docs updated: architecture, windows-api, performance, privilege,
    contributing.
