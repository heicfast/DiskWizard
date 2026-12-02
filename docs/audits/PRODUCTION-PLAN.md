> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/PRODUCTION-PLAN.md`.
> Production-hardening gate plan — EXECUTED (T15 shipped, worklog.md Tasks 9-11).
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# DiskWizard — Production-Hardening Plan (Phase 0 consolidation, agent G)

Consolidated by the main agent from the six Phase-0 sheets, cross-referenced against the
current tree and live CI state. This is the gate document: nothing in product code changes
before this plan is committed and pushed (session rule), and every execution phase below
pushes with its own evidence.

- **Audited base:** f2df3d5 (49d18b4 + T1). Post-audit remote delta (845139c/6bce36c,
  `query_file_fallback`/GetFileSizeEx) is covered in AUDIT-WINDOWS-API.md's addendum.
- **Plan base:** b005eec + this session's T1 (rebased). Parallel sessions (Tasks 6–8:
  benchmarking, core-support, device-E2E/bridge) own worklog/CORE-SUPPORT-PLAN.md etc.;
  their scopes are adopted as parallel tracks and are NOT overwritten here.
- **Date:** 2026-12-01.

## 0. Current CI state at plan time (verified via API — the plan's first input)

Main is **red**; root causes all fall inside this session's audit scope:

| # | Workflow | Root cause | Evidence | Owner here |
|---|---|---|---|---|
| R1 | ci (windows job) | Windows-only clippy `needless_borrow` at `ipc/state.rs:93` (`kind_of(&d.kind)`) — cfg(windows) code is invisible to Linux clippy; `scripts/dev/check-windows.sh` covers only the device sources | run 46513579909, `windows/5_Run cargo clippy` log | Workstream 2 |
| R2 | e2e (compile) | `E0425 diskwizard_ipc::dry_run_repair` not re-exported at the crate root (`lib.rs` `pub use state::{…}` misses it); src-tauri is not a default workspace member, so Linux CI never compiles `commands.rs`; plus an unused `IpcError` import warning | run 46513580051, `windows-e2e/6_Test full workspace` log | Workstream 0 |
| R3 | e2e (UI tests) | 2 `reference-surfaces.test.tsx` failures (`/disk health/`, `/lost partition rescue/` headings not found) — reproduce locally before touching anything | run 46513580051, `5_Build UI…` log | Workstream 0 |
| R4 | device-e2e (selfcheck) | `recover: 9 ok, 2 failed` — **D1**: `RawDevice::read_at` scratch-loop bookkeeping is broken for transfers > 1 MiB (debug: u64-underflow panic at the `remaining` subtraction; release with tail: bogus `aligned copy overrun`; exact multiple: silent zero-fill of the tail — violates the Device trait's "never zero-fill silently" contract). This is the analysis Task 8's addendum requested; the 2 failing expectations are the two >1 MiB seed files | runs 46513579975, 46510788807; AUDIT-WINDOWS-API.md §D1 | Workstream 0/2 |

Also verified (post-plan correction): the reported `branches: ain]` workflow triggers were a **display artifact** — the actual committed bytes are `branches: [main]` in all four workflows (verified with `od -c` on working tree and every committed blob; AUDIT-DEAD-CODE.md E10 records the refutation). No trigger fix needed.

## 1. Defect register (consolidated; IDs reference the sheets)

### Correctness / safety (BLOCKERS first)

1. **D1 raw read >1 MiB broken** (AUDIT-WINDOWS-API D1; CI R4) — rewrite `read_at` bookkeeping with per-iteration absolute positions; add a Linux-visible regression test for spans > 1 MiB and unaligned head/tail; device-e2e selfcheck green is the acceptance gate.
2. **N-01 recover-selection wire mismatch** (AUDIT-NAMING N-01): `RecoverySelection::Nodes` expects `node_ids` while the TS contract sends `nodeIds` — every recover-selected-files call over the real bridge fails deserialization today. One serde-attribute fix, zero TS changes; covered by a bridge test with the wire shape the TS adapter actually sends.
3. **Q-4Kn fixup sector hardcoded** (AUDIT-QUALITY 4.x): `mft.rs:79` `apply_fixup(buf, 512)` — 4 KiB-sector volumes fail `$MFT` bootstrap. Pass `boot.bytes_per_sector`.
4. **Error fidelity chain** (AUDIT-QUALITY B-1/B-2/B-3, AUDIT-NAMING N-05): `scan_failed` discards the failure message (`state.rs:899` `let _ = message;`); `From<core::Error> for IpcError` maps 7 of 8 engine variants to code `"unknown"`; `AppError` drops `reason_key` on the wire; failed recovery items drop their reason. Fix the full chain engine→ipc→shell→TS so codes are machine-stable and reasons reach the UI.
5. **D2/D3 geometry + enumeration error swallowing** (AUDIT-WINDOWS-API D2/D3, AUDIT-PRIVILEGE): IOCTL failures degrade to the misleading "0-byte sector size" parse error; all 32 device probes failing with `ERROR_ACCESS_DENIED` log at DEBUG and surface as an empty list. Fix together with the privilege boundary (Workstream 3).
6. **CI red** (R1–R4 above) — fixed first; nothing else lands on a red main.
7. **Q-unsafe state.rs** (AUDIT-QUALITY class 1): 3 undocumented `unsafe` FFI blocks (`GetDiskFreeSpaceExW` ×2, `GetLogicalDrives`) + `GetLogicalDrives()==0` unchecked (AUDIT-WINDOWS-API D4).
8. **Q-concurrency**: `broadcast_progress` sends on Tauri Channels while holding the sinks lock (AUDIT-QUALITY class 10) — a wedged subscriber stalls scan control; 18× `.expect("job lock")` on the scan thread (poison strands a job "running" forever); 3 lock-poison policies in one crate.

### Privilege model (Phase 3 — the ADR)

9. **No elevation anywhere + silent empty list for standard users** (AUDIT-PRIVILEGE §1–§3): 7 of 37 commands genuinely need admin (device enumeration/scan/preview/read-side recovery/dry-run-repair — all funnel into `CreateFileW(GENERIC_READ)` on `\\.\PhysicalDriveN`, which Microsoft's CreateFileW doc gates behind administrative privileges); the other 30 are standard-user-suitable. Today a standard user sees "No drives found" with zero indication elevation is the issue; the UI's own `device-permission`/`permission-denied` codes are dead (never produced). Decision D-P below; implementation in Workstream 3 with `docs/ADR/0002-privilege-model.md` as the honest writeup.

### Naming / consistency (Phase 1)

10. N-02 `BadSectorRange` snake_case DTO fields (latent — array always empty today).
11. N-05 error-code taxonomy (shared with 4 above); N-06/07 mixed-casing structs (`PartitionEntry` `start_lba`+`offsetBytes` in one JSON object; dw-e2e hand-camelCased keys mixed with snake_case structs).
12. N-04 product identity: user-facing strings say **"EaseUS Data Recovery Wizard Free"** (a third party's trademark — legal defect, fix now) and a second "Recovery Wizard" identity lives in ui/ packaging; full consolidation needs the parallel sessions' UI work (decision D-I).
13. N-09 trait `Device` vs DTO `Device` name collision (`BlockReader` rename, ~34 refs) — decide (D-N9); N-10 `IpcError` stringly-typed codes → one enum (shared with 4).
14. TS-side deviations (2 file names), stale "35-op" doc claims (actual 36), dead `get_thumbnail` command (registered, never invoked — decide: keep as honest-null or drop).
15. `CONTRIBUTING.md` codifies the single convention (13 rules in AUDIT-NAMING §Proposed) — closes the drift that produced 21 naming findings.

### Quality (Phase 1)

16. AUDIT-QUALITY: 25 magic-number findings → named constants with source comments; 12 long functions → single-responsibility splits (no behavior change); 178 pub items undocumented (DTO convention decision recorded); stale `dry_run_repair` doc (claims a check that doesn't exist); `FileNode.resident: (usize,u32)` tuple → documented type or named fields (wire-compatible).
17. AUDIT-QUALITY class 3: `AlignedBuf::new` assert path panics with an open handle in `RawDevice::open` (R8) — validate geometry before allocation.

### Dead / duplicate code (Phase 1)

18. AUDIT-DEAD-CODE plan: 13 mechanical removals (unused MFT constants, `sequence_of`/`make_reference`, `name_is`, `CORRUPT_MAGIC`, unused `ATTR_*` constants, dead `b.checked_add(0)` branch, `read_u32_le`/`read_u64_le` pass-throughs, orphan root `vite.config.ts`/`tsconfig.json`/`tsconfig.node.json`/`vitest.config.ts`, `ui/src/connector/tauri/not-implemented.ts`, stale AGENTS.md references; E10's trigger finding was a display artifact — refuted, no fix).
19. Decisions: **D-S** core `SessionStore` (SQLite) is dead in product (ipc ships `.rsf` JSON sessions) — remove from core, dropping `rusqlite`+`uuid` from the engine's supply chain; coordinate with the parallel core-support session (their results-DB chooses SQLite independently, in the ipc layer — no conflict, noted for them). **D-U** `ui/src-tauri` (crate `recovery-wizard-ui`) — 0 reachable product references; remove with evidence and consolidate on the product shell `src-tauri` (fix its `devUrl` 5173→1420 to match the UI's Vite port). **D-T** `classify::sniff`, `parse_attr_list`, `runlist::physical_offset/total_clusters`, `_overlapped_shape_note` — dead-but-documented roadmap API: remove `_overlapped_shape_note`+`OVERLAPPED` import now (replaced by the real overlapped reader in Workstream 4); keep the others as tested roadmap API with a single inventory note (they are the documented deep-scan/$ATTRIBUTE_LIST scope) — revisit at Phase 4 close.
20. Duplications to consolidate: ipc `enumerate_physical` vs `register_image` (~90% identical; 4 copies counting dw-e2e) → one volume-discovery function; double device open per enumeration; `reveal_in_explorer` vs `open_path`; `.dw-probe` destination probe duplicated in ipc+shell; 14× lock-poison mapping despite a `lock()` helper; twin `RecoveryProgressEvent` builders; 5× test temp-dir helper.
21. Unused deps to drop: `diskwizard-core` declared in src-tauri (zero refs); core `Win32_System_Threading`+`Win32_Security`; ipc `Win32_System_Ioctl`+`Win32_Foundation` (verify on the Windows target via check-windows.sh before removal — cfg blindness cuts both ways).

### Windows API (Phase 2 → docs)

22. AUDIT-WINDOWS-API fix list (D1 above; D2/D3; D4 GetLogicalDrives; D5 feature pruning; R6 geometry buffer plausibility; R7 alignment rules for the unbuffered reader; R8 pre-open geometry validation) + the new `GetFileSizeEx` (addendum). Every API, contract, error surface, and privilege requirement lands in `docs/WINDOWS-API.md`.

### Performance (Phase 4)

23. PERF-BASELINE: current scan = 1 read syscall per 1 KiB MFT record (Linux engine ceiling ~745,659 rec/s ≈ 728 MiB/s on a 2-core sandbox, single thread, 1.0 core used; Windows selfcheck through the raw path degenerate at 18 records; real-device phase numbers blocked until R4 is fixed); O(#runs) linear VCN lookup per record; `Mutex` on the hot path both device backends; no overlapped I/O; cancellation latency is excellent (≈2 µs). Rebuild: bulk MFT reader (record-aligned chunks, pooled aligned buffers, bounded channel, in-chunk parallel parse, ordered single-writer emission, `ScanControl` respected), read-size sweep 1/4/8/16/32 MiB, queue-depth sweep, FILE_FLAG_NO_BUFFERING with physical-sector alignment (buffer addresses too) — measured before/after on the same image + sandbox, Windows numbers via device-e2e runs; regression gate in CI with a committed baseline + tolerance for runner variance; memory bounded on a large seeded image (the testkit bitmap cap that blocks >16 MiB volumes is fixed first — D-K below).
24. **D-K testkit bitmap cap**: `testkit::build` caps volumes at 16 MiB (8-cluster `$Bitmap`); fix sizes the bitmap to the volume (needed for the Phase-4 stress image; behavior-additive).

## 2. Decisions (made here, argued in the ADR/sheets)

- **D-P privilege model (Phase 3, ADR 0002):** requireAdministrator manifest on the product app (`src-tauri`), elevation enforced exactly once at launch via the standard Windows flow — NOT a helper process, NOT blanket elevation as a philosophy. Rationale: the product's first screen IS raw device enumeration (7 of 37 commands need admin, and they include the app's entry point and core purpose); "elevate precisely when raw disk access is required" therefore degenerates to "elevate at launch" for every real session; the helper-process model would add a second binary + second IPC surface + an elevated broker right after the connector bridge just landed — premature machinery whose own attack surface needs careful control. Recorded honestly in the ADR: the trade-off is that the whole app (webview included) runs elevated; the evolution trigger (split into a helper when non-elevated surfaces dominate the UX, e.g. browsing saved sessions without scanning) is documented with the parallel core-support track in mind. Regardless of manifest: the device layer surfaces `ERROR_ACCESS_DENIED` as a typed, actionable state (revive the dead `device-permission`/`permission-denied` codes), so any unelevated execution mode fails loudly and honestly at the boundary — no silent empty lists, no retry loops, no scattered privilege checks. Standard-user operations (sessions, results, recovery destination choice, mount points, free space) run unelevated by construction — they never open a device.
- **D-S:** remove dead `SessionStore` from core (evidence: zero product callers; `.rsf` JSON sessions shipped).
- **D-U:** remove `ui/src-tauri`; `src-tauri` is the only shell (devUrl fixed to 1420).
- **D-I:** fix the third-party trademark strings NOW (defect); full product-identity consolidation ("DiskWizard" vs "Recovery Wizard") is recorded for the parallel UI track.
- **D-N9:** rename the core `Device` trait to `BlockReader` in this session (small blast radius, 34 refs, removes the DTO collision) — mechanical, test-covered.
- **D-T:** see 19.
- **D-K:** see 24.

## 3. Workstreams (execution order, each with gates)

- **W0 — main green again (first push):** R2 (re-export `dry_run_repair`, drop unused import), R1 (state.rs:93), R3 (reproduce the 2 UI test failures locally; fix root cause, not the assertions), R4 (D1 rewrite + regression test; device-e2e selfcheck green is the proof). Gates: ci/e2e/device-e2e all green on the pushed commit.
- **W1 — naming, quality, dead code (Phase 1):** CONTRIBUTING.md convention; N-01/N-02/N-05–N-10 fixes; error-taxonomy enum; quality classes 1–10; dead-code plan (13 removals + D-S/D-U + dependency pruning verified by `cargo tree`); `deny.toml` (licenses + advisories) wired into CI. Gates: `cargo fmt --check`, `cargo clippy -- -D warnings` (Linux + Windows target + `check-windows.sh` extended to the ipc crate), `cargo test`, `cargo deny check`, `pnpm typecheck/test/build`, UI 145+ tests.
- **W2 — Windows API correctness (Phase 2):** D2/D3/D4/D5, R6/R8, geometry/`GetFileSizeEx` consolidation; `docs/WINDOWS-API.md` (every API, contract, error surface, privilege requirement, verified-against URL); handle-leak test across a full scan+recover cycle; `check-windows.sh` covers the ipc crate too (kills the R1 class permanently).
- **W3 — privilege model (Phase 3):** `docs/ADR/0001` (root ADR index: records the engine-foundation decision set for numbering continuity) + `docs/ADR/0002-privilege-model.md` (senior review of "run everything as admin" — rejected as a philosophy; chosen model + trade-offs + validation); manifest on `src-tauri` via tauri-build WindowsAttributes; access-denied typed at the device boundary; validation: unelevated-operations test (sessions/results/system ops work with no device handle), elevation-required state surfaced truthfully, a standard-user-path CI proof (non-elevated step on windows runner asserting the typed permission state), no `runas`/retry patterns anywhere (grep-provable).
- **W4 — performance (Phase 4):** D-K testkit fix; bulk MFT reader + pooled buffers + bounded channel + in-chunk parallel parse + ordered emission (identical node stream — differential test vs the sequential walk on seeded images); sweep read sizes 1–32 MiB and queue depth; FILE_FLAG_NO_BUFFERING with physical-sector alignment (offsets, lengths, buffer addresses) with buffered fallback when geometry is unknown; PERF-TUNING.md before/after per change on the same images (sha256-pinned from PERF-BASELINE.md); `docs/PERFORMANCE.md`; CI regression gate with committed baseline + tolerance; memory-bounded stress run; cancellation within the existing ~ms latency with partial results preserved.
- **W5 — validation + handoff:** Windows 10/11-class matrix via runners (device-e2e phases 1–3 green = the seeded-image scan/stream/recover/hash-match gate), docs updated (README architecture pointers, CONTRIBUTING, WINDOWS-API, PERFORMANCE, ADRs), worklog.md handoff with every SHA/measurement/run ID/open item.

## 4. Binding rules (from the session prompt, restated as gates)

No behavior change beyond the fixes above; every commit passes fmt + clippy(-D warnings) + test + deny on both targets; every removal evidenced in the commit message; every measurement on the same image/harness with run IDs; no lint silenced; no unsafe without invariants; no unwrap() on user input; push per coherent unit; never force-push; concurrent sessions' scopes respected (fetch+rebase on race).

## 5. Open items this plan deliberately defers (owner named)

- Deep scan, $ATTRIBUTE_LIST following, results database/streaming/tree/filter workstreams → the parallel core-support session (worklog/CORE-SUPPORT-PLAN.md is their gate document; untouched here).
- Benchmarking/baselines beyond the scan engine → the parallel benchmarking session (Task 6); PERF-BASELINE.md here covers the scan path this session changes and cites it.
- Native folder picker, BitLocker, SMART, repair write path, licensing → docs/ROADMAP.md as updated by Task 8.
- Product-identity consolidation across packaging/UI copy beyond the trademark fix (D-I remainder).
