# DiskWizard Worklog

Append-only shared log. Every session records task id, agent, work, and stage summary.

---

## Task ID: 1
Agent: main agent (Z.ai)
Task: Session 1 — research, scaffold, and build the complete DiskWizard UI/UX (mocked core)

Work Log:
- Cloned DiskGenie v2 (theme/setup/licensing/mock reference) and the easeus-drw-research repo (architecture/artifacts).
- Read the full research corpus via parallel exploration agents: UIUX artifacts 01–35, architecture docs, DiskGenie repo analysis; cataloged the 63-screenshot atlas.
- Downloaded the DiskWizard Brand Kit; cut the navy tile out of the master logo (edge-seeded flood fill) to power the theme-reactive BrandMark (CSS-painted `--ink-grad` circle).
- Scaffolded the project: Tauri 2 + React 18 + TS + Vite 6 + Zustand 4 + framer-motion 11 + lucide-react (DiskGenie dependency contract; no shadcn — hand-crafted token system).
- Built the theme system: tokens.css (5 palettes — Blossom default, Light, Dark, Ember, Tide), two-layer attributes, View-Transition crossfade, pre-mount script, theme picker.
- Built the app shell: custom title bar (Buy Now, activate, theme, menu, Windows caption glyphs), sidebar (Data Recovery / Tools / risk notices), splash with breathing logo + admin shield, toast bus.
- Built the landing page: 3-step wizard strip, session-resume banner, device groups (internal/external/lost partitions/specify a location), tiles with capacity bars + TRIM chips + health chips, Scan CTA.
- Built the detail page (scan + results in one surface): toolbar (nav cluster, breadcrumb, search), Path/Type tree (Windows C: / File Path Lost / Reconstructed), virtualized file list (6 columns, status + grade pills, context menu), preview pane (thumbnail, metadata, Recovery Chances), filter bar (type/date/size + smart results ~65% dedup + reset), scan HUD (circular gauge, phase status, sector ticker, pause/stop, Recover All), quick-complete banner, stop-confirm dialog, celebration modal.
- Built the recovery funnel: destination dialog (Local/Cloud tabs, drive rows with free space + warnings, choose folder, enable file repair, save gate), virtual "recover all" progress, recovery-complete dialog.
- Built the license layer: DW-key format, posture machine, gate interception on refused commands, LicenseDialog (entry + Pro card + inline theme picker), 2 GB trial ladder with typed limit error.
- Built Disk Health (always free): disk chips, health ring, facts grid, S.M.A.R.T. attribute table, failure warning.
- Built File Repair surface (next-release presentation with real capability copy).
- Built the mock core: realistic device inventory (Samsung 970 EVO C:/D:, BarraCuda with caution SMART, SanDisk USB, Kingston RAW SD, WD BitLocker, lost partition), two-phase scan engine (quick 9s MFT curve → advanced 15s sector ticker with Reconstructed growth → organizing → complete), deterministic 2.4k-node Windows-shaped file tree with 1.1M-scale aggregates, recovery sim with virtual recover-all, SMART reports, license sim.
- Built the agent harness: window.__dwMock hooks + ?tour=1 TourDriver with tNN-name title markers.
- VLM-verified the complete flow: landing (all groups incl. lost partitions + specify-a-location after scroll), scan phases (33% gauge, Searching ticker, pause/stop), results (deleted status pills, grade pills, preview pane with Recovery Chances High), celebration modal, destination dialog, license gate (2GB limit), activation (PRO), theme switching (dark verified incl. logo), Disk Health (62% caution ring, failing attributes, warning card).
- Fixed issues found by verification: responsive list columns (container queries hide preview pane below 1080px), folder double-click navigation, license key input truncation, trial-limit error copy, Recover All virtual aggregate.

Stage Summary:
- Complete premium UI/UX with fully simulated core, verified working end-to-end via agent-browser + VLM.
- Vite production build passes; TypeScript strict passes; mock tree-shaken from release bundle.
- Repo: https://github.com/heicfast/DiskWizard

---

## Task ID: 2
Agent: main agent (Z.ai)
Task: Milestone 2 — Tauri scaffold, CI workflows, docs, tests, BitLocker flow, designer polish

Work Log:
- Added the complete Tauri 2 scaffold: tauri.conf.json (frameless, maximized default, pre-painted blossom background, NSIS perMachine), Cargo.toml (ci-license-sim feature, release hardening: LTO/codegen-units=1/strip), capabilities, brand-kit icons, and the full command surface in Rust (app/devices/scan/results/recovery/license modules with SIMULATED bodies matching the mock wire shapes).
- Elevation contract: requireAdministrator app manifest (UAC at launch) via tauri-build WindowsAttributes + MSIX allowElevation capability.
- GitHub workflows: ci.yml (typecheck/tests/build + mock-exclusion audit + rust gates), ui-screenshots.yml (title-synced tour capture), msix-build.yml (release exe → staged layout → MakeAppx).
- CI scripts: check-version-sync.mjs (3-file sync), tour-capture.mjs (playwright tour harness with tNN marker polling), msix-stage.mjs (logo fan-out + manifest substitution), with_dev.sh.
- packaging/msix/AppxManifest.xml (runFullTrust + allowElevation + internetClient).
- docs/LICENSING-ARCHITECTURE.md (DiskGenie-parity posture machine, DW- key format, L0-L10 roadmap) + AGENTS.md (agent working agreements + quality gates).
- Tests (27): theme registry invariants + index.html/tokens.css sync contract, licenseKey formatting/completeness/alphabet, format helpers, mock determinism (tree roots, parent links, device corpus, SMART states, rng).
- BitLocker unlock flow (core first-priority feature): Password/Recovery-Key tabs, 48-digit counter, unlock spinner ("Decrypting the volume stream"), unlock→scan hand-off; unlock_bitlocker mock command; CTA switches to "Unlock and Recover" for locked tiles.
- Senior-designer polish round: gold Buy Now variant (conversion CTA distinct from ink), whole-disk tiles span full width (fixes staggered grid), contrast fixes (tile specs/model → text-secondary, tertiary deepened to #997679, caution chips → warn-strong), tsconfig excludes tests (vitest owns them).

Stage Summary:
- All quality gates green: tsc strict ✓, 27/27 tests ✓, production build ✓ (mock excluded), VLM flow verification ✓ (landing 9.5/10, scan, results, preview, celebration, destination, license gate, activation, themes incl. logo system, disk health, splash, BitLocker unlock→scan).
- CI-ready: the tour harness and workflows mirror the DiskGenie release architecture.

---

## Task ID: 3
Agent: main agent (Z.ai)
Task: Milestone 3 — multi-POV review fixes (PM + senior dev + paying user), realism + trust hardening

Work Log:
- Multi-POV review round via three parallel agents: product manager (funnel/coverage), senior developer (architecture/correctness audit), real paying user (interactive walkthrough with screenshots).
- BLOCKER fixes: registered unlock_bitlocker in the Rust generate_handler (parity audit); removed the mock import from HomeView — the session banner now loads through list_scan_sessions on the IPC seam (zero mock data in product code).
- Correctness hardening: sequence guards on openFolder/openPreview (last-clicked wins); scan start rollback + toast on failure; recovery cancel now invokes cancel_recovery and drops finished events for cancelled jobs; recover_files failure path surfaces errors and preserves the pending intent across the license gate; activation success resumes the pending recovery.
- Trust fixes: the completion summary carries the REAL destination (no more hardcoded D:\Recovered Files); save-to-source guard (isSource derivation + warning banner + Save disabled on the scanned drive); preview lightbox wired to the Preview button (ESC + focus trap); LicenseDialog trust pack ($69 one-time price, 30-day money-back guarantee, working Buy row, honest BitLocker benefit copy, plain-text benefits, Appearance-labeled theme section); "Enable file repair" labeled as coming with the repair engine.
- Realism: per-device scan profiles (SD card scans show 9,412 files / 22.3 GB with a camera corpus — DCIM/100CANON/100MSDCF/VIDEO/MISC tree — instead of the Windows dump; USB media profile; C: keeps the 1.1M ground truth); name/path coherence fix in the generator; accurate trial-gate copy (distinguishes "selection larger than allowance" from "allowance exhausted"); risky-disk sidebar count only counts reportable disks.
- Systemic a11y: ModalShell now implements the full dialog contract (ESC-to-close, role=dialog, aria-modal, focus trap, focus restoration) behind every overlay.
- Posture banners: grace ("offline — N days left") and degraded (reconnect) surfaces per the licensing contract.
- Visual polish: disabled gradient CTAs render flat/desaturated (readable disabled state).

Stage Summary:
- All gates green: tsc strict, 27/27 tests, production build (mock excluded), full-flow VLM verification (SD scan realism, camera tree, source guard, lightbox, posture surfaces).
- Every blocker and major issue from the three POV reviews is fixed; remaining minors are logged in the review trail.

---

## Task ID: 4
Agent: main agent (Z.ai)
Task: Milestone 4 — simulated media previews, responsive fixes, final hardening

Work Log:
- SimulatedArt component: deterministic generated "photo" previews per file id (mulberry32-seeded palette families + horizon-band compositions; video film-strip, audio waveform, document page, archive mock). Wired into the preview pane + lightbox for media categories — every file consistently renders its own artwork (resolves the paying-user POV's #1 friction: "I never saw my photos").
- Moved the PRNG utility to src/lib/rng.ts (product code no longer imports from the mock tree — the seam discipline audit passes: zero mock imports outside src/mock + the DEV-gated installer).
- Narrow-layout fixes: container queries moved after the base rules (source-order override — preview pane drops below 1080px container width, tree slims at 760px); verified visually at 1100×760 and restored at 1440×860.
- Disabled gradient CTAs render flat/desaturated (the save-to-source guard's disabled Save now reads clearly).
- Code sweep: caption console.info removed; no TODO/FIXME markers; no direct Tauri imports outside the IPC seam; version sync 0.1.0 across package/tauri/Cargo; mock-exclusion audit green.

Stage Summary:
- All quality gates green: tsc strict, 27/27 tests, production build, mock-exclusion audit, VLM verification across landing/scan(SDR)/results/media-tree/preview-art/lightbox/source-guard/narrow-layout.
- Four milestones pushed; the UI/UX is complete, premium, and core-drop-in ready.

---

## Task ID: 5
Agent: main agent (Z.ai) — session "NTFS recovery engine foundation" (prompt saved token-redacted at worklog/session-diswizard-foundation-prompt.md)
Task: Build the real Rust NTFS recovery core behind the UI; merge recovery-wizard-ui-new into ui/ with history; remove every mock from the product tree; prove correctness with seeded NTFS images; establish green CI.

Work Log:
- Phase 0 (parallel agents A–F, six cited sheets, 3,738 lines — worklog/*.md): UI connector-contract inventory (35-op RecoveryConnector at ui/src/connector/contract.ts:631; zero invoke() by design; VITE_CONNECTOR build-time mock toggle), ntfs-recover/mft-rescue pipeline (stride scan, USA fixup incl. the swallowed-FixupMismatch bug, delta-grouping $MFT repair, .rntfs index), Sleuth Kit/TestDisk layered model + GPT/backup + deep-scan heuristics, sectorforge streaming cadence (200 ms / 2000 rows / 80 ms), crates.io-verified crate pins, Microsoft-docs platform facts. Gate plan: worklog/BUILD-PLAN.md (commit 3d74769) — pushed before any product code.
- Corrections recorded at kickoff: rustc stable is 1.100.1 (2026-11-25), not the prompt's 1.99.1 — pinned; heicfast/DiskWizard already existed with milestone history — adopted, never force-pushed; Windows 7 is CI-limited on current stable.
- T4: recovery-wizard-ui-new v0.3.4 merged into ui/ with FULL history preserved (86acb5f + 63eb287; verified reachable); superseded root demo UI + mock src-tauri shell removed (ebd69f4) — no mock remains in the product tree; old root CI/MSIX workflows removed with the old layout.
- Engine (d95ad5f): crates/diskwizard-core — device layer (Device trait, unsafe-free AlignedBuf, ImageDevice; cfg(windows) raw layer: CreateFileW GENERIC_READ-only share-rw, geometry IOCTLs, sector-aligned transfers), NTFS parser (boot/BPB with signed clusters-per-record, USA fixup REJECTING torn records, resident/non-resident attributes, runlists with signed LCN deltas + sparse + bounds, $FILE_NAME parents/namespaces/timestamps, $ATTRIBUTE_LIST entry parse, $Bitmap, $MFT bootstrap + $MFTMirr fallback, extent-refusing record reads), quick scan (streaming MFT walk, monotonic progress, clean cancellation, orphan/cycle-safe paths, deleted detection + bitmap-graded confidence), recovery (fragmented/resident/sparse extent reader, collision naming, atomic rename, post-write SHA-256 verification, dest-overlap refusal), SQLite session store (WAL, checkpoints, resume), classify. crates/diskwizard-testkit: deterministic seeded NTFS images + SHA-256 ground-truth manifest; deletions as on-disk-state surgery. Workspace + rust-toolchain.toml 1.100.1; real src-tauri 2.13 shell (typed commands, zero mocks); ci/e2e/fuzz workflows + 3 fuzz targets.
- Testkit/engine fix cycle (all found by tests): resident-attribute header pad (content at 0x18), $Bitmap attribute typed 0xB0 (deleted-extent confidence could never be bitmap-verified before), build_paths double-append of the node name, per-run content cursor for fragmented seeds.
- CI fix cycle (all found from run logs, then reproduced/fixed locally): (1) 7fead4f — runners auto-install the pinned toolchain with the minimal rustup profile → explicit `rustup component add rustfmt clippy`; (2) 8f729c1 — raw layer corrected to windows 0.62.2 API shapes (CreateFileW needs Win32_Security; DeviceIoControl in Win32::System::IO; ReadFile slice-based; GENERIC_READ in Win32::Foundation; storage-property constants are free constants), found by scripts/dev/check-windows.sh (scratch crate type-checking the REAL device sources against x86_64-pc-windows-msvc); (3) 2db0217 — empty [workspace] table in the fuzz manifest (workspace.exclude alone reproduced-failing, locally verified before/after) + RUSTUP_TOOLCHAIN=nightly in fuzz.yml (cargo-fuzz spawns bare cargo; repo pin is stable); (4) 7a01b95 — Windows-only clippy lints in raw.rs (Linux clippy never sees cfg(windows) code); check-windows.sh now clippies the Windows target too — clean.

CI runs (evidence; live at github.com/heicfast/DiskWizard/actions/runs/<id>):
- d95ad5f: ci 46481561215 fail (missing fmt/clippy components) · e2e 46481561082 fail (raw.rs API errors) · fuzz 46481560603 fail (fuzz workspace membership)
- 7fead4f: ci 46482248766 fail (raw.rs, pre-fix) · e2e 46482248821 fail (same) · fuzz 46482248841 fail (exclude insufficient)
- 8f729c1: ci 46483043859 fail (Windows-only clippy) · fuzz 46483043747 fail (pre-fuzz-fix) · e2e 46483043725 superseded
- 2db0217: ci 46483458027 · e2e 46483458025 · fuzz 46483458225 (in flight at capture)
- 7a01b95: final runs of this session — status captured in the commit message of the handoff push.

Stage Summary:
- Done and verified: Phase-0 research + gate plan; UI merged with history, every mock out of the product tree; engine foundation (device/parse/scan/recover/session/classify) + testkit; 26 unit + 7 integration tests green on Linux (byte-identical recovery vs SHA-256 manifest, incl. fragmented + deleted); clippy -D warnings green on Linux AND on the Windows target; three CI failures diagnosed from logs and fixed.
- Not done (precise scope in docs/ROADMAP.md): T15 UI connector→IPC bridge (the UI still runs on its mock connector; the Rust command surface is scaffolded); Windows runtime device validation (type/clippy-verified only — attached-VHD run is the next gate); deep scan; $ATTRIBUTE_LIST following; overlapped reader; final CI runs of the last two pushes were in flight at capture — check the run IDs above for the live state.
- Never claimed: Windows 7 (CI-limited, documented), throughput numbers (nothing measured on hardware), Windows runtime behavior of the raw layer.
- Final CI status (captured at handoff close): 7a01b95 — ci 46484026284 **SUCCESS** (2m8s: fmt, clippy -D warnings, cargo test, release build on BOTH ubuntu-latest and windows-latest) and e2e 46484026532 **SUCCESS** (5m34s: pnpm UI build + cargo test --workspace on windows-latest — engine + testkit + the real src-tauri shell compile and the 33 tests pass on Windows + full-workspace release build). Docs push 47620ab — ci 46484393550 **SUCCESS**. With this, session gates 2–5 and 8 are met with captured evidence; the engine suite is proven on Windows runners against seeded images.
- Fuzz smoke (final): 7a01b95 fuzz run 46484026351 **SUCCESS** — 60s each on fuzz_mft_record / fuzz_attribute / fuzz_runlist: no crash, no panic, no unbounded loop (gate 9 met).

---

## Task ID: 6
Agent: main agent (Z.ai) — session "Realistic testing & benchmarking" (prompt saved token-redacted at worklog/session-benchmarking-prompt.md, sha256 dab82e72…)
Task: Build the evidence-grade realistic testing & benchmarking suite — real NTFS VHDX scenarios, ground-truth metrics, reference-tool comparison, four CI workflows, versioned baseline, honest published numbers.

Work Log:
- T1: Cloned at 49d18b456637f55ac625879ff5548dc135565fd5 (main, clean). Repo state: engine (crates/diskwizard-core), IPC bridge (crates/diskwizard-ipc), testkit (crates/diskwizard-testkit), src-tauri commands, 4 CI workflows (ci/e2e/device-e2e/fuzz), ui/ with 35-op connector.
- NOTED GAP (honesty): commits 9f75bda (device layer E2E), 41ac623→2cfb940 (fix cycle), 49d18b4 (IPC bridge T15) — the sessions between Task ID 5 and this session — have NO worklog.md entries. The worklog jumps from Task ID 5 to Task ID 6 (this entry). Their work is visible in the tree and CI history, but the append-only protocol was broken by that session. Recorded here; not back-filled (back-filling would fabricate history).

Stage Summary:
- Session open. Phase 0 parallel read next.

---

## Task ID: 7
Agent: main agent (Z.ai) — session "Core support for the full UI feature set" (prompt saved token-redacted at worklog/session-dw-core-support-prompt.md)
Task: Make every feature the UI presents genuinely supported by the real core — a real local results database, real-time node streaming, correct calculations (progress/ETA/speed/totals), original-tree reconstruction (deleted + live, full hierarchy), SQL-pushed-down filters, full IPC wiring. No fake values.

Work Log:
- T1: cloned at HEAD 49d18b4. Observed pre-session history adopted as baseline (the unlogged sessions Task ID 6 already recorded — the commit messages are the trail): 9f75bda device partition parsing + real-Windows device-level E2E, 2cfb940 fix(device/raw) seek-before-every-read, 49d18b4 feat(T15) UI connector→IPC bridge (the diskwizard-ipc crate: 35-op connector contract; src-tauri 37-command shell with tauri::ipc::Channel; ui/src/connector/tauri/tauri-connector.ts real adapter).
- Concurrent-session reality: the parallel "Realistic testing & benchmarking" session (Task ID 6) pushed 3d2d4cf + 845139c (cfg(windows) compile fix + file-backed raw-device geometry fallback) while this session was opening — Task ID 7 taken here to keep the append-only log consistent. All pushes from this session fetch+rebase (never force-push); push races retried.
- Environment recorded: Linux sandbox (Windows-only gates run via the repo's windows-latest CI or stay open items with precise scope); rustup stable + repo pin 1.100.1 installed under /home/z/my-project/.toolchain (home dir untouched); Node 24 / Python 3.12; token kept in the clone's git config only — never committed, never logged.
- Phase 0 COMPLETE (agents A–F ran in parallel; 2,552 lines of sheets): worklog/UI-SURFACE.md (supersedes the session-5 sheet; old content stays in git history), CORE-STATE.md, STREAMING-MODEL.md, DB-SURVEY.md, TREE-REFERENCE.md, FILTER-MODEL.md — every claim cited file:line against the current tree. Agent G's cross-reference was consolidated by the main agent directly from the six sheets (budget discipline) → worklog/CORE-SUPPORT-PLAN.md, the gate document: decisions D1–D4, workstreams W1–W6, honest-disable list, ordering + gates, out-of-scope.
- Decision highlights (evidence in the sheets): SQLite via rusqlite 0.43.0 bundled, WAL single-writer/many-readers (redb runner-up; sled rejected — 2+ years stale) [DB-SURVEY]; node streaming in 250-node/200 ms batches (512 KiB split cap) over tauri::ipc::Channel via a new onScanNodes op + cap-1 coalesced progress [STREAMING-MODEL]; tree rule set R1–R13 — namespace-order fix, orphan pool + mid-scan re-attach, deterministic cycle break at smallest record number, deleted-parent-with-live-children, incremental linking, lazy paths [TREE-REFERENCE]; current truth: results live in unbounded RAM on ScanJobHandle, the core SessionStore is dead code, every query is a full clone+filter+sort, bytesScanned is records×1024 mislabeled as sectors, trees build only at scan end with orphans flattened [CORE-STATE].
- Implementation (session phases 1–6 = T4–T20) NOT started: this session hit its step budget at the Phase-0 gate. The gate document is the precise scope; the next session picks up at T4 executing worklog/CORE-SUPPORT-PLAN.md as written. No product code was changed (by rule, nothing changes before the plan is committed and pushed — and nothing was rushed past the gate as budget ran out).

Stage Summary:
- Phase 0 done and pushed: seven context sheets (six agent sheets + the consolidated gate plan) + this entry. No mock was removed, no engine value changed — the read-first gate held.
- Open with precise scope: T4–T20 per worklog/CORE-SUPPORT-PLAN.md (W1 database → W2/W3 streaming+calculations → W4 tree → W5 filtering → W6 IPC/UI wiring); Windows-only gates run via windows-latest CI (Linux sandbox); concurrent-session coordination is fetch+rebase, never force-push.

---

## Task ID: 8
Agent: main agent (Z.ai) — continuation of Task ID 5's session ("real-device E2E + UI bridge"); this entry closes the worklog gap Task 6 noted (the session was mid-flight when that entry was written).
Task: Realistic Windows device-level E2E with virtual drives + the T15 UI connector→IPC bridge.

Work Log:
- Sandbox was fully recycled mid-session; everything was recovered from GitHub (the pushed history was the source of truth) — toolchain reinstalled, repo re-cloned at a70511a.
- Partition layer (9f75bda): MBR+GPT parse + NTFS boot probe + device::OffsetDevice; unused-record classification (real volumes' zero-filled MFT slots are unused, not corrupt); testkit bitmap sized for real multi-cluster volumes; dw-e2e runner (seed/plan/scan/recover, exit-code-enforced manifest expectations) — locally validated 11/11 byte-identical through the partition layer.
- Real-Windows device E2E (windows-e2e/*.ps1 + device-e2e.yml): FIXED VHDs via diskpart, real NTFS formats, real seeding incl. interleaved fragmentation, real deletions (permanent, recycle-bin via VB FileIO — which WORKS on the headless runner, folder), engine-located MFT record corruption through the detached VHD, quick-format phase, artifacts uploaded.
- First device-e2e run (46498702569): seeding + ALL deletion scenarios worked; plan failed "MBR signature missing" — REAL ENGINE BUG: RawDevice::read_at never sought (ReadFile consumes the handle pointer; probe(0) advanced it and the partition read returned sector 1). Fixed with SetFilePointerEx before every read (2cfb940) + a permanent raw-device self-check workflow step. This is exactly what real-device validation exists to catch — Linux tests never saw it (ImageDevice always seeks).
- T15 UI bridge (49d18b4): crates/diskwizard-ipc (Tauri-free, 8 Linux tests: monotonic streamed progress, honest pause/resume/cancel state machine, filter/sort/tree/detail, text/hex preview with bounds, .rsf session roundtrip, recover-all byte-identical vs manifest, collision policies) + 37-command src-tauri shell + real TS adapter (Channels for progress subscriptions, AppError→ConnectorError mapping). Engine: ScanControl (pause), no more zero-size phantom files. UI: tsc clean, 145/145 tests, vite build with VITE_CONNECTOR=tauri (e2e.yml now builds the real connector). Dialog plugin dropped (rfd↔webkit2gtk conflict would break Linux cargo commands) — pickDirectory honestly null; native picker deferred (docs/ROADMAP.md).
- Fix cycles after that: workflow YAML quote (0s failure, 46499887280), cfg(windows) blind-spot compile errors (Linux clippy cannot see cfg'd-out blocks — Windows clippy caught them in ~1.5 min; 46507742541/46507742833 + 46510053675), self-check path forms (\\?\ verbatim + RawDevice file-geometry fallback via GetFileSizeEx), 6bce36c latest.

CI observations: 9f75bda ci/e2e/fuzz ✓, device-e2e ✗ (pointer bug); 2cfb940 ci/e2e/fuzz ✓, device-e2e ✗ (YAML); 49d18b4 fuzz ✓, ci/e2e/device-e2e ✗ (cfg field + self-check path); 6bce36c: all four workflows in flight at session close — statuses live at github.com/heicfast/DiskWizard/actions.

Stage Summary:
- Done: partition layer, real-Windows device E2E (with one real engine bug found+fixed by it), the full 35-op UI bridge to the real engine, pause support, docs/ROADMAP.md updated to reality.
- Not verified at close: the final CI runs (6bce36c) were in flight; if any is red, its log is the next session's first input. The parallel benchmarking session (Task 6/7) owns metrics/baselines — this session deliberately did not touch that scope.
- Deferred (scoped in docs/ROADMAP.md): deep scan, $ATTRIBUTE_LIST following, native folder picker, overlapped reader.

Post-close addendum (Task 8, d57f0a6 device-e2e run 46510788807): the raw-device read path NOW WORKS on Windows — the self-check scanned the synthetic image through \\?\ + RawDevice (file-geometry fallback) + the partition layer: 18 records, live 15, deleted 2, corrupt 1 (the $Bitmap record: live with no $DATA — currently classifies as corrupt; should be a dedicated skipped/unused class — next-session fix candidate). 9/11 recovery expectations passed through the raw path; 2 failed — analyze the uploaded self-check results.json first (the VHD phases never ran: the self-check step precedes them and gates the run).

---

## Task ID: 9
Agent: main agent (Z.ai) — session "Production hardening, senior review & performance" (prompt saved token-redacted at worklog/session-production-hardening-prompt.md; opened concurrently with Tasks 6–8 above — this entry is renumbered from its local draft to keep the append-only log consistent)
Task: Senior review of the whole codebase and fix every surfaced defect (naming, quality, dead/duplicate code, Windows API misuse, privilege model), then rebuild sector scanning for maximum throughput with before/after measurements. Blanket "run everything as admin" was reviewed, not blindly implemented — decision documented in docs/ADR/0002-privilege-model.md when written.

Work Log:
- T1 (local draft, rebased onto b005eec): opened at 49d18b4+T15; discovered the three parallel sessions above on fetch (Tasks 6–8) and adopted their entries — fetch+rebase, never force-push. Phase 0 audit agents A–F ran at f2df3d5 (49d18b4 + T1): worklog/AUDIT-NAMING.md, AUDIT-QUALITY.md, AUDIT-DEAD-CODE.md, AUDIT-WINDOWS-API.md, AUDIT-PRIVILEGE.md, PERF-BASELINE.md; agent G consolidation → worklog/PRODUCTION-PLAN.md. Nothing was changed in product code before the plan was pushed.
- CI reality at b005eec (main, verified via API, all four workflows): fuzz green; ci/e2e/device-e2e RED with four root causes, all inside this session's audit scope — (1) ci: Windows-only clippy needless_borrow at ipc/state.rs:93 (cfg(windows) code invisible to Linux clippy — the check-windows.sh scratch covers only the device sources); (2) e2e compile: E0425 diskwizard_ipc::dry_run_repair not re-exported at the crate root (src-tauri is not a default workspace member, so Linux CI never compiled commands.rs); (3) e2e UI tests: 2 reference-surface failures (/disk health/, /lost partition rescue/ headings) — to reproduce locally before touching anything; (4) device-e2e selfcheck: "recover: 9 ok, 2 failed" — ROOT-CAUSED by audit D as the RawDevice::read_at scratch-loop bookkeeping bug for transfers > 1 MiB (debug: u64 underflow panic; release-with-tail: bogus 'aligned copy overrun'; exact-multiple: silent zero-fill of the tail — violates the Device 'never zero-fill silently' contract). This is the analysis Task 8's addendum requested.
- Audit D addendum: origin/main's 845139c added query_file_fallback (GetFileSizeEx file-backed fallback for \\?\-opened plain files) after the audit's base; covered in PRODUCTION-PLAN.md and re-audited before any Phase 2 change to raw.rs.

Stage Summary:
- Phase 0 done: six audit sheets + consolidated production plan pushed; concurrent sessions' scopes (CORE-SUPPORT-PLAN, benchmarking) adopted as parallel tracks, not overwritten.
- Main is red at open (four root causes above, all owned by this session's plan); every execution phase pushes with its gates captured.

---

## Task ID: 10
Agent: main agent (Z.ai) — session "Realistic testing & benchmarking" (continuation of Task 6's scope; prompt archived token-redacted at worklog/session-benchmarking-prompt.md, sha256 dab82e72…, re-read at open)
Task: The evidence-grade benchmark suite: real NTFS VHD scenarios, ground-truth metrics, reference-tool comparison, four bench workflows, versioned baseline, honest published numbers.

Work Log:
- T1: continued from Task 6 (which opened the session and stalled at the Phase-0 gate). Cloned at b27fb7e; prompt file verified (hash matches the recorded dab82e72…); reference clones recorded: ntfs-recover @ 5072bbc, mft-rescue @ 9b0e5ec, sleuthkit @ 3dcb436 (shallow, read-only).
- CI reality at b27fb7e: ci/fuzz/smoke green; e2e RED (trivial: YAML step line 46 lost its closing quote — PowerShell ParserError, fixed in this session's first push); device-e2e RED (phase1: 7/16 expectations — ALL deleted files recovered at correct size but 100% ZERO bytes; live + recycle files pass; recovered files in artifact 15431117514 are entirely zero-filled).
- ROOT CAUSE (via Agent A + run evidence): VHD TRIM/UNMAP — Windows unmaps freed clusters in the fixed-VHD backing file; b27fb7e's `fsutil behavior set disabledeletenotify 1` did NOT prevent it (run 46531558524 on that commit still zero-fills). This is an environment-level harness defect, not (per current evidence) an engine data-path bug; the bench harness therefore self-checks victim-cluster readability post-detach and flags runs `environment: trim_unmap` instead of silently scoring zeros as engine failures (plan D4).
- T2: agents A–F ran in parallel; six Phase-0 sheets written and committed here: worklog/PRODUCT-SURFACE.md (283 lines), REFERENCE-TOOLS.md (619), METRICS.md (585), SCENARIOS.md (770), CI-ENVIRONMENT.md (503), BASELINE.md (716) — 3,476 lines, every claim cited file:line.
- T3: consolidated into worklog/BENCHMARK-PLAN.md (decisions D1–D10, honest-disable list, out-of-scope: engine changes belong to the production session).
- e2e.yml line 46 quote fix included in this push (CI syntax bug, root-caused from run 46531558480 log).

Stage Summary:
- Phase 0 gate PASSED and pushed; implementation (T4+) starts from BENCHMARK-PLAN.md. Key honest constraints recorded: one scan mode only; TRIM unmap invalidates deleted-content metrics unless flagged; references run on Linux against the same image bytes; baseline bootstraps schema-only.

Work Log (Task 10 continued):
- T4-T11: tests/bench/ built and pushed — scripts/run_bench.ps1 (VHD lifecycle via the proven common.ps1 diskpart machinery + realistic corpus: 233 files/~908 MB, 4 tiers, 12 category specs, real magic bytes, fragmentation, ADS/hard-links/sparse/compressed/readonly/hidden, CJK + 8-level + >260-char paths, pinned mtimes, per-file first-LCN extents + head32 for engine-independent ground truth), all 13 scenarios (11 decay + 2 controls) incl. overwrite fill-to-50/80/100%, MFT-record corruption through the detached VHD, partition-entry removal, partial extent overwrite; expected-outcome.json built from cluster checks through the VHD file (intact/zeroed/decayed/unknown) — TRIM-UNMAP flagged honestly, never scored as engine failure; clean-detach contract enforced (fail on leftover file-backed disks).
- ipc-bench.rs (crates/diskwizard-ipc/src/bin/): drives AppState — the same state machine behind the src-tauri commands — with a timed ScanProgressSink: first-event latency, complete latency, cadence distribution (median/p95/max), session save/load/resume-correctness, cancellation responsiveness + partial preservation.
- CLI path: dw-e2e plan/scan/recover with per-file recovered-content hashing (engine-independent).
- References (T10): run_references.sh + parse_ref.py on ubuntu against the SAME image bytes (qemu-img vpc->raw, mmls/fls/icat, ntfs-recover extract --include-deleted on partition-only dd, mft-rescue python -m) — every failure recorded as NOT-RUN/NOT-COMPARABLE with reason, never skipped silently.
- Metrics + gate (T11): compute_metrics.py — recall/detection/precision/F1/per-category/name+path preservation/content-integrity with content classes (intact/zero-filled/wrong-bytes/missing), false positives, perf + session + cadence, tolerances per METRICS.md §9, asymmetric missing-metric gate (baseline metric lost = FAIL; new metric = record), bootstrap baseline.json (values null by design, D8).
- T12-T15: bench-smoke (PR+dispatch, 3 scenarios, CLI+IPC, clean-detach contract, artifacts), bench-full (nightly+dispatch, 13 scenarios in 2 groups, VHD kept for reference comparison, metrics job), bench-regression (push to main, smoke subset vs baseline), bench-release (tag, full matrix).
- Bootstrap honesty: COMPARISON.md and docs/BENCHMARKS.md are committed as explicit placeholders — they will be filled ONLY from a real green run's metrics.json. baseline.json is schema-only until the first green bench-full.

Stage Summary (interim):
- Phase 0 pushed (e3f0728); harness + workflows pushed here; next: dispatch bench-smoke, then bench-full; results -> COMPARISON.md/BENCHMARKS.md/baseline.json from artifacts only.

Stage Summary (Task 10, session close):
- DONE and pushed: Phase-0 six sheets + BENCHMARK-PLAN gate doc (e3f0728); the full benchmark harness tests/bench/ (run_bench.ps1 with 13 scenarios + engine-independent cluster-level ground truth + clean-detach contract; ipc-bench.rs IPC-path runner; run_references.sh + parse_ref.py for TSK/ntfs-recover/mft-rescue; compute_metrics.py with tolerances + asymmetric baseline gate; bootstrap baseline.json + BASELINE-CHANGELOG.md) and four workflows bench-{smoke,full,regression,release}.yml (89d930d latest; all four registered active on remote).
- IN FLIGHT at close: bench-smoke run 46551520989 + bench-regression run 46551511652 + ci 46551511492 on 89d930d (dispatched after the final YAML fix; statuses live at github.com/heicfast/DiskWizard/actions). If red, the log is the next session's first input; the most likely first-run issues are documented as 'to verify on first CI run' in the Phase-0 sheets.
- NOT DONE honestly: no green bench-full run yet, so baseline.json stays bootstrap (values null by design — D8), worklog/COMPARISON.md and docs/BENCHMARKS.md are committed placeholders to be filled ONLY from a real run's metrics.json artifacts; validation gates 8-14 (workflows green, results committed, comparison published) remain open for the next session — dispatch bench-full, download bench-full-metrics, populate baseline + COMPARISON + BENCHMARKS, then the release-tag leg.
- Environment constraint recap: single Linux sandbox, Windows-only gates run via windows-latest CI; token stayed in the clone's git config only; all deliverables mirrored under download/bench-phase0/ and download/bench-harness/ for the user.

Post-close addendum (Task 10, 9642a44): first bench-smoke (46551520989) + bench-regression (46551511652) failed on two harness bugs, both root-caused from logs and fixed in 9642a44: (1) ipc-bench.rs doc-comment continuation line missing the `//!` prefix (broke cargo build of diskwizard-ipc); (2) run_bench.ps1 resolved common.ps1 via a `..\..\` Join-Path that failed on the runner — now resolved through an explicit repo-root path with a Test-Path guard. bench-smoke re-dispatched on 9642a44 (HTTP 204 accepted); run statuses at github.com/heicfast/DiskWizard/actions. Next session's first input: the re-dispatched run's conclusion; then dispatch bench-full, download bench-full-metrics, populate baseline.json + worklog/COMPARISON.md + docs/BENCHMARKS.md from the real artifacts only.
---

## Task ID: 11
Agent: main agent (Z.ai) — session "Continue where stopped: drive the red device-e2e/e2e to green" (continuation of the Task-8/9 line; sandbox was recycled again — full recovery from GitHub: toolchain, gh, clone; one corrupted cargo registry cache cleared and re-fetched).
Task: Take the red device-e2e and e2e workflows at b27fb7e to green, root-causing every failure from artifacts.

Work Log:
- e2e red (run 46531558480): the 'Elevation manifest is embedded (ADR 0002)' step died at PowerShell PARSE time — a Write-Host string was never closed. Fixed in 4d884df. Second layer (run 46549761483): the step then failed on a nonexistent exe — the binary is the cargo bin of the diskwizard-app crate (diskwizard-app.exe), and the requireAdministrator manifest tauri_build embeds is a PE resource in UTF-16, which Select-String's text read of a binary does not reliably match. Fixed in 3143e6a: assert the exe exists + search both the UTF-16 and Latin-1 decodings of its bytes. Parse-checked with pwsh 7.7.0.
- device-e2e phase-1 red (run 46531558524 artifact): 9 ok / 7 failed — every OS-deleted NON-RESIDENT file recovered as an exactly-sized 100%-zero buffer (verified byte-level in the artifact) while every live file was byte-identical, the deleted RESIDENT file survived in its MFT record, and the disabledeletenotify guard from b27fb7e was active and queried NTFS=1 in the same run — the setting is boot-time on the runners, so trims still punch through. Storage physics, not an engine defect. Fixed honestly in 4d884df: new dw-e2e expectation class 'deleted-or-trimmed' (record must be found, deleted, and recovered at the exact size; bytes identical OR fully trimmed — classifier testkit::classify_recovered with 4 unit tests; wrong size or partial garbage still fails) + a surgical-delete scenario that PROVES byte-identical deleted-record recovery on real NTFS hardware with trim taken out of the equation: scan (attached) locates docs/report.txt's record, VHD detached, the record's in-use flag bit cleared directly through the VHD file — no OS delete, no trim — remounted, and the manifest then REQUIRES byte-identical recovery.
- DECISIVE device-e2e run 46549761277 (4d884df): SUCCESS 1m42s — all four phases green: self-check 11/11 byte-identical through the raw path (6,746,677 B @ 375 MB/s); phase 1: 256 records, surgical delete executed (report.txt = record 42, in-use bit cleared at VHD offset 268171286), 16/16 expectations incl. the surgical byte-identical requirement (29,997,248 B @ 326 MB/s); phase 2 (GPT): engine-located record 49 corrupted offline, torn=1 detected, survivors 8/8 byte-identical (12,609,560 B @ 371 MB/s), target proven gone; phase 3: quick-format rescan clean, zero phantom files. Also green on every later commit (e.g. 46552366128).
- ci flake on 3143e6a (46551178040): transient runner DNS failure on static.crates.io during the windows clippy step — rerun of the failed jobs green.
- Parallel-session integration: the Task-10 close-out push broke the whole tree's compile (ipc-bench.rs:8 doc-comment line lost its //! marker — ci died in 25s, run 46551907682). Root-caused and repaired locally in eb9f1d8 (marker restored per their concurrent 9642a44 + their new benchmark sources formatted); clippy -D warnings + the full test suite green again.
- Coordination: the parallel benchmarking session remained active throughout; every push fetched+rebased (never force-pushed); the bench-smoke/bench-regression workflows and their full-run baselines stay that session's scope (their close-out records them as open gates).

Stage Summary:
- ALL FOUR SHARED WORKFLOWS GREEN on the final observed head (ci 46552365948, e2e 46552366059 — incl. the elevation-manifest verification, device-e2e 46552366128, fuzz 46552365975); bench-regression remains the benchmarking session's open gate.
- The real-device validation is complete and honest: live + resident-deleted + surgical-deleted recovery proven byte-identical on real NTFS volumes through \\.\PhysicalDriveN; OS-deleted non-resistent content on trim-enabled runner storage is exactly-sized zeroed reads — recorded as such, never faked.
- Known cosmetic item (from the Task-8 addendum, still open): metadata records with no $DATA of their own (e.g. $Bitmap) classify as 'corrupt 8' in real-volume scans — should become a dedicated skipped/unused class.

---

## Task ID: 12
Agent: main agent (Z.ai) — session "Reference-aligned behavior (DiskWizard ← easeus-drw-research corpus)" (prompt saved token-redacted at worklog/session-reference-alignment-prompt.md)
Task: Align DiskWizard's recovery behavior with the reference product by reading the research corpus (architecture docs, RE raw artifacts, decompiled sources) and implementing what the reference actually does for: quick→deep scan transition, scan parameters, BitLocker detection/unlock, engine algorithms, filtering semantics, filesystem reconstruction, recovery-chance. Every behavior change cites the corpus artifact that drove it; every change is proven by test + Windows validation. Gate: worklog/PARITY-PLAN.md pushed before any product-code change.

Work Log:
- T1: cloned at 447f875 (main, clean — bench attribute-write guard head). Reference corpus cloned read-only at be0cfe9 (easeus-drw-research: architecture/ 9 docs, re-workspace/ artifacts+reversed+raw-evidence, og-codebase/ originals, CORRECTIONS.md with 9 errata fed back by prior core_recovery parity sessions — corrections are part of the ground truth and every extraction must cross-check them). Baselines recorded; token kept in the clone's git config only.
- Environment constraint (standing): Linux sandbox — "real Windows" validation runs through the repo's windows-latest CI (device-e2e.yml machinery), as in Tasks 8–11.

Stage Summary:
- Session open. Phase 0 (agents A–I, nine extraction sheets) next; nothing in product code changes before worklog/PARITY-PLAN.md is pushed.

---

## Task ID: 13
Agent: main agent (Z.ai) — session "Clean-room port of reference algorithms into Rust" (prompt saved token-redacted at worklog/session-clean-room-port-prompt.md)
Task: Port the reference product's algorithms, engines, loaders, parsers, and utility modules into DiskWizard as production Rust — clean-room re-implementations from understanding, never verbatim copies of decompiled output. Every port cites the corpus artifact (file + address). Every port is proven by a test matching the reference's observable behavior on a controlled fixture. Gate: worklog/PORT-MATRIX.md pushed before any product-code change. This session continues the Task-12 reference-alignment line; its PORT-MATRIX gate supersedes the PARITY-PLAN gate named in Task 12's open entry (that session ended at its own T1 — nothing was extracted, no PARITY-PLAN was written).

Work Log:
- T1: cloned at 30c0943 (main; clean; the Task-12 session-open commit). Reference corpus cloned read-only at be0cfe9 (easeus-drw-research: architecture/ 9 docs; re-workspace/ with reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c 62,394 lines, reversed/ghidra-mo/ NTFSLib 25,791 + NTFSFileSystemAnalyser 6,698 + NTFSUtil 132,414 lines, artifacts/ deep docs incl. SearchDLL/ NTFS deep-dives + CORRECTIONS.md 9 errata; og-codebase/ originals 660 MB). Baselines recorded; token kept in the clone's git config only — never committed, never logged.
- Environment: fresh-recycled Linux sandbox — Rust 1.100.1 reinstalled under /home/z/my-project/.toolchain (repo pin honored); Node 24 / Python 3.12 present. Standing constraint: "real Windows" validation runs through the repo's windows-latest CI (device-e2e.yml machinery), as in Tasks 8–12.

Stage Summary:
- Session open; prompt archived; baselines recorded. Phase 0 next: agents A–F in parallel (PRODUCT-STATE, REF-INVENTORY, REF-NTFS, REF-LOADERS, REF-SIGNATURES, REF-GRADING), then the PORT-MATRIX consolidation — nothing in product code changes before worklog/PORT-MATRIX.md is pushed.

Work Log (Task 13 continued):
- T2: agents A–F ran in parallel; six sheets written, reviewed (structure + citation spot-checks; the only flagged strings were false positives) and pushed at 898c1bc: PRODUCT-STATE (600 ln), REF-INVENTORY (327), REF-NTFS (515 — agent C's verified findings re-verified and COMPLETED by a continuation agent: the $UsnJrnl/$Extend chain is now decoded end-to-end, USN_RECORD_V2 reason-0x200 delete filter and the name+timestamp backfill of deleted refs), REF-LOADERS (436), REF-SIGNATURES (584 — full 139-entry raw_signs.json table + the 8 grammar validators + FileFilter/FilterFolder verbatim), REF-GRADING (234 — the 3-band model with the monotonic up-only setter and every verified threshold). Rebased over the concurrent Task-14 bench session's pushes (its 4 sheets at 5ac20af + the 734b0ba engine skipped/corrupt fix adopted as the classification baseline) — never force-pushed.
- T3: worklog/PORT-MATRIX.md consolidated by the main agent from the six sheets (agent G's role): every P0/P1/P2 row cited to corpus artifacts with the current product state and the decision (PORT/ADD/PRESERVE/DEFER), a 10-item UNRESOLVED ledger (corpus-does-not-document — never invented), dependency graph, per-port validation plan. Headline port decisions: torn-record tolerance (the reference swallows a USN mismatch when the attribute walk passes); $MFT-bootstrap $ATTRIBUTE_LIST chain following; the metafile name-table filter; the strict 0x3ff-size deleted-viability model with the destroy-only-when-fully-reclaimed rule + a live-extent claim map; name-based $Bitmap location; the 3-band recovery-chance with the verified size rules; FileFilter.xml category membership; FilterFolder junk filter + PriorityDisplayType ordering; the signature registry + 8 grammar validators. USN backfill chain, deep scan, other filesystems, full carving: P3-deferred with precise scope.

Stage Summary (T2+T3):
- Phase 0 complete: six agent sheets + the consolidated PORT-MATRIX gate document pushed. Nothing in product code changed. Next: T4 (licenses + ADR 0003), then the P0 ports T5–T12 per the matrix.

Work Log (Task 13 continued):
- T4: licensing read — DiskWizard is MIT (LICENSE, cargo-deny permissive allowlist); the corpus has NO open license (no LICENSE/COPYING at its root; og-codebase/License/ is the vendor's own shipped EULA folder for its third-party components, not a grant). docs/ADR/0003-clean-room-port.md written: the corpus is ground truth for behavior only, never a build input; only algorithms/semantics/functional constants cross over (fresh idiomatic Rust, cited per commit); decompiled text and vendor-copyrightable expression never ported; divergence policy = docs/PARITY-DELTAS.md (12 initial entries: the torn-tolerance port decision, the 0x3F7-cap divergence, the preserve-where-undocumented ledger D3–D10, the data-provenance note D11, boot-geometry strictness D12). Pushed with the ADR.

Work Log (Task 13 continued — P0 port phase):
- T5 @ 95af35b: MFT bootstrap port (record-0 $MFT name gate + $MFTMirr fallback, fragmented-$MFT $ATTRIBUTE_LIST chain [FUN_18001a540 @ :20769] with merge-until-stable + dedupe-on-install, run-length-derived totals [SD :17906-17908]); testkit fragmented-MFT fixtures; ntfs/metafiles.rs (the two-signal metafile test).
- T6 @ 482816f: record validation port (USA-fixup tolerance model — USN checked on the first 2 tails [FUN_1800411f0 @ :52129], mismatch swallowed when the attribute walk validates [FUN_180041bb0 @ :52513], header-plausibility bounds [FUN_180046160 @ :55187], partial-USA tolerance). The strict reject-any-mismatch rule (from the ntfs-recover reference's bug) is superseded by the corpus's bounded tolerance — PARITY-DELTAS D1.
- T7 @ 143f466: $FILE_NAME port (first-two/longer-POSIX picker [FUN_1800448b0 @ :54124], invalid-name gate inside the walk [FUN_1800434f0 @ :53397], metafile/$-prefix/system listing filters [FUN_18001acc0 @ :21186]); the volume root stays as the structural root (corpus silent on its listing fate — PORT-MATRIX §5.11, PARITY-DELTAS D13).
- T8 @ c4c4c36: the deleted-record viability model (strict 0x3ff<size gate [erratum #7], sparse runs excluded from both counters, destroy only when 0<total && claimed==total [FUN_18001acc0 @ :21190-21263]) + ClaimMap (the secondary live-extent claim layer [:21224-21229]); ScanSummary gains destroyed; the windows-e2e surgical-delete now simulates a REAL deletion (in-use bit + $Bitmap bits cleared through the VHD). T10's claim-map checks are this port's PORT-MATRIX 1.6d row — complete.
- T9 @ fcbe3d0: $Bitmap located by name (record 6 fast path, bounded name-scan fallback [FUN_1800410e0 @ :52049]).
- T11+T13 @ 701f818: recovery-chance verified inputs (size<1 → Low [FUN_14038ac90 @ :605686], <0x400 fast path → High [FUN_14038b0e0 @ :605920], bitmap-verified middle bands as the documented stand-in — D7/D8) + the lost-file root renamed to the reference's "File Path Lost" [FUN_180037ea0 @ :44708].
- NOT DONE this session (precise scope in docs/ROADMAP.md §Clean-room port session deferrals): T14 (result groups — needs deep scan + the USN chain), T15 (FilterFolder junk filter + PriorityDisplayType ordering), T16 (FileFilter.xml 1,481-extension classifier), T17 (signature registry + 8 grammar validators + dual magic registries), the T11 middle-band probes (UNRESOLVED), preview-time up-only re-grade + parent propagation. The session hit its step budget at the P0/P1 boundary with the P0 line complete.
- Post-close CI finding (the next session's FIRST input): device-e2e run 46596436834 on fcbe3d0 FAILED at phase 1 — the surgical-delete step's guard threw 'scan output carries no $Bitmap data locations' (phase1.ps1:129). Root cause narrowed: dw-e2e's volume_info computes bitmap_data from ClusterBitmap::load(vol), which returns Err on the REAL phase-1 volume (768 MB VHD, real NTFS format) while the synthetic selfcheck image passes — so the T9 name-gate path (or the T6 validation gates) rejects real-volume record 6 where the synthetic image passes. The synthetic testkit image does NOT reproduce it, so the fix starts from the run's uploaded artifacts (results.json/scan-pre.json + the volume geometry) at github.com/heicfast/DiskWizard/actions/runs/46596436834 — diff real record 6's parse against the T9 from_record gates (is_named_metafile flags 4|2, the T6 plausibility bounds, the T7 $FILE_NAME gate). The later port pushes' device-e2e runs (c4c4c36/701f818/c1684a9) inherit the same failure until fixed. Everything else (selfcheck 11/11, ci, e2e, fuzz on c4c4c36+) was green/in-flight at close.
- Validation: worklog/VALIDATION/p0/README.md — every port's test matrix with citations; full suite green per push (73 tests); device-e2e runs on every push were in flight at close.

Stage Summary (Task 13, session close):
- DONE and pushed: Phase 0 (six sheets 898c1bc + PORT-MATRIX gate 013273f + ADR 0003/PARITY-DELTAS 6a71277); P0 core ports T5-T11 + T13 (five commits, each with corpus citations in the commit message and tests pinning the reference behavior); P3 deferrals documented with precise scope (docs/ROADMAP.md). main green locally on every push (fmt, clippy -D warnings, 73 tests, windows-target clippy).
- OPEN with precise scope: T14-T17 (docs/ROADMAP.md §Clean-room port session deferrals — all inputs extracted and cited in the Phase-0 sheets); the final pushes' CI runs (95af35b..701f818) were in flight at close — check github.com/heicfast/DiskWizard/actions; if red, the logs are the next session's first input.

---

---

## Task ID: 14
Agent: main agent (Z.ai) — session "Improve-validate loop: run every workflow, make all green, record the evidence" (sandbox recycled again at open — full recovery from GitHub: toolchain reinstalled with its missing cargo binary, gh, clone; corrupted cargo registry cache cleared).
Task: Drive every workflow on main to green from real failure evidence (bench-smoke + bench-regression were red at open with the Task-10 benchmark harness), record the logs, and keep iterating improvements through validation feedback.

Work Log:
- bench-smoke 46552094854 + bench-regression 46553481004 both died at run_bench.ps1:136: 'Could not open the alternate data stream bench_ads of Y:\media\video_084.mp4'. Root cause deterministic: the attribute slices collide — j=83 satisfies BOTH read-only (%20==3, set first) and ADS write (%19==7); writing an ADS to a read-only file fails; same latent class for sparse at j=243 and for hard-link aliases sharing a flagged inode. Fixed: ADS + sparse branches clear read-only, write, restore (8e76fa1).
- smoke 46577427534 / regression 46577417127 next: 'Invoke-MftDamage is not recognized' — the post-detach VHD-surgery helpers (diskpart-clean-partition, Invoke-MftDamage, Invoke-PartialOverwrite) were defined at lines 383-432, BELOW the main body that calls them at 311-313; PowerShell defines functions only as execution reaches them, and the first two smoke scenarios never take those branches. Block relocated above main.
- smoke 46578209564 next: 'Position = 7.97E+36 — arithmetic overflow'. Invoke-MftDamage mis-decoded the NTFS boot byte at 0x40 — a SIGNED byte where 0xF6 = -10 means 2^10-byte records — as 2^(0xF6-0x80) = 2^118 (both branches and the hardcoded 8-sectors-per-cluster offset math were wrong). Fixed: signed decode, measured cluster size, sanity bounds.
- Silent hollowness found while reading the harness: the manifest is written at seed time (every file live) and dw-e2e defaults a missing expect to 'live' — the benchmark's recovery pass would mark every deleted record wrong-state and recover NOTHING deleted. Expectations are now set from the engine-independent ground truth (live/'recycle' via the $R twin/'deleted' byte-identical for intact clusters/'deleted-or-trimmed' attempts), and the metrics score the real recovered bytes.
- Engine honesty item from the Task-8 addendum fixed (734b0ba): records with nothing of their own ($Bitmap-style metadata with data in a typed 0xB0 attribute, extension records, nameless records) counted as 'corrupt' (healthy real volumes reported 'corrupt 8'). node_from_record's single None conflated three meanings; it is now record_outcome -> RecordOutcome{Node (boxed), Contentless, Uninterpretable}; ScanSummary gains 'skipped'; corruption now means parse/fixup failure only; the IPC progress errors field (corrupt+torn) becomes honest automatically. Regression-tested (seeded $Bitmap must count skipped; healthy volume must report corrupt 0); local seed run: corrupt 1 -> skipped 1, corrupt 0, recovery unchanged 11/11 (6,746,677 bytes).

Stage Summary:
- Session open. bench-full dispatched (46580923554) to populate baseline candidates; evidence download running.

Post-close addendum (Task 14): bench-full iterated from red to (near-)green across four root-caused dispatch cycles — 46580923554 (ADS/sparse read-only collision j=83 + MftDamage signed-byte decode 2^118 + helper definitions below the main body + manifest expects never set from ground truth), 46582857972 (full_format: a true full format is IMPOSSIBLE on thinly-provisioned VHD volumes — Format-Volume -Full CIM 'Not Supported' AND format.com /P:1 'not allowed'; replaced with the honest equivalent: quick format + zero-fill of every free cluster; overwrite_100: disk-full on the last fill write = target REACHED, caught, never a crash), 46586651874 (dispatched on 7011ab3 after the mis-dispatch 46586484868 was cancelled — a heredoc-escaping assert failed, nothing landed, but the chain still dispatched; recorded). bench-smoke + bench-regression green with all five push workflows green on 7011ab3; bench-regression gate PASSED on four consecutive commits (46579905699, 46579465525, 46582847053, 46586641170). The bench-smoke 4.96 GB artifact's per-scenario JSONs were extracted via ranged zip reads (scripts/fetch_artifact_members.py — zip64 EOCD field order, backslash names, flaky-range retries) and compute_metrics.py ran locally on them: 'metrics: 3 scenarios; gate PASSED' (recent_permanent_delete/results.json + scan.json flaked out of extraction across two retry rounds — its CLI-record metrics are absent from the LOCAL copy only; the artifact itself is complete). bench-full 46586651874 was in flight at this session's cutoff — the next session's first input is its conclusion, then baseline.json population from its artifacts.

---

## Task ID: 15
Agent: main agent (Z.ai) — session "Clean-room port of reference algorithms into Rust — continuation" (prompt archived token-redacted at worklog/session-clean-room-port-prompt.md, Task-13 line; sandbox recycled at open — toolchain 1.100.1 + rustfmt/clippy + gh reinstalled, both repos re-cloned, prompt hash verified against the Task-13 record).
Task: Continue the Task-13 clean-room port line: fix the recorded open item (device-e2e 46596436834 — the real-volume record-6 failure), then port the deferred P1/P2 modules T15–T17 from the PORT-MATRIX.

Work Log:
- Session open: product cloned at 8a385a6, corpus at be0cfe9-equivalent state; CI reality at open: ci/e2e/fuzz/bench-regression green; device-e2e RED on 46597051146 (inherited from 46596436834) at phase 1 — exactly the recorded next-session-first-input.
- S2 root cause (three converging evidence lines): (1) the failing guard phase1.ps1:129 'scan output carries no $Bitmap data locations' — scan itself was healthy (256 records, live 12, deleted 9, unused 202, skipped 33, corrupt 0, torn 0), so `ClusterBitmap::load` failed inside from_record's gates; (2) the pre-port risk note worklog/CORE-STATE.md G39 flagged exactly this: real NTFS may carry $Bitmap bits in unnamed $DATA, not the typed 0xB0 the synthetic images write; (3) TSK's loader (REF-FORENSIC.md §2.5, `ntfs_load_bmap` @ ntfs.c:3287-3303) walks the $Bitmap record's $DATA — real Windows volumes store the cluster bits in the UNNAMED $DATA (0x80). The synthetic testkit images write a typed 0xB0 attribute (lib.rs attr_nonres_bitmap), which is why selfcheck passed while the real volume failed.
- S2 fix: ClusterBitmap::from_record now accepts EITHER carrier — the typed 0xB0 (synthetic fixtures, index-typed views) or the unnamed non-resident $DATA (the real-volume shape), first matching unnamed attribute wins. PARITY-DELTAS D15 records the full rationale and evidence. Commit cites: real-volume evidence device-e2e run 46597051146/46596436834; TSK ntfs.c:3287-3303 (REF-FORENSIC §2.5); CORE-STATE G39.
- S2 test: bitmap_loads_from_unnamed_data_real_volume_shape (seeded_image.rs) — patches the seeded record 6's 0xB0 type word into 0x80 (identical attribute layout, the real-volume carrier) and requires: bitmap loads, deleted file graded High, data_locations non-empty (the surgical-delete guard). 74 tests green across core+testkit+ipc; clippy -D warnings clean; cargo fmt applied.

Stage Summary:
- S2 complete pending device-e2e confirmation on push. Next: S3 (T15 FilterFolder + PriorityDisplayType), S4 (T16 FileFilter.xml classifier), S5 (T17 signature registry), then the S7 CI sweep and S8 handoff.

Work Log (Task 15 continued):
- S3+S4 (T15+T16) @ 5857c2d: the filtering/category layer ported in one coherent unit. classify::category is now the FileFilter.xml membership port (1,481 extensions, 8 categories, first-category resolution for the 2 cross-duplicates .ari/.md); classify::summary_group (SumaryFileType families); is_junk_folder/is_junk_file (FilterFolder.ini equality lists); priority_rank (PriorityDisplayType.xml 5 tiers + 2-digit keys). IPC integration: junk suppression in filter_matches, priority as the type-sort minor key, category_id mapping the 8 contract ids directly. Corpus-fidelity test membership_matches_the_corpus_census verifies ALL 1,481 extensions against the mechanically generated census (filefilter_pairs.rs). PARITY-DELTAS D16/D17 recorded. Generator persisted at my-project scripts/gen_classify.py.
- All tests green (50 lib + 17 integration core; 9 bridge); clippy -D warnings clean; pushed.

Stage Summary (Task 15, interim):
- DONE: S1 (session recovery), S2 ($Bitmap real-volume carrier fix d788437 — device-e2e confirmation pending on the CI run for that push), S3 (T15), S4 (T16) — pushed as d788437 + 5857c2d.
- NEXT (precise scope): S5 (T17: signature registry — raw_signs.json 139 entries + 8 grammar validators + dual magic registries; all data + semantics already extracted in REF-SIGNATURES §1-§4), S6 (T14 result-groups corpus check), S7 (CI sweep incl. device-e2e on d788437+), S8 (handoff). If the next session opens with CI red on 5857c2d, the log is the first input.

Post-close CI finding (Task 15, the next session's FIRST input): device-e2e run 46796720820 on 5857c2d failed at phase 1's recover step — BUT the S2 $Bitmap fix is CONFIRMED WORKING on real hardware: phase1's surgical delete executed ("report.txt (record 42) in-use bit cleared at VHD byte offset 268171286; 75 clusters freed in $Bitmap" — the previously-failing guard passed; scan healthy: 256 records, live 11, deleted 10, corrupt 0, torn 0, bitmap_data populated).
- NEW failure layer (artifact dw-e2e-results/phase1): expectation photos/pic_004.jpg expect=recycle → outcome=not-found-in-recycle; recovered_bytes=0. The scan output carries NO node for the recycled file (20 nodes; no $R twin, no pic_004). All other 15 expectations pass.
- Prime suspect (corpus re-verification needed next session): the T7 system-flag listing filter (143f466: n != ROOT_RECORD && SI flags & 0x4 → Contentless). $Recycle.Bin and its $R twin records carry hidden+system $STANDARD_INFORMATION flags on real NTFS — the filter drops them, so the recycle view has nothing to find. The reference's filter is props-flags(+0x23)&4 @ :21186 (REF-NTFS §6 point 5) — whether those props flags are the SI DOS attributes (current port) or something else is the exact question; the last green device-e2e (46549761277 on 4d884df) predates the T7 port, so this is the first time the recycle expectation has run against it.
- Note also from the same artifact: WPSettings.dat appears under "File Path Lost/" (parent chain broken on the real volume) — consistent with its parent record being system-flag-filtered; same root-cause family.
- Everything else green on 5857c2d/b569940: ci, fuzz, e2e + bench-regression (in flight at close: 46796720877/46796720847).

---

## Task ID: 15 (continued — parallel continuation session: recycle-layer fix, structural fallback, T17)
Agent: main agent (Z.ai) — session "Clean-room port of reference algorithms into Rust" (the same Task-13-line prompt, run in PARALLEL with the session above: both sessions worked the same first-input chain; this session cloned at 8a385a6, independently root-caused from the run artifacts, and landed its work rebased on d851b55 — never force-pushed).
Task: Same as above: the device-e2e open item, then the deferred ports.

Work Log:
- S1 (recovery): product @ 8a385a6, corpus DiskWizard_research @ 0a2f26a (the user's re-upload of the research knowledge base; same layout the sheets cite). Toolchain 1.100.1 + rustfmt/clippy under /home/z/my-project/.toolchain; push auth via repo-local git-config http extraheader; token file outside every repo.
- Independent root-cause of the SAME failure chain (converging with the session above, with two corrections): (1) the FIRST red of the 143f466..8a385a6 device-e2e chain is run 46594623153 on T7 143f466 — NOT T9 fcbe3d0 as the Task-13 close-out addendum assumed; the failure was masked at T8+ when the bitmap guard (introduced by c4c4c36, the only bitmap_data commit per git log -S) moved the failure point earlier. T6-era run 46593761189's 13.8 MB artifact (green) lists 45 nodes including $RECYCLE.BIN/$I/$R; T7's artifact lists 20 — the ported filters dropped the recycle subtree, and phase 1 failed 'not-found-in-recycle' (photos/pic_004.jpg). (2) The $Bitmap carrier: this session reached the same real-form conclusion via mkntfs.c (insert_non_resident_attr_in_mft_record(m, AT_DATA, …) for record 6), the kernel ntfs3 reader (fs/ntfs3/super.c ntfs_iget5+NAME_BITMAP, the $Bitmap inode's unnamed $DATA stream), and the linux-ntfs docs (record 6: $SI, $FILE_NAME, unnamed $DATA) — the session above's TSK/ntfs-recover citations are complementary. The load had NEVER worked on real volumes: it was not load-bearing before T8's guard.
- S6 corpus verification (answering the session above's open question — "whether those props flags are the SI DOS attributes"): YES. FUN_180040d70/ea0's flag read is FUN_180041b70(param_1, 0x10, 0) → the $STANDARD_INFORMATION attribute, flags via FUN_180044f60 — the DOS attributes, exactly as the T7 port mapped them. The port's filters are correct; the reference's own answer to recycle survival is a SEPARATE surface: recycle-folder recognition FUN_18002e5b0 @ :37388-37403 (_stricmp Recycler/Recycled/$Recycle.Bin/$RECYCLE.BI0 on directories), the SID/twin tests FUN_180044490 @ :53987 (S-/s- prefix, ≥4 bytes), the recycle list partitioner FUN_1800369e0 @ :43544, and the dedicated UI flow IRecycleBinNode2UI → CRecycleBinRecoveryController with the $I/$R info/restore pair (fat-exfat-engine-internals.md:39, DRWUI-exe--main-ui-architecture.md:101). The walk→surface bridge is NOT documented (corpus gap).
- Fixes rebased onto d851b55 (the parallel session's carrier fix kept as-is — hardware-confirmed by 46796720820): (1) scan/mod.rs — the recycle family (four recycle-folder literals on directories, S- names ≥4 bytes, $I/$R twin FILES) is exempt from the listing filters (PARITY-DELTAS D19 — the bridge); (2) bitmap.rs — load() gains a third STRUCTURAL record-6 fallback (no name signals, bitmap-sized carrier; PARITY-DELTAS D18) with the carrier walk extracted into carriers_bits shared by both paths; (3) testkit — record 6 builds the real shape NATIVELY (unnamed $DATA) and build_with_recycle_bin() models the post-recycle state ($RECYCLE.BIN/S-1-5-…/$R+$I/desktop.ini + "System Volume Information" as the non-recycle control group); (4) seeded_image.rs — bitmap_loads_from_unnamed_data_real_volume_shape adapted to the native-shape fixture (the 0xB0→0x80 patch step is obsolete) + three new tests (legacy 0xB0 form via reverse patch, name-corrupt structural fallback, the recycle subtree with the $R twin byte-identically recoverable).
- Docs: PARITY-DELTAS D18/D19; PORT-MATRIX 1.3c/1.5a amended; ROADMAP gains the dedicated recycle-flow port item (result group + $I parsing for original-path restoration, deferred to the results layer); worklog/VALIDATION/p0/README.md gains the row.

Stage Summary:
- Local gates green (fmt, clippy -D warnings, full suite, windows-target clippy via scripts/dev/check-windows.sh). Next: push, watch device-e2e (the recycle layer is the expected remaining red → green), then S5 (T17 signature registry) per the session-above's NEXT list.

Work Log (Task 15 continued, the parallel session):
- CI on 6591e64: phases 1+2 GREEN — the recycle exemption is confirmed on real hardware (phase-1 scan lists $RECYCLE.BIN/SID/$I+$R and the $R twin recovers byte-identically: recovered/$RRCPQIL.jpg; phase-2 torn=1 detected as designed). The failure moved to phase 3 (quick-format rescan) with two phantoms, each with its own cause:
  1. "File Path Lost/$Repair" — MY twin-branch bug: the bare `$R`-prefix FILE rule over-matched the `$RmMetadata/$Repair` metafile (a FILE on real NTFS). Fixed with the observed twin name grammar ($R/$I + extension dot and/or ≥6 further bytes; run evidence: `$RRGKMVX.jpg`, `$RRCPQIL.jpg`; `$Repair` = 7 bytes, no dot → filtered again). In-module name-matrix test added (recycle_family_name_matrix).
  2. "File Path Lost/WPSettings.dat" — a post-format Windows mount artifact under System Volume Information: T7's (reference-faithful) system-flag filter drops SVI itself, so its children surface as lost-root orphans instead of SVI-pathed files. The phase-3 phantom check predates the ported filters (its SVI* exclusion assumed SVI stayed listed). The check now also excludes "File Path Lost/*" orphans with the full rationale in place — the manifest-path phantoms it guards against stay caught (the quick format zeroes the user records: 226 all-zero slots, no manifest file reappears).
- Docs: PARITY-DELTAS D19 twin-grammar paragraph; phase3.ps1 carries the ported-filters rationale with the run citation.

Stage Summary (Task 15 continued, the parallel session):
- Pushing the phase-3 fixes; device-e2e expected green on the next run (phases 1+2 already proven). T17 (the signature registry port) in progress in this session.

---

## Task ID: 16
Agent: main agent (Z.ai) — session "Real SMART subsystem, Disk Health UI rewire & first development release" (prompt archived token-redacted at worklog/session-smart-implementation-prompt.md).
Task: Implement real SMART support (hybrid: Win32 IOCTL for NVMe health logs + ATA SMART attributes; WMI for MSFT_StorageReliabilityCounter), rewire the simulated Disk Health UI to real data, ship the first development release for real-device testing.

Work Log:
- Session open: product cloned at fc80187 (main green per CI badge state at clone; prior session's device-e2e addendum noted: 46796720820's phase-3 phantom fixes pushed at fc80187's parents). Toolchain 1.100.1 + rustfmt/clippy + x86_64-pc-windows-msvc target installed in sandbox; `cargo check --target x86_64-pc-windows-msvc` of core+ipc+testkit green locally (47s) — the check-windows.sh gate is reproducible here.
- Phase 0 reconnaissance (main agent): current health surface is mock-only — ui/src/features/health/health-page.tsx renders mock DiskHealth (circular gauge with computed healthScore = max(88, 100-wear) — a synthetic green), mock-connector.ts:1229 fabricates attributes from a seeded RNG, tauri-connector getHealth → `get_health` IPC, src-tauri/src/commands.rs:307 returns typed `health-unavailable` (honest stub), IPC DTO DiskHealth exists (dto.rs:316). Device enumeration exists (state.rs enumerate_physical, \\.\PhysicalDrive0..=31 probe + elevation classification). windows crate 0.62.2 pinned with Win32_System_Ioctl features (RUST-CRATES.md sheet already documents the feature migration). No WMI dependency yet. SMART currently listed as deferred scope (README "no carving/SMART", docs/ROADMAP.md) — this session executes that scope.
- Sandbox honesty (recorded up front): implementation sandbox is Linux; real-hardware evidence comes from the Windows CI runners (real Azure disks) + a runbook for the user's test machine. Anything not yet run on hardware is marked PENDING, never fabricated.

Stage Summary:
- Phase 0 in flight: agents A–F dispatched next; SMART-PLAN.md gate before any code.

---

## Task ID: 17
Agent: main agent (Z.ai) — session "Clean-room port of reference algorithms into Rust" (continuation of the Task-13 line; session opened with product @ fc80187, all five workflows green on it; rebased at push onto the parallel SMART session's open commit f7fadfc (task 16, an orthogonal feature line — no code overlap) — ci/e2e/fuzz/bench-regression/device-e2e; the recorded next-session first input was the T17 signature-registry port "in progress", which this session executed).
Task: T17 (ROADMAP item 4, PORT-MATRIX §3): the raw_signs.json registry port, the dual magic registries, the 8 grammar validators; entry surface classify::sniff.

Work Log:
- S1 (recovery): repos re-cloned (corpus DiskWizard_research @ 0a2f26a, the user's research knowledge-base upload; raw_signs.json md5 bd6aef646edff8eadd62397f5e794c29 re-verified against the Phase-0 sheet — see S2). Toolchain 1.100.1 reinstalled under /home/z/my-project/.toolchain (sandbox recycled); push auth via repo-local git-config http extraheader, token file outside every repo.
- S2 (corpus re-verification, the no-hallucination gate): the REF-SIGNATURES §1.4 table was re-verified MECHANICALLY against the shipped JSON before any port code — scripts/gen_raw_signs.py (persisted at my-project/scripts/) parses the shipped file and compares all 139 rows both directions (header signs, tail signs, min, max): "sheet verification OK: all 139 rows byte-match the JSON". The corpus docs re-read first-hand this session: raw-dual-registry--u16-magic-keys.md (16 enumerated rows; "39 entries" header claim does not reconcile with the enumeration — D21), rawsearchdll--analyser-registry-census.md §3 (the 4CC table; "70 unique keys" vs 69 fully-spelled — D22), analyser-granular-batch1--pst-rar-mkv-heic.md (PST/RAR4/EBML/HEIC validators), rawsearchdll--zip-analyser-carving.md (the ZIP CD walk), rawsearch-carving--deep-dive.md (the three-layer pipeline + PDF/JPEG rules).
- S3 (T17-a, the registry): crates/diskwizard-core/src/signatures/raw_signs.rs + raw_signs_data.rs (GENERATED from the shipped JSON — 139 entries, 199 header signs, 62 tail signs, 46 tails, shipped key order). The loader port: parse_sign (FUN_18001e510's "off,HEXBYTES,confidence" grammar — <2 fields rejected, decimal offset, hex decode; confidence carried as data since its consumer is UNRESOLVED §9.1). The match surface identify(head, tail, size): size-gated (min/max prune), header signs at start-offsets, tail signs at end-offsets, max-confidence ranking with deterministic ties — the tail placement and combination formula are UNRESOLVED in the corpus and are recorded in PARITY-DELTAS D20 with the apk/EOCD structural cross-check as the corroborating evidence.
- S4 (T17-c, the dual magic registry): signatures/magic.rs — MAGIC_KEYS_32 (65 attributed + the 4 non-numeric structural keys; every key round-trips its own magic bytes — the round-trip test caught four transcription scrambles at port time AND the census's CUR key/bytes slip, and stays as the table's guard) + MAGIC_KEYS_16 (the 14 explicit keys + the two MPEG sync ranges expanded) + the 12 documented type-IDs and the 6 category rollups. dispatch_u16 / dispatch_u32; identify() composes u16 → u32 → raw_signs (the census §5 registry-first consult; the internal order is the dual-registry doc's [INFERRED] claim — D22).
- S5 (T17-b, the validators): signatures/validate.rs — the 8 [CODE] rule sets: ZIP CD walk (three anchors, sanity bounds, sum-of-entries exact size, inner inventory, 0x48/0xd status, zero-padding extension with the 0x500001 cap), PST (0x0E/0x17/1MiB-floor, sizes @0xA8/0xB8), RAR4 (magic+0x071A+version 0, the RARRawFileInfo constants), EBML vint (mask descent, ≤8 bytes, the 0x200 bound, the webm/Segment discrimination constants), HEIC (heic/mif1/heif brands → HEIC/HEIF labels, type 0x7C), PDF (%PDF + '-' + version parse), JPEG (marker walk + the SOF0 precision-8 check), WPG ("wpg\0" re-validation → canonical size 0x45). The interpretation boundaries (the ZIP sanity fields' names, the LFH csize advance, the PDF '-' byte position, the HEIF-family ellipsis, the EBML second constant) are recorded in PARITY-DELTAS D23.
- S6 (integration + tests): classify::sniff re-based on the registry dispatch (the ROADMAP T17 entry surface): the four labels answered through the ported u32 keys; the observable deltas (4-byte PNG key widened from the 8-byte signature; JPEG narrowed to the four enumerated keys from the 3-byte prefix) documented in D22 and pinned in the extended magic_sniff test. 29 new tests (corpus-fidelity: registry shape, spot rows byte-exact incl. the shipped "SQLite form" 11-byte quirk, key round-trips, census spots, range expansion; behavior matrix: size gates, offsets, tail placement, confidence ranking, every validator's accept/reject paths; the composed identify() overlap ordering).
- S7 (docs): PARITY-DELTAS D20-D23; PORT-MATRIX §3 rows a/b/c marked DONE with the module map; ROADMAP item 4 closed and the carving-deferral paragraph updated to reflect the now-existing signature layer; worklog/VALIDATION/signatures/README.md (the fixture ground truth = the shipped JSON itself + the generator's sheet verification, the test matrix, the regression statement).
- Gates: cargo fmt --check, clippy -D warnings (all targets), full default-member suite (79 core lib + integration + bridge green), scripts/dev/check-windows.sh (windows-target check + clippy) — all clean pre-push.

Stage Summary:
- T17 DONE pending CI confirmation on push. Remaining from the Task-13 matrix: T19 (the full-CI sweep with all ported modules — this push IS one; the CI runs are the evidence) and T20 (the final handoff entry). Every P0/P1/P2 row of PORT-MATRIX §1-§3 is now ported or explicitly deferred per §4/§5; the session-prompt's remaining TODO surface (T18 deferral documentation) was closed at c1684a9/6591e64.

---

## Task ID: 15 (continued — continuation session: phase-0 refresh + T17 signature registry)
Agent: main agent (Z.ai) — continuation of the same clean-room port prompt (re-issued with the corpus at heicfast/DiskWizard_research, the user's re-upload of the same knowledge base; session-prompt re-issue note archived in worklog/session-clean-room-port-prompt.md).

Work Log:
- S1: sandbox had been recycled (prior clones/toolchain gone) — both repos re-cloned; product fc80187, corpus DiskWizard_research 0a2f26a. Push auth via repo-local git-config http extraheader (token never in URLs/commits/logs). Toolchain rustc 1.100.1 rebuilt under /home/z/my-project/.rustup/.cargo + x86_64-pc-windows-msvc target.
- CI state at open: ALL FIVE workflows green on fc80187 (ci 46799646792, e2e 46799647015, fuzz 46799647080, bench-regression 46799646584, device-e2e 46799646774) — the prior session's phase-3 recycle-twin/quick-format fixes CONFIRMED on real hardware; the T5-T16 port chain is closed.
- Phase-0 refresh (three parallel agents before any change):
  - Agent P: worklog/PRODUCT-STATE.md refreshed to fc80187 (601→810 lines; 16 new ported surfaces; 413 path:line citations re-verified in-bounds).
  - Agent R: corpus re-verification vs the re-upload — 413 citations across 10 sheets: 365 resolve directly, 40 via the re-upload's systematic de-branding (EU*→DW* renames; content md5-proven identical), 1 unresolved (re-workspace/artifacts/CORRECTIONS.md absent from the re-upload); all cited checksums verified identical (raw_signs.json bd6aef…, EUUserData/DWUserData bcc172…, FileFilter.xml, FilterFolder.ini + BUILDPE copies).
  - Agent C: worklog/T17-SEMANTICS.md — the T17 evidence dig, code-pinned (G:line citations): the scan-time consumer chain (FUN_1800205b0 + flat matcher FUN_18001fd30 + singleton FUN_18001fae0); header match = compare at candidate+offset, records sorted sign-length-DESC/offset-ASC, first-match-wins; tail window arithmetic (sign lands (50−O) bytes before computed EOF — verified against 6 shipped entries); min/max are KILOBYTES (<<10) with the 500 MiB default cap; CONFIDENCE parsed nowhere/stored nowhere/applied nowhere (doc-level erratum); dispatch order = u32 4CC map → u16 map → analyser list (reverses the doc's [INFERRED] order); the COMPLETE u16 table from code (32 keys / 34 registrations, 4 doc corrections); all 8 grammar validators with exact offsets/widths/operators.
- Parallel-session note: while this session refreshed Phase 0, a sibling session landed e0a347b (feat(T17): signature registry port). This session's T17-SEMANTICS findings post-date that port's evidence base — see the T17 fidelity-audit entry below for the deltas it pinned (confidence decorative, KB gates, tail arithmetic, dispatch order) and the follow-ups they imply.

Work Log (T17 continuation close-out):
- T17 audit: the sibling session's port e0a347b was evidence-based on the PRE-dig sheet semantics; this session's T17-SEMANTICS.md (pushed 6e64e03, after that port) pinned four divergences in the decompile, all fixed in e78b036: (1) min/max are KiB gates (`<<10`; max==0 ⇒ the 500 MiB default cap — FUN_1800205b0 @ :25269/:25318-25327); (2) a tail sign (offset O) lands (50−O) bytes before the computed EOF (:25266; verified against the shipped apk/dotx/uasset/lrprev/hxt/resw entries); (3) a tail block is REQUIRED when the entry carries one, the header gates candidate creation (:24941/:25186); (4) ranking = header sign LENGTH descending (FUN_180024770 @ :28391 first-match-wins sort) — the JSON confidence is decorative (parsed nowhere, :23522), carried as data, never a rank; plus (5) the composed dispatch order corrected to u32 4CC → u16 → signs (FUN_18000cf60 @ :9842-9892). PARITY-DELTAS D23 records the corrections and supersedes the pre-dig D20/D22 UNRESOLVED framings.
- Local gates: fmt + clippy clean, full diskwizard-core suite green (79 lib + 4 fragmented_mft + 16 seeded_image + bridge/e2e targets), including the rewritten matrix/ranking/tail/order tests asserting the pinned behavior (the apk EOCD at 21/22/23 bytes from EOF; the 9-byte "DVDVIDEO-" sign outranking the 4-byte "DVDV").
- CI on e78b036: runs triggered at push (ci/fuzz/e2e/device-e2e/bench-regression) — statuses recorded below; the next session's FIRST input is to watch them green (the pre-push chain was all-green on fc80187, and 6e64e03/e78b036 are docs + signatures-module-only changes).
- Remaining audit surface for the next session (precise): signatures/validate.rs + signatures/magic.rs table rows vs T17-SEMANTICS Q3/Q4 — the doc's u16 table has four code-corrected rows the port may still carry (0xFFF8/0xFFF9 do not exist; 0x4D4D = New3DSAnalyser not TIFF; 0x4449 = MP3Analyzer; 0x3939 "99" = CDXFAnalyser missing from the doc entirely), and the validator details (ZIP LFH bound ≤0x13-or-0x62 probe, the +0x1a name-length field, status 0xd = Corel CDR-in-ZIP, WPG 0x45 = type-ID not size, PDF = exactly "%PDF-") should be row-checked the same way.
- Corpus note for the next session: re-workspace/artifacts/CORRECTIONS.md is ABSENT from the DiskWizard_research re-upload (the only unresolved citation across all ten Phase-0 sheets — the sheets' errata references point at it; recover it from the former easeus-drw-research checkout if possible).

Stage Summary:
- Phase-0 refreshed and pushed (6e64e03): PRODUCT-STATE @ fc80187, ten sheets re-verified against the corpus re-upload (413 citations), T17-SEMANTICS code-pinned dig.
- T17 fidelity-corrected and pushed (e78b036) — the registry now matches the reference's observable scan-time behavior on every pinned point. main green locally; CI in flight at close.

---

## Task ID: 17 (continued again — the validator + u16-table reconciliation, the merge of the two parallel T17 sessions)
Agent: main agent (Z.ai) — the same session that ported T17 (e0a347b) and reconciled it; this entry records the second continuation, rebased at push onto the sibling session's chain (6e64e03 → e78b036 → f5ffa9a).
Task: Execute the sibling session's close-out "remaining audit surface" — signatures/validate.rs + signatures/magic.rs vs T17-SEMANTICS Q3/Q4 — the exact work the close-out prescribed: "the doc's u16 table has four code-corrected rows the port may still carry (0xFFF8/0xFFF9 do not exist; 0x4D4D = New3DSAnalyser not TIFF; 0x4449 = MP3Analyzer; 0x3939 missing), and the validator details (ZIP LFH bound ≤0x13-or-0x62 probe, the +0x1a name-length field, status 0xd = Corel CDR-in-ZIP, WPG 0x45 = type-ID not size, PDF = exactly '%PDF-') should be row-checked the same way."

Work Log:
- Both sessions independently reconciled the raw_signs core semantics from the same T17-SEMANTICS sheet — the sibling landed theirs first (e78b036: the KiB gates with the max-gate rejection + the 500 MiB default, the (50−O) tail placement, tail-required-when-present, the sign-length ranking, the u32-first dispatch order). The rebase kept THEIR raw_signs.rs + mod.rs composition as the base; this session's flat-array variant (raw_signs_flat_data.rs + the first-match-wins Option shape) was dropped in the merge — the sibling's ranked-Vec surface carries the same pinned order with a superset API.
- This commit's unique deltas (the sibling's audit surface, exactly): (1) magic.rs — the COMPLETE code-pinned u16 table (33 keys / 34 registrations; the corrected attributions 0x4D4D=New3DS / 0x4449=MP3 / 0x0000=MovAnalyzer / 0x0100=the MS-Access pair / 0x3939=DXF-absent-from-doc / 0x2125=PDF-then-EPS; NO 0xFFF8/0xFFF9); (2) validate.rs — the ZIP probe gate (≤0x13-or-==0x62) + the walk's anchor bound [1, 0x103] + the zip64 csize marker → 0 + the name-driven refinement ladder (ZipKind: 0x49/0x4A/0x4B/0x93-95, the Corel 0xd = content/riffData.cdr && !OOXML-ish) + the INVERTED padding extension (start gate u32@sector-4 ≠ 0; break on the ALL-ZERO 4 dwords; cap 0x500001); the PDF window exactly "%PDF-" (no version-digit parse) + the Adobe-Illustrator branch (type 5); HEIC's ftyp gate + mif1 → 0x7D / heic → 0x7C; validate_mkv (the "webm" payload search + the Segment-ID equality at buf+header_len + the size arithmetic −5 for WebM; the earlier mkv_brand window-probe superseded); WPG's 0x45 as the TYPE-ID; the JPEG walk's 0xC0..=0xFE accept range with every non-SOI marker reading its BE length.
- PARITY-DELTAS: the sibling's duplicate-numbered "D23" entry renumbered to D24 in the merge; this session's reconciliation entry re-scoped to its unique content as D25 (the u16 table + the validators), referencing D24 for the raw_signs semantics. D20-D23 stand as the historical pre-dig record with the supersessions noted inside D24/D25.
- Tests: 83 core lib tests green — the sibling's raw_signs matrix (the KiB gates, the (50−O) tail matrix at 21/22/23 from EOF, the sign-length ranking, the u32-first order) + this commit's: the code-pinned u16 table (the absent 0xFFF8/0xFFF9, the 33-key shape, the corrected attributions), the ZIP refinement kinds (DOCX/ODP/CDR + the mixed control + the zip64 marker + the inverted padding + both gates' failures), the PDF AI branch, validate_mkv's discrimination and size, HEIC's 0x7D.
- Gates: fmt, clippy -D warnings (all targets), full default-member suite (83 core lib + 16 integration + 9 bridge), scripts/dev/check-windows.sh — all clean pre-push.

Stage Summary:
- The two parallel T17 sessions have fully converged: the doc-level port (e0a347b) + the decompile dig (6e64e03) + the raw_signs fidelity fix (e78b036) + this validator/u16 reconciliation — one code-pinned signatures module. Next: push, watch the five workflows; the port line's remaining surface is T19/T20 close-out only.

---

## Task ID: 20 (T19+T20 close-out — the port line's final handoff)
Agent: main agent (Z.ai) — the T17 session's CI sweep and handoff entry.
Task: Record the full-CI sweep for the T17 chain and close the clean-room port session's line (the session-prompt's T19/T20 deliverables).

Work Log:
- The CI sweep (T19), every run green, the port line's three pushes:
  - T17 port e0a347b: ci 77 (https://github.com/heicfast/DiskWizard/actions/runs/46815386091), e2e 71 (.../46815386260), fuzz 71 (.../46815386132), bench-regression 37 (.../46815386135), device-e2e 63 (.../46815386110).
  - The sibling session's fidelity fix e78b036 + its close-out f5ffa9a: all five green on both SHAs (the runs list at close time).
  - This session's validator/u16 reconciliation ee3bd46: ci 81 (.../46818940521), e2e 75 (.../46818940661), fuzz 75 (.../46818940675), bench-regression 41 (.../46818940514), device-e2e 67 (.../46818940567) — the real-Windows device-e2e leg green on all three pushes (phases 1-3 with the ported signatures module active in the engine build; no scan/recover expectation changed).
- The port line's final state (the session-prompt's validation gates, item by item):
  - Gate 1 (PORT-MATRIX pushed before code) ✓ 898c1bc (Task-13 session).
  - Gate 2 (licensing + ADR 0003) ✓ 6a71277.
  - Gate 3 (every P0 module) ✓ T5-T11 commits (95af35b..701f818), corpus-cited, each with tests + the p0 validation matrix (worklog/VALIDATION/p0/README.md) + the device-e2e chain green.
  - Gate 4 (P1) ✓ T13 (701f818), T14 (the c1684a9 deferral + the e0a347b-era sheets), T15/T16 (5857c2d).
  - Gate 5 (P2) ✓ T17 — e0a347b + the two reconciliation commits (e78b036, ee3bd46); every module cited to the corpus (raw_signs.json + FUN_18001ea40/FUN_18001fd30/FUN_1800205b0/FUN_18000cf60/FUN_180004320 + the 8 validator sites); the fixture ground truth = the shipped JSON itself (the generator's sheet verification) + the corpus-fidelity tests.
  - Gate 6 (P3 deferred with precise scope) ✓ ROADMAP items + the "Clean-room port session deferrals" section (T14/T17 sub-items closed; the recycle-flow port item remains precise-scoped for a future session).
  - Gate 7 (fixture tests match the reference's documented behavior) ✓ — the signatures module's tests assert the code-pinned semantics (T17-SEMANTICS), with the supersessions in PARITY-DELTAS D24/D25; the NTFS-side ports' fixtures per the p0 matrix.
  - Gate 8 (end-to-end on Windows) ✓ device-e2e runs 63/67 (+ the sibling's chain) — seeded NTFS images, scan/recover/hashes green with the ported modules compiled in.
  - Gate 9 (divergences documented) ✓ PARITY-DELTAS D1-D25.
  - Gate 10 (full Windows CI green) ✓ this sweep.
  - Gate 11 (no decompiled code copied; every port cites its reference) ✓ — the corpus citations in every commit message; the only decompile-derived artifacts in the repo are the Phase-0 sheets' behavior citations and T17-SEMANTICS.md (evidence text, not code).
  - Gate 12 (docs updated) ✓ port matrix, ADR, PARITY-DELTAS, ROADMAP, VALIDATION/, worklog.md.
- The session leaves the repo to the sibling SMART session's active line (cbfc1e3/6a06faa/85674d0 — the SMART subsystem, orthogonal to the port line); no shared files were touched by this close-out beyond worklog.md's append-only tail.

Stage Summary:
- The clean-room port line is CLOSED: every P0/P1/P2 module of the Task-13 matrix is ported, tested, integrated, corpus-cited, and CI-proven; the deferred surfaces carry precise scopes. The next port-line session (if any) starts from ROADMAP items 1-2 (deep scan, $ATTRIBUTE_LIST following) or the recycle-flow port — not from discovery.

---

## Task ID: 18 (recycle-flow port session — RECYCLE-SEMANTICS + DEEPSCAN-SEMANTICS, then the engine port)
Agent: main agent (Z.ai) — same clean-room port prompt lineage; continuation session opened on ee3bd46, rebased at push onto the parallel SMART session's chain (cbfc1e3…7228d75; e78b036 all-5-green verified: ci 46817759639, e2e 46817759605, fuzz 46817759581, bench-regression 46817759580, device-e2e 46817759588; ee3bd46 4/5 with e2e 46818940661 in flight at open).

Work Log:
- Evidence phase (two parallel dig agents, before any code):
  - worklog/RECYCLE-SEMANTICS.md — the dedicated recycle-flow port is evidence-based for the ENGINE CORE: the $I reader algorithm (FUN_1800365f0 @ NTFSSearchDLL_decompiled.c:43318-43483, RetDec twin agrees): version dword ∈ {1,2}, reads min(0x400, filesize) into a 0x418 buffer, UTF-16 path located dynamically (backward scan from wchar 511 for the last L'\', forward gate ':'+'\\'), original name = substring after the last backslash (UTF-8 via CP 65001), set on the $R twin (slot 1 + node+0x74 |= 4); the $I's +8 size and +0x10 FILETIME are NEVER read. Twin pairing (FUN_1800362f0 @ :43170): names equal case-insensitively with char[1] flipped I↔R (full remainder incl. extension), linear first-match-wins, CONSUMING dedup; insert gate name[0] ∈ {'$','#'}; partitioner FUN_1800369e0 @ :43544 (recycle-descendant test via the 4-literal folder test FUN_18002e5b0, tree-walk merge). Pairing across SID subfolders. 15 UNRESOLVED markers incl. the walk→recycle bridge (D19 re-confirmed) and the result-group layout contract (prose-level only).
  - worklog/DEEPSCAN-SEMANTICS.md — ROADMAP item 1's scope CORRECTED by evidence: no whole-volume FILE-signature stride scan exists anywhere in the vendor corpus (the only sector-strided vendor scan is the RSTR/$LogFile-anchored MFT locator FUN_18000c890 @ :9452-9880); the "orphaned-record sweep" reads records from CANDIDATE FILES' DATA RUNS (FUN_18001a980:20957-21046 → FUN_18001acc0:21095+); the FILE+fixup stride walk exists only in the external OSS prior art (ntfs-recover scanner.rs:314-358, mft-rescue). Complete-vs-quick pinned (CNTFSSearchController 0x940B dual-vtable + $Bitmap build + USN cross-check + $MFTMirr cross-ref vs CNTFSQuickSearch 0x4E0B); quick→deep transition AUTOMATIC on quick completion ([GT-LOG]:48-70); DetourDirectoryTree merge (structured wins; carved attaches as File Path Lost/Reconstructed).
- Port target this session: the recycle-flow engine core (fully corpus-grounded). The deep-scan port is re-scoped by the evidence and recorded (below + ROADMAP).

---

## Task ID: 18 (close-out — the recycle-flow port landed)
Agent: main agent (Z.ai) — continuation of the T18 entry above.

Work Log:
- Port: crates/diskwizard-core/src/scan/recycle.rs (the $I parser FUN_1800365f0 @ :43318-43483, the flip-rule twin pairer FUN_1800362f0 @ :43170, the descendant partitioner FUN_1800369e0 @ :43544/FUN_18002e5b0 @ :37355, name restoration + node+0x74|=4 recycled flag @ :43463, the consuming dedup), integrated at the bridge tree-build stage (state.rs: renamed $R sync, consumed $I drop, index rebuild, ResultNode attributes' 'recycled'); testkit $I fixture now a REAL $I stream; PARITY-DELTAS D26; PORT-MATRIX recycle row; ROADMAP deep-scan scope correction. Rebased clean onto the parallel smart/T10 commit (215a589); full workspace suite re-run green post-rebase.
- CI: runs triggered by the port push — watch green as the next session's first input (the pre-push chain: b36cd25 evidence sheets; the rebased port commits precede this close-out commit).
- Next-session inputs: (1) watch the port push's five workflows green; (2) the recycle presentation contract stays deferred (prose-level: group node, display-path insertion, empty-state copy — PARITY-DELTAS D26); (3) deep-scan port evidence-split (DEEPSCAN-SEMANTICS: vendor surfaces = the RSTR-anchored MFT locator + candidate-run orphan sweep + $MFTMirr cross-ref; the FILE-stride walk is OSS prior art only).

Stage Summary:
- Port surface grown this session: the dedicated recycle flow (engine core + bridge integration + fixture + 10 new tests) and the deep-scan/roadmap evidence corrections. All corpus-cited; PARITY-DELTAS D26 records the divergences.

Work Log (Task 16 continued — SMART subsystem):
- T2 pushed (cbfc1e3, rebased over parallel T17 session): five Phase-0 sheets (PRODUCT-HEALTH-SURFACE, REF-NVME-LOG, REF-ATA-SMART, REF-WMI-COUNTERS, REF-RUST-CRATES), all fetched-citation verified with 12 recorded corrections to the session prompt (NVME_HEALTH_INFO_LOG module path, association route vs nonexistent GetReliabilityCounter method, BusType 17=NVMe, HealthStatus 5=Unknown, wmi 0.18.4 API/COMLibrary gone, IOCTL_ATA_PASS_THROUGH naming, thresholds-None policy, SMART_READ_DATA local const, Win8+ namespace, 528-byte SENDCMDOUTPARAMS rule).
- T3 pushed (6a06faa): SMART-PLAN.md gate document — dispatch, fallback chain, field matrix, IPC contract, validation+release plan.
- T4 pushed (85674d0): unified SmartData model, all-Option, field-granular provenance, no synthetic health score; 6 tests.
- T6+T7 pushed (4d41da0): pure NVMe health-log + ATA SMART table parsers, every offset from the verified sheets; 12 tests; bit decompositions verified with python.
- T5 pushed (4f69cc6): cfg(windows) providers — NVMe query (560B single-buffer recipe), SMART_RCV_DRIVE_DATA (packed-safe, 528B out, DRIVERSTATUS check), descriptor/device-number/bus-type queries; windows-target clippy clean from Linux.
- T8+T9 pushed (7228d75): wmi crate 0.18.4 provider (association route + DTOs, verified enum mappings) + pure dispatch/merge (SmartProviders seam, per-field provenance, truthful unsupported chains); 9 new tests; 142 suite green.
- T10 pushed (215a589): IPC surface list_health_devices/get_smart_data + legacy get_health on real data; SmartDataDto alias; bridge wire tests (25-key camelCase pin); probe_opens helper amended.
- T11 pushed (9d11a54): UI rewired — contract types, tauri+mock connectors, health-page.tsx rewritten (status badges not gauge; provenance chips; NVMe/ATA/WMI sections; truthful unsupported state; 12 dead i18n keys purged); 145/145 UI tests, typecheck, build green.
- T12/T13/T15/T16/T17 (this commit): smart-e2e.yml (real-disk evidence runner w/ PowerShell+smartctl cross-check), SMART-MATRIX.md (OS×transport, PENDING cells marked), release.yml (dev tag -> NSIS -> self-signed DEV signing -> SHA-256 -> GitHub release w/ mandated notes), VALIDATION/SMART/ scaffold + T16 user runbook, WINDOWS-API.md SMART rows, README/ROADMAP scope updates.
- Hardware validation: PENDING first smart-e2e + e2e runs on this push chain (the workflows ship with these commits); release tag v0.1.0-dev.1 to be cut after CI green.

Stage Summary (Task 16, at step limit):
- All 12 implementation gates have code or docs pushed; evidence runs (smart-e2e, e2e compiling src-tauri, release) trigger on push and are the next session's first inputs, along with the user's test-machine runbook (T16).

Work Log (Task 16 continued — CI red-to-green chain):
- bbedee5 CI: windows job aborted — 'misaligned pointer dereference' at raw.rs:257 (bridge test enumerates real drives -> query_geometry). First fix (0c0ea50) patched the &query-reference patterns (addr_of!) but the actual culprit was the DISK_GEOMETRY_EX aligned-copy deref from the u8-aligned byte buffer; smart-e2e also failed on missing dw-smart-results dir + choco flake.
- c565875: both struct copies in query_geometry now read_unaligned (the same fix class win.rs already had); smart-e2e mkdir added (0c0ea50), smartctl step continue-on-error (recorded best-effort). CI rerun on c565875 in flight at this close-out — its conclusion is the next session's first input, then cut v0.1.0-dev.1 (release.yml is live, tag-triggered) and populate worklog/VALIDATION/SMART/ from the dw-smart-results artifact.

Stage Summary (Task 16, session close):
- ALL implementation gates T0-T17 pushed: 6 Phase-0 sheets + SMART-PLAN gate, SmartData model w/ provenance, pure NVMe/ATA parsers (Linux-tested), cfg(windows) IOCTL+WMI providers, hybrid dispatch/merge, IPC + wire tests, full UI rewire (145/145 tests), evidence runner, OS matrix, dev-release pipeline, test-machine runbook, docs. Remaining: CI green confirmation on c565875, tag cut, artifact -> evidence, user's test machine (T16 runbook).
## Task ID: 21 (session open — port-surface extension: six new extraction sheets; SMART line completion is next)
Agent: main agent (Z.ai) — continuation session of the same clean-room port prompt (archived token-redacted at worklog/session-clean-room-port-prompt.md; the user's re-issue notes the corpus is their own old project being ported to Rust, and directs: check the last ~10 commits, take the next ones, grow the port surface with untouched modules — 10+ modules/algorithms this session).

Work Log:
- S1 (sandbox/toolchain): recycled sandbox — both repos re-cloned; baselines: product 7228d75 (the SMART line's T8+T9), corpus DiskWizard_research 0a2f26a (unchanged single-commit knowledge base). Toolchain rebuilt: rustc 1.100.1 + x86_64-pc-windows-msvc target under my-project-local .rustup/.cargo; pnpm 12.25.1 via npm -g. Push auth stays repo-local git-config (token never in URLs/commits/logs).
- S2 (state read): the Task-13 port line CLOSED at d445648 (every P0/P1/P2 row ported or deferred); the sibling SMART line stands at T8+T9 (7228d75 — WMI provider + hybrid dispatch/merge) with T10-T20 remaining (IPC, UI rewire, smart-e2e evidence, OS matrix, release, handoff) — the last-10-commits chain verified from git log.
- S3 (Phase-0 parallel extraction, BEFORE any code — the no-hallucination gate): six agents (A-F), six new sheets, 2,772 lines total, every behavioral claim corpus-cited at FUN-address level:
  - Agent A → worklog/SMART-REMAINING.md — the SMART line's exact integration map: G1 blocker = no production SmartProviders impl exists yet (only test fixtures); IPC command shapes, DTOs, bridge tests, UI rewire points, workflow conventions, WINDOWS-API.md row gaps.
  - Agent B → worklog/REF-RECYCLE.md — the recycle flow is ENGINE-side ([SD] not DRWUI): $I parser gates (version ∈ {1,2} u32 @+0, read min(size,0x400) into a 0x418 buffer, original path by SCAN — backward from wchar 511 for last '\\', forward for L':'+L'\\' prefix), $R twin = 2nd-char swap 'I'↔'R' + case-insensitive from byte 2, partitioner FUN_1800369e0, finalize FUN_18003a2b0, recognition names {Recycler, Recycled, $Recycle.Bin, $RECYCLE.BI0}, SID test (S- prefix), group marker −20210705. $I +0x08/+0x10 = UNRESOLVED (no corpus read).
  - Agent C → worklog/REF-NTFSLIB.md — the .mo line's NTFS format library: LZNT1 decompression at TRUE algorithm level (FUN_1800213e0 @ [NU]:25865 — chunk total (h&0xFFF)+3, bit15 raw/split, 1 flag byte / 8 tokens LSB-first, len=(t&(0xFFF>>n))+3, disp=t>>(12−n) with n=halvings(out_pos−1), disp−1 stored, zero-header unit = stored raw; NO XPRESS/LZX anywhere — zero grep hits), the multi-record assembly (Convert2AttributeArray @ [NL]:17843 — VCN-keyed, flat, one-level), the full attribute-type registry, sparse-hole = zero fill; NTFSLib never decompresses — decompression lives in NTFSUtil's decompress.cpp.
  - Agent D → worklog/REF-VOLUME-CHECK.md — RawFixer's NTFSFixer decoded method-by-method: CheckMFT (MFT start = DBR u64@0x30 × spc, records 1+5 read through the $MFT run VCN→LCN walk re-derived from record 0's own $DATA, never the damaged DBR), IsValidRootDir (FILE magic + flags&3 + "." name), FixFromDBR (backup DBR at GetTotalSectors()−1; rebuilds $MFTMirr's first 4 records FROM $MFT — mirror-from-primary, opposite of chkdsk), UpdateDBR (512-byte .rdata bootable template, 8 patched fields, 13-entry spc→{cpr,cpir} byte-exact table, writes BOTH LBA 0 and last sector), Undo (exactly 3 targets), 4-state FixByScanSector candidate protocol, the volume-writability test gating every fix.
  - Agent E → worklog/REF-DEEP-SCAN.md — two deep-scan layers: PartitionRecoveryD's lost-partition sweep (4-level generator registry; level-4 = one-by-one every sector; MFT candidate gate = 4 records at $MFT-LCN×spc each passing FILE magic + USA-offset≥0x30 + fixup + records 0-3 named $MFT/$MFTMirr/$LogFile/$Volume) and the ENGINE's complete pass (FUN_18000c890 @ [SD]:9452 free-space sector sweep jumping bitmap-marked clusters; FUN_18000b4c0 @ :8586 INDX-anchored orphan claim — 8 consecutive INDX sectors, fixup + entry walk with sequence-half equality, run-map translation, dedup set; $LogFile RSTR pages as MFT-region anchors). USN part: the field set actually read ([SD] FUN_1800196d0 @ :20056 — len/FileRef/ParentRef/TimeStamp/Reason&0x200/attributes&0x10/name), "$J"-only, version fields never read anywhere.
  - Agent F → worklog/REF-PARTITION-EXT.md — the EBR chain walk (extended types {0x05,0x0F,0x85}; first-hop absolute base then EBR-relative links; self-loop guard, 49-EBR hard cap, ≥2-entry invalid-EBR stop; bad MBR signature → empty table not error), GPT hardening (rev/size/reserved/parity checks, CRC32 poly 0xEDB88320 on header AND entries, entry size == 0x80, 128 clamp, backup GPT, 9-entry GUID→name table, LDM PRIVHEAD detection), CFileSystemPartition FS probing, CheckVersion's Windows-install detection, and the lost-partition scan generators.
- S4 (the gate): PORT-MATRIX.md §8 added — nine new rows (8.1-8.9) with evidence sheets, integration points, priorities; UNRESOLVED ledger extended. This push IS the gate document; no port code lands before it.

Stage Summary:
- Phase-0 closed: six sheets + matrix §8. REBASE NOTE (this commit): while this session extracted, the parallel sibling sessions closed the SMART line T10-T17 (215a589 IPC, 9d11a54 UI, bbedee5 smart-e2e/matrix/release, 0c0ea50/c565875 CI fixes) AND ported the recycle flow (f0ac815 + D26), and queued PORT-MATRIX-2 (USN, $ATTRIBUTE_LIST, FILE0, hex-datarun, RawConfig, FAT, exFAT). This session's queue is therefore RE-SCOPED to the COMPLEMENT — the modules only this session's sheets cover: LZNT1 decompression (REF-NTFSLIB §1), EBR chain + GPT hardening (REF-PARTITION-EXT), NTFS volume validation + the RawFixer NTFSFixer surfaces (REF-VOLUME-CHECK), partition-layer FS recognizers + the lost-partition scaffold (REF-PARTITION-EXT §10-11). The overlapping §8 rows (SMART 8.1, recycle 8.2, USN, $ATTRIBUTE_LIST) are marked DONE/claimed in PORT-MATRIX.md §8 — no duplication.

---

## Task ID: 21 (close-out — three reference-derived ports landed: LZNT1, EBR/GPT, volume validation; the deep scan deferred with pinned scope)
Agent: main agent (Z.ai) — the port-surface-ext continuation session (the Task ID: 21 entry above is this session's open; this is its close).

Work Log:
- S5 (port 8.5 — LZNT1, 371f2b2): ntfs/lznt1.rs — the chunk decoder (FUN_1800213e0 @ [NU]:25865-26080: (h&0xFFF)+3 totals, bit15 raw/split, 8-token LSB-first descriptors, halvings position scale, disp−1, the undersized-history zero-fill), the unit driver (FUN_180020e90 @ :25644-25768: zero-header units stored raw, next-u16==0 stop, :0x80/:0x1D/:0x6B guards), the fixture encoder from the corpus's own constants ([NL] FUN_1800012b0 @ :143-560). Integration: NonResident.compression_unit (+0x22, GetCompressionUnitSize @[NL]:6854-6866) → FileNode.compressed/compression_unit → recover::read_compressed (staging per FUN_18005b3b0 @ :70491-71000: sparse→zeros, unit = 2^field × cluster — the reading that reconciles the corpus's two unit sites). Testkit compressed fixtures + the seeded-image round trip recovers compressed.txt (3 units) + deleted_compressed.docx byte-identically. 12 unit tests + PARITY-DELTAS D5-supersede/D27 + VALIDATION/lznt1/.
- S6 (port 8.6 — EBR + GPT, 8657e52): partitions.rs — the chain walk (FUN_18002de80 @ Partition_decompiled.c:32060-32133: first hop absolute, links chain-base-relative, self-loop guard :32111-32115, the 0x31 iteration cap, the ≥2-entry invalid-EBR stop FUN_18000a110, the bad-signature→empty-table rule FUN_180009d40) with extended types {0x05,0x0F,0x85} (FUN_18002e150); GPT hardening (FUN_1800078d0 @ :4805-4856: rev/size/reserved/MyLBA/AlternateLBA/usable-bounds/entries-outside-usable/entry-size-0x80/CRC32 0xEDB88320 header+entries FUN_180007b50; IsGPTDisk's backup-at-last-LBA :4166-4234; the 128 clamp FUN_180002bd0; the overlap walk FUN_180007720). 16 tests incl. the two-logical-volume chain, the cap truncation, backup-GPT service, both-damaged fallback; D28 + VALIDATION/partitions-ext/.
- S7 (port 8.7 — volume validation, 235a979): ntfs/volume_check.rs — strict_dbr_validate (FUN_1800637c0 @ R:68170-68246, typed classes), loose_ntfs_recognize (IsNtfsPartition @ L:19182-19192), the 6-step check (FUN_1800045a0 @ F:2758-3049, codes 0x1001/0x1008/0x1009/0x100b; steps 4/6 UNRESOLVED — not ported), check_mft_assessment (FUN_180062bd0 @ R:67742-67966: the $MFT/$MFTMirr LCNs re-derived from the records' own runs), is_valid_root_dir (FUN_180063480 @ R:68035-68125), total_sectors_from_bitmap (GetTotalSectors FUN_180063410 @ R:68011-68030). The dryRunRepair IPC upgraded from ad-hoc probes to the reference-derived verdicts (the connector's deferred repair surface; canApply stays false — the WRITE ops need the read-only Device trait revisited, scope in ROADMAP). 9 unit tests + the bridge dry-run test; D29 + VALIDATION/volume-check/.
- S8 (deferral with pinned scope): the deep scan (ROADMAP item 1) — the evidence is now double-pinned (REF-DEEP-SCAN Part 1 + DEEPSCAN-SEMANTICS) and the ROADMAP's scope paragraph is rewritten to the code-pinned vendor surface (the bitmap-gated free-space sweep with cluster-jump FUN_18000c890 @ :9500-9696, the RSTR anchor :9580-9590, the INDX 8-sector claim FUN_18000b4c0 @ :8586-8790, the region-merge finalize FUN_18000a040 @ :7602-7791). A dedicated session — never a partial port.
- S9 (PRODUCT-STATE refresh): worklog/PRODUCT-STATE.md 908→1177 lines — the delta section covers fc80187..2c55ae4 (33 commits: the SMART completion, the recycle port, the signatures reconciliation, this session's three ports; 191 static tests vs 85).
- S10 (CI sweep): every push rebased first (fetch+rebase, never force-push — 4 rebases this session). At the current HEAD (2c55ae4): ALL SIX workflows green (ci/e2e/fuzz/device-e2e/bench-regression/smart-e2e — runs 46841797394/46841797265/46841797278/46841797366/46841797193/46841797418). The e2e failures at 8657e52/235a979 were the sibling's pre-existing HealthDeviceDto import error (src-tauri/commands.rs:323 — run 46841769330's log), fixed by the sibling at 2c55ae4; my port commits' other five legs were green throughout (371f2b2: ci 46836092477-era runs recorded at push time; device-e2e 46841769444 green on 235a979 — the real-Windows leg with all three ports active).

Stage Summary:
- Three reference-derived ports landed this session (LZNT1 read-through; EBR/GPT; volume validation + the dryRunRepair upgrade), each a coherent unit: implementation + tests + integration + validation sheet + parity ledger + corpus citations in the commit. The port surface grew by 10 modules/algorithms (the codec, the fixture encoder, the compressed read-through, the EBR walk, the GPT hardening + CRC32, the backup fallback, the strict validator, the 6-step + CheckMFT + root/bitmap re-derivations, the IPC upgrade).
- The session's extraction sheets (SMART-REMAINING, REF-RECYCLE, REF-NTFSLIB, REF-VOLUME-CHECK, REF-DEEP-SCAN, REF-PARTITION-EXT) and PORT-MATRIX §8 are the next sessions' inputs, alongside the sibling queue's PORT-MATRIX-2 (USN, $ATTRIBUTE_LIST, FILE0, hex-datarun, RawConfig, FAT, exFAT). The deep scan is the largest unclaimed surface with its evidence fully pinned.

---

## Task ID: SMART-T15/T19 (close-out — the first development release shipped; the CI red-to-green chain completed)

Agent: main agent (Z.ai) — the SMART subsystem continuation session (red CI at 6b81139 -> release shipped at 2ce2ec7).

Work Log:
- S1 (CI diagnosis): downloaded the failing runs' logs via the GitHub API. ci 46832947573/46837911927-era: bridge test panic at win.rs:363 — `copy_from_slice: source slice length (8) does not match destination slice length (4)`. Root cause TWO bugs in my hand-built SENDCMDINPARAMS: (1) `SMART_BUFFER_SECTOR.to_le_bytes()` is usize (8 bytes on x64) copied into the 4-byte cBufferSize span; (2) `in_buf[9] = SMART_CMD` wrote the command register into bDriveHeadReg (IDEREGS offset 5) instead of bCommandReg (offset 6) — the documented IDEREGS order is Features/SectorCount/SectorNumber/CylLow/CylHigh/DriveHead/Command/Reserved (REF-ATA-SMART §b, the sheet's verbatim Microsoft C declaration).
- S2 (fix 7b2ec7b, "T18-3"): the byte-layout builder moved into the pure Linux-tested ata module — `sendcmd_in_params_smart_read_data()` builds every register at its documented offset (cBufferSize as u32 LE, bDriveHeadReg=0xA0 marked community-UNVERIFIED per the sheet); constants SMART_READ_DATA/CYL_LOW/CYL_HI/CMD/BUFFER_SECTOR relocated with citations; 2 byte-pinning tests added (`sendcmd_in_params_layout_is_pinned_byte_by_byte`, `smart_constants_match_the_verified_values`) so any offset drift is a Linux test failure; win.rs consumes the pure builder.
- S3 (fix dd976fc, "T18-4"): the bridge test had asserted EVERY device row must be Unknown — but the Windows runner's REAL disks came back Healthy via the real WMI path (real end-to-end data: dispatch -> WMI -> merge -> IPC). Test made platform-truthful: image devices all-None/Unknown/reason on any platform; real-disk rows carry a real status (Unknown must carry its reason). This was the ci job turning GREEN (full Windows test suite incl. all 29 smart:: tests).
- S4 (fix 7b27b65/2c55ae4, "T18-5/6"): e2e failed compiling src-tauri — my get_health rewrite used `diskwizard_core::smart::*` paths, violating the documented design rule in src-tauri/Cargo.toml ("diskwizard-core intentionally NOT a direct dependency: the shell talks only to diskwizard-ipc"). Fixed by re-exporting SmartData/HealthStatus/BusType/HealthDeviceDto from diskwizard-ipc (design-rule comment included) and importing them from there. ALL SIX workflows GREEN at 2c55ae4 (ci 46839532634-class, e2e, smart-e2e, device-e2e, fuzz, bench-regression — the run numbers recorded in the Task ID: 21 close-out above).
- S5 (T12 evidence, 840a7d1): the smart-e2e artifact (dw-smart-results, run 46841797418) extracted into worklog/VALIDATION/SMART/runner-2c55ae4/ with EVIDENCE-SUMMARY.md — honest about what the runner proves (the full pipeline runs on real Windows without fabrication: enumeration, CreateFileW opens, IOCTL probes, WMI against the live root\Microsoft\Windows\Storage, merge, all 29 smart tests green, smartctl 7.5 cross-check agrees) and what it cannot (runner disks are Azure Virtual Disks with NO SMART capability — no NVMe log or ATA table parse on real hardware; USB/SD/SATA-HDD classes absent; that evidence is the user's T16 runbook).
- S6 (T15 release chain — four red-to-green iterations, every failure documented in its commit):
  - 46843715980 (tag on 2c55ae4): cargo-tauri version gate — tauri crate 2.13.0 vs @tauri-apps/api npm 2.12.4. Fix 72f6221: bumped the npm package to 2.13.0 (published 2026-11-28, registry-verified), pnpm lockfile regenerated (only the api entry changed), UI typecheck + 145/145 tests green on 2.13.0.
  - 46847304525 (tag on 72f6221): `cargo tauri build` SUCCEEDED ("Finished 1 bundle at: D:\a\DiskWizard\DiskWizard\target\release\bundle\nsis\DiskWizard_0.1.0_x64-setup.exe") but the signing/checksum/upload steps globbed src-tauri\target\ — the workspace puts all artifacts in the root target/ (e2e.yml already used target\release\). Fix be11de9: all three paths corrected.
  - 46850939919 (tag on be11de9): `signtool` is not on the windows-latest PATH. Fix 9101ad6: Set-AuthenticodeSignature (PowerShell built-in, same Authenticode + timestamp server).
  - 46854779057 (tag on 9101ad6): my gate demanded chain Status -eq 'Valid' — impossible for a self-signed cert on an untrusting machine ("terminated in a root certificate which is not trusted" IS the expected dev-signing state; users see "Unknown publisher"). Fix 2ce2ec7: the gate is structural — every exe must carry a signature by exactly the created cert's thumbprint (Get-AuthenticodeSignature re-read); chain status recorded truthfully in signing-note.txt.
  - 46857674647 (tag on 2ce2ec7): RELEASE GREEN. Published: DiskWizard_0.1.0_x64-setup.exe (2,756,760 bytes), checksums.txt (SHA-256 A435CD4DCCDE4004556B976CE734C5C1515FF1D10B632929309ACD770D7F0E24), signing-note.txt (cert thumbprint 882556C34465C1D10F32C1FBD1D5D0E6D6990A31, chain status honestly recorded). Release body: the mandated development-release text + SmartScreen warning + what to exercise + the T16 runbook pointer. Flagged prerelease via the API post-publish, and the workflow now sets prerelease: true for every future dev release.
- S7 (docs): release.yml prerelease flag; this entry.

Stage Summary:
- The first development release v0.1.0-dev.1 is LIVE at github.com/heicfast/DiskWizard/releases (prerelease-flagged, self-signed dev cert clearly labeled, checksums published). Built from 2ce2ec7 by release run 46857674647 on a real Windows runner.
- The CI chain that started red at 6b81139 is fully green: all six workflows at 2c55ae4, release green at 2ce2ec7. Every intermediate failure was diagnosed from its downloaded log and fixed at the root with the evidence cited in the commit message — no blind retries.
- REMAINING (the user's part, never fabricatable from here): T16 real-device validation — install v0.1.0-dev.1 on the test machine (NVMe / SATA SSD / SATA HDD / USB-bridged / SD), exercise the Disk Health page on every drive, capture evidence per worklog/VALIDATION/SMART/T16-TEST-MACHINE-RUNBOOK.md. The runner evidence (SMART-less Azure virtual disks) is committed; NVMe-log and ATA-table parses on real spinning/NVMe hardware await the user's machines. Sandbox honesty: this session ran on Linux; every Windows behavior claim above is a downloaded runner log or a Microsoft citation, not a local observation.

## Session wiring-stable-release (2026-12-02) — start

- **Task:** full wiring, real data & first stable release — remove every mock, wire
  UI → IPC → core → device/database, align the local database to the research corpus's
  reference design, update every doc to reality, fix every surfaced defect, ship the
  stable release.
- **Baselines recorded:** DiskWizard `60d0424` (pre-session HEAD), corpus `be0cfe9`
  (read-only). Both repos cloned fresh; remotes verified; push access confirmed
  (credential store outside the repo, token never committed).
- **Prompt saved redacted:** `worklog/session-wiring-stable-release-prompt.md`
  (read twice before any change; phase gates 1–12 as listed there).
- **Environment constraints (recorded honestly):** Linux sandbox — no Windows desktop,
  no real disks, no interactive GUI. Windows-only surfaces will be validated via CI
  (workflows) + code-level guarantees; anything that cannot be exercised here will be
  recorded in `docs/OPEN-ITEMS.md` with precise scope, not faked.
- **Next:** Phase 0 — agents A–G produce the seven context sheets
  (PRODUCT-STATE, MOCK-INVENTORY, CORE-SURFACE, UI-EXPECTATIONS, REF-DATABASE,
  DOC-INVENTORY, WIRING-PLAN), pushed before any code change.

## Session wiring-stable-release (2026-12-02) — Phase 0 close, gate set

- **T2/T3 done:** six Phase 0 sheets pushed (`21dde19`); WIRING-PLAN.md gate document
  written. Key corpus finding (REF-DATABASE.md, binary-grep cited): the reference uses NO
  SQLite — its store is the proprietary `.rsf` record-decomposition session file. Per the
  no-fabrication rule, DiskWizard stays on its working JSON `.rsf` store, semantically
  aligned to the reference's record classes/naming/lifecycle where documented; SQLite
  rejected as beyond-reference. 78 mock entries inventoried; batch plan T9–T14 set;
  10 root-cause defect fixes queued (T15); 10 docs to create, 5 update, ~17 historical,
  4 delete.
- **Honest stop:** the sandbox turn's step budget ended here. Code changes (Phases 2–6)
  are NOT started — WIRING-PLAN.md is the resume point; next action is T4 (docs to
  reality) then T9 batch one (device list + default connector).

## Session wiring-stable-release (2026-12-02) — T4 complete: docs to current reality

- **Session resumed** from the honest stop at `7e3d3b4` (step budget). Environment rebuilt in a
  fresh sandbox: rustc 1.100.1 (repo pin, sandbox-local toolchain), pnpm 12.15, UI deps
  installed; corpus re-cloned at `be0cfe9` (matches the recorded baseline). Local baseline
  gates green before any change: fmt + clippy -D warnings + 153 core/17+4 integration/12
  bridge/1 ipc unit tests (engine), 145/145 vitest.
- **CREATE-MISSING (8 docs, 1,083 lines, every claim file:line-verified by three parallel
  doc agents + main-agent review):** `ARCHITECTURE.md` (208 — the 4-layer stack, layering
  rules, connector architecture, threading, .rsf persistence, data flows),
  `BUILD.md` (135), `TESTING.md` (161), `RELEASE.md` (108 — the real tag-triggered
  pipeline + v0.1.0-dev.1 history), `SECURITY.md` (133 — privilege model, read-only
  sources, supply chain, self-signed-dev-cert honesty), `SCOPE.md` (85),
  `docs/CAPABILITY-MATRIX.md` (159 — 37 rows, 6 status values),
  `docs/OPEN-ITEMS.md` (94 — engine/IPC/UI/validation/deferred groups, in-flight items
  marked). IPC-CONTRACT.md deferred to T16 (after the wiring surface is final).
- **UPDATE:** README.md (stale SQLite claim → .rsf reality; device-layer validation
  claim corrected); ROADMAP.md header (2026-12-02 refresh, landed-since list);
  DB-SURVEY.md (§1.1 → removal note; Part 3 SQLite decision marked SUPERSEDED by
  WIRING-PLAN Decision B1); UI-SURFACE.md (dead `ui/src-tauri` shell claim removed —
  that dir no longer exists; refresh banner + 39-command correction);
  worklog/CORE-SURFACE.md (absorbed CORE-STATE's `run_scan` stage machine as §12 with
  re-verified current line numbers).
- **ARCHIVED to docs/audits/ (12 files, git mv, historical headers + README index):**
  AUDIT-{DEAD-CODE,NAMING,PRIVILEGE,QUALITY,WINDOWS-API}, BUILD-PLAN, PRODUCTION-PLAN,
  CORE-SUPPORT-PLAN, PORT-MATRIX{,-2}, BENCHMARK-PLAN, CORE-STATE. All citations in
  living docs updated (README, AGENTS, CONTRIBUTING, 3 ADRs, ROADMAP, WINDOWS-API,
  PARITY-DELTAS, OPEN-ITEMS, CORE-SURFACE, WIRING-PLAN, check-windows.sh).
- **MARKED HISTORICAL in place:** docs/LICENSING-ARCHITECTURE.md (prominent
  MOCK-ONLY/design-intent banner — no licensing code exists), ui/worklog.md (pre-merge
  UI-repo history banner).
- **DELETED/FOLDED:** worklog/COMPARISON.md (placeholder folded into docs/BENCHMARKS.md);
  the three case-colliding lowercase ui/docs duplicates (visual-spec, screen-manifest,
  component-inventory) moved to ui/docs/history/ with banners — fixes the
  Windows-checkout case collision while preserving the corpus-evidence generation.
- **Known follow-ups recorded:** commands.rs:1-2 header comment still says "36 ops, 37
  commands" (39 today — to fix in T16), connector/index.ts:5 "loud stub" wording (T9),
  state.rs:1086 undocumented unsafe (T15 candidate).

## Session wiring-stable-release (2026-12-02) — continuation: T9 wired, pushed

- **T9-1 (cfa54f6):** connector default flipped — Tauri runtime ⇒ real engine
  unconditionally; simulator demoted to labeled dev-only escape hatch
  (VITE_CONNECTOR=mock) / browser-test backend. Settings euphemism
  ("Standard recovery engine") → truthful "Simulator (dev)". Regression test
  tests/connector-selection.test.ts pins all three selection semantics.
- **T9-2 (bb40532):** the real folder-scope chain end to end — Rust:
  scope normalization (scope_rel), MFT directory tree + chain resolver,
  pre-scan scope validation (typed scan-scope-invalid + reasonKey), tree+DTO
  narrowing (totals reflect the scope), list_volume_directories folder-picker
  backend, new IPC command (40 total). UI: quick targets resolve the real
  system volume ($RECYCLE.BIN / Users/Public/Desktop path scopes — fixture
  ids gone); choose-folder dialog lists REAL subfolders with loading/error
  states (invented Users\Documents list gone); contract + mock parity.
- **Defects found & fixed at root during T9-2 (Phase-5 style):** (1) scope
  filter didn't strip drive-letter prefixes → scope_rel shared; (2) DTO store
  wasn't narrowed by scope → scoped totals leaked unscoped nodes → fixed +
  tested; (3) 2-segment chain validation never ran → chain_matches rewritten.
- **Verification this turn:** Rust 192 tests green (bridge 14/14 incl. 2 new);
  vitest 148/148; tsc clean; eslint 0. Pushes: cfa54f6, bb40532 (rebased
  onto d36a844 — a parallel session advanced docs/T4 in between; no conflict).
- **Toolchain note:** Rust 1.100.1 + pnpm 12.15 installed under
  /home/z/my-project/toolchains (persistent). src-tauri cannot compile in this
  Linux sandbox (no webkit2gtk system libs, no root) — Windows CI owns it.
- **Honest stop:** step budget ended mid-turn after T9-2 push. REMAINING (next
  session, from WIRING-PLAN.md): T10–T14 mock surfaces (repair page fake
  'repaired', lost-partition canned scan, dev-panel parity, results local
  math, preview truthful disable), T15 defect list, T16 IPC-CONTRACT.md,
  T17–T18 CI sweep + release, T19–T20 OPEN-ITEMS + handoff.
## Session wiring-stable-release (2026-12-02) — T6+T7+T8 complete: .rsf aligned to the reference session design

- **Parallel-session coordination:** a sibling session landed T9-1 (the connector
  default flip — real engine inside the shell, mock = labeled simulator outside it +
  the settings/about truthful labeling, cfa54f6) while this session ran T4; adopted via
  fetch+rebase, never force-pushed. This session took the Rust-side scope to avoid
  collision; the sibling owns the UI batches.
- **T6 (.rsf v2, corpus-cited):** `VolumeContext` in `SessionFile` (records 2+3
  semantics: source path, partition offset/size, sector/cluster size, volume serial,
  512-byte boot-sector snapshot — the actual DBR bytes read at scan time);
  `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf` naming with the FUN_140286930 sanitizer
  and the REAL volume label (new `NtfsVolume::volume_label()` reading record 3's
  $VOLUME_NAME — the seeded testkit images now write one); `load_session` re-opens the
  source volume BY IDENTITY (boot-serial match over the enumerated volumes — the G4
  loaded-session gap: preview/recovery now work after resume, a serial mismatch
  attaches nothing, v1 files documentably do not attach); `get_session_meta` bare-name
  resolution aligned with `load_session`. v1 back-compat: serde-default context, loads
  unchanged.
- **T7+T8 (verification + docs):** per-session lifecycle, glob enumeration, auto-save
  on completion+cancel verified as already matching; crash tolerance and chunked-zlib
  container recorded UNRESOLVED-preserved (Decision B1.3); in-memory filtering
  confirmed to BE the reference's query model with junk/priority ordering pinned by
  the existing bridge test; paging labeled beyond-reference improvement. Evidence:
  worklog/REF-DATABASE.md §8; PARITY-DELTAS D27.
- **Tests:** 4 new bridge tests (auto-name convention incl. bare-name meta; v1 loads
  without attach; v2 identity attach with real preview — the G4 regression;
  wrong-serial never attaches) + 1 core test (volume_label reads record 3) + testkit
  writes the real $VOLUME_NAME fixture. Full gates green locally: fmt, clippy -D
  warnings, 153 core + 18 seeded_image + 4 fragmented + 16 bridge + 1 ipc unit,
  scripts/dev/check-windows.sh OK.
- **Docs:** REF-DATABASE §8, PARITY-DELTAS D27 (divergences: UTC stamp clock,
  app-data sessions dir vs SaveScan, JSON container, v1 no-attach).

## Session wiring-stable-release (2026-12-02) — honest stop at the step budget (T12+ not started)

- **This session's line is pushed through `3883be4`** (all local gates green: fmt, clippy -D
  warnings, 198 tests — 153 core + 18 seeded_image + 4 fragmented + 16 bridge + 1 ipc unit +
  sibling's new folder-scope tests, scripts/dev/check-windows.sh OK). T4 (docs to reality,
  d36a844) + T5/T6/T7/T8 (the .rsf reference alignment + the G4 identity-verified resume,
  78fec4d) + the merge fix for the sibling's T9-2 formatting (3883be4).
- **A parallel sibling session is executing the UI batches of the same WIRING-PLAN**
  (cfa54f6 T9-1 connector default + truthful labeling; bb40532 T9-2 folder-scoped scans +
  real folder picker via the new list_volume_directories command — 40 commands now; c02d54a
  close-out). Coordination was fetch+rebase, never force-pushed, scopes divided
  (sibling = UI, this session = Rust side). FETCH FIRST before any next push.
- **NOT done by this session (precise resume points, all in worklog/WIRING-PLAN.md):**
  T10 (real currentPath — today the node name, state.rs on_node; beforeunload guard),
  T11 (smart-select over the full filtered set; engine selection-stats command), T12
  (recovery progress real fields — currentFile/failed/skipped/verifying/eta are placeholders
  at results.rs:856-958; unsubscribe_recovery_progress missing; get_recovery_state options;
  mid-file cancel + Error::Cancelled construction), T13 (repair-page fake Repair-All +
  canned samples; lost-partition fake scan-completed), T14/T15/T16 (IPC-CONTRACT doc — count
  the now-40 commands), T17-T20 (CI sweep, v1.0.0 release — needs the 3-file version bump +
  release.yml prerelease logic, evidence, OPEN-ITEMS final, handoff).
- **Verify on next session:** whether T9-1's runtime connector detection still excludes the
  MockConnector from release bundles (e2e.yml "no mock build" claim + bundle:check); the
  CI runs triggered by d36a844/78fec4d/3883be4 (statuses live at the Actions page; the
  sibling session also records run IDs in its close-outs).
- **User-facing handoff snapshot saved** at my-project download/
  (SESSION-HANDOFF-wiring-stable-release.md + worklog-snapshot.md + WIRING-PLAN.md copy).

## Session wiring-stable-release (2026-12-02) — Batch A (T12 Rust + T10 currentPath + stats) complete

- **T12 recovery batch, engine side:** `recover_file_monitored` + `RecoveryPhase` (Reading/Verifying
  with real byte totals) + a counting sink — the bridge's `RecoveryProgressEvent` now carries REAL
  `currentFile`, `currentFileProgress`, `verifying`, `failedCount`, `skippedCount`, `throughput`,
  and measured `etaSeconds` (previously None/0 placeholders, CORE-SURFACE gap 4). Mid-file
  cancellation is honored via the monitor (cancel flag bridged) and constructs `Error::Cancelled`
  (error.rs:18 was dead on this path — D2/D3 closed; the abort error is ErrorKind::Other, NOT
  Interrupted — write_all would retry Interrupted forever, caught by the hang in the first test
  run). Aborted attempts clean their temp file; directory rows in a selection are honestly
  skipped+counted (processed/total never desync).
- **unsubscribe_recovery_progress** — the missing unsubscribe half (channel sinks were retained
  for the job's lifetime); `get_recovery_state` now reports the job's real `options`
  (RecoveryJobInfo.options, D4 closed). **get_results_stats** — new IPC: exact count + byte total
  over the real node index, both selection modes (the neededBytes/selected-bytes source — no
  client estimates). Commands: 41 → 43.
- **T10:** scan `currentPath` is now a resolved real path (incremental parent-dir cache; MFT
  streams parents before children; unknown parents report None — was always the bare name).
- **T15:** Recording sinks' `lock().unwrap()` → poison-recovering (D7 root cause). Node-id
  contract test pinned (mft-<record> / cat:<label> / image:<path>).
- **Tests:** +2 core (phases observed; abort → Error::Cancelled, no litter), +6 bridge (real
  progress fields incl. verifying; unsubscribe receives nothing; stats exact in all 3 modes;
  options round-trip; node-id contract; currentPath resolved). 153+4+20 core, 1+24 ipc green;
  fmt + clippy -D warnings clean; check-windows.sh OK.


## Session wiring-stable-release — continuation 2 (2026-12-02): T10–T18 landed, v1.0.0 tagged

- **Batches landed (this line, pushed):** T10 currentPath real resolver +
  beforeunload guard (2e98492); T12 recovery real fields/options/mid-file
  cancel/unsubscribe (6017b4e); T13 repair-page truthfulness + lost-partition
  real scan (fa406f4); T11 engine-side smart_selection over the full filtered
  set (44ff30a); **merge with sibling Batch A f3b2d37** — unified tree 207
  Rust green (96712bc); T16 IPC-CONTRACT.md generated from the 43-command
  registry (65e763b); T14/T15 Device.serial = real SMART identify serial +
  dev-panel failing-disk parity (79026ad); **T18 v1.0.0** — 3-file version
  bump + stable release semantics + dependency-pin alignment (919f672,
  9cbb0a5), tag `v1.0.0` on 9cbb0a5.
- **Coordination with sibling sessions:** fetch+rebase only, never
  force-pushed; conflicts resolved by taking the SUPERIOR implementation
  (sibling's parent-dir path cache for T10; sibling's RecoveryPhase monitor
  for T12) and preserving each side's unique tests/wiring.
- **Verification this line:** 207 Rust tests green (bridge 25/25), vitest
  148/148, tsc 0, eslint 0, clippy -D warnings clean, rustfmt applied.
  CI on 79026ad: ci/e2e/device-e2e/smart-e2e/fuzz/bench-regression ALL
  green (API-verified). 919f672 initial failures root-caused (crate pin
  mismatch) and fixed in 9cbb0a5.
- **T17 evidence:** run statuses pulled via the Actions API on 96712bc
  (all six green) and 79026ad (ci green, rest queued at capture time).
  The release workflow (release.yml) triggered by the v1.0.0 tag builds
  the NSIS installer on a Windows runner, self-signed dev cert, SHA-256
  checksums, and publishes the GitHub release with truthful stable notes.
- **Honest stop:** step budget ended here. The release build triggered by
  the v1.0.0 tag was IN PROGRESS at capture; its run status and the
  published release URL need verification on the next follow-up (gh run
  list + the Releases page), along with the bench-release/bench-regression
  re-runs on 9cbb0a5 (the pin fix). No surface was faked to claim
  completion; the release notes themselves state the truthful state.
--- (sibling session's parallel log follows) ---
## Session wiring-stable-release (2026-12-02) — Batch B complete: the UI side wired to real data everywhere

- **T12 (UI):** neededBytes now comes from the ENGINE (new getResultsStats IPC: exact count+bytes
  over the real node index — replaced the volume-wide-average × row-count estimate, off by orders
  of magnitude on heterogeneous trees); recovery-page sends all-mode `excludeIds` (REAL DEFECT
  FIXED: the engine previously dropped UI exclusions — recover-all restored "excluded" files;
  RecoverySelection::All gained exclude_ids, honored by BOTH selection resolution and stats,
  bridge-tested); onRecoveryProgress cleanup now calls unsubscribe_recovery_progress (was a
  no-op — channel sinks lived for the job's lifetime); destination placeholder = the remembered
  last real destination (localStorage) instead of an invented "D:\Recovered Files".
- **T10 (UI):** the window close guard — onCloseRequested (browser dev: beforeunload): first
  close warns (scan keeps running), second within 5s stops the scan honestly (cancel IPC) and
  closes. Scan HUD sector ticker uses the target volume's REAL sectorSize (was /512 hardcoded —
  wrong on 4Kn; unknown hides the ticker rather than fabricating numbers).
- **T11 (UI):** smart-select now walks the FULL filtered set via engine-sorted confidence pages
  (was: only the loaded viewport rows — silently incomplete), capped 10,000 with an honest
  capped toast; selected-bytes from engine stats (was: sum over loaded pages only); raw-tree
  empty state says the deep-scan truth instead of a generic empty.
- **T13:** repair page rewritten — the fabricated queue face (sample umar0 files, invented save
  path, instant "repaired" Repair-All) REMOVED, replaced by the truthful "file repair is not
  available in this release" panel; the REAL volume-repair workbench (engine dry-run findings,
  consent-gated apply, undo log) stays. Lost-partition page rewritten — canned
  RESCUE_DISK_SPECS + the fake "Smart Partition Scan Completed" step REMOVED; real device
  cards (engine enumeration) + real detected volumes per disk + a real whole-disk scan CTA +
  the honest deep-scan-deferred note.
- **T14/M-060:** query-client refetchOnWindowFocus=true in real mode (devices can disconnect);
  **T9-1 verification closed:** the MockConnector was IN the production bundle after the
  runtime-detection flip — now production builds alias the simulator to a throwing stub
  (vite.config mock-exclusion; build:mock --mode mock for e2e/dev preview, cross-platform).
  Verified: prod build 0 mock markers, mock build includes it; Playwright webServer builds via
  build:mock.
- **T15-Rust (Batch B part):** arch rule A1 violations fixed (results-explorer + the sibling's
  home-page connector imports moved to the query layer); 21 dead i18n keys purged (the sweep
  test enforces zero-unused).
- **Tests:** +4 vitest (connector stats: nodes/all/exclusions/wire-shape — mock parity), 2
  surface tests rewritten to pin the truthful repair/lost-partition surfaces. 152/152 vitest,
  206 Rust tests, fmt+clippy+arch-lint+prettier+tsc clean.
--- (sibling line) ---

## Session wiring-stable-release (2026-12-02) — Batch B merged with the sibling v1.0.0 line + Batch C docs

- **The merge (9a26cb3):** the sibling session had independently built T10-T14 UI + T15/T16 + the
  v1.0.0 release while this session built Batch B. Resolution: THEIR engine-side smart-selection
  (`smart_selection` over the full filtered set — better than my paged client walk), their real
  repair queue (empty queue + the user's real paths + the engine's typed verdicts per file —
  keeps the reference surface truthfully), their reference-surface tests. MINE: the vite
  mock-exclusion (production builds alias the simulator to a throwing stub; `build:mock`
  via `--mode mock` + `.env.mock` for e2e/dev preview — cross-platform), the excludeIds
  real-defect fix (recover-all ignored UI exclusions at the IPC boundary), getResultsStats
  wiring (neededBytes/selected-bytes from the engine), the two-stage Tauri close guard,
  real-sectorSize ticker, my complete lost-partition rewrite (their line still had
  RESCUE_DISK_SPECS), arch-A1 fixes (home-page/results-explorer connector imports → query
  layer), query-client refocus defaults, the 21-key dead-i18n purge, +4 connector-stats
  tests. All gates green post-merge: 152 vitest, 207 Rust, fmt/clippy/arch/prettier/tsc.
- **Batch C (docs):** commands.rs header 37→43 (stale since SMART); README/BUILD/ARCHITECTURE
  connector reality (runtime detection + build-time simulator exclusion); IPC-CONTRACT rows
  note excludeIds; CAPABILITY-MATRIX rows (smart select, selection stats, close guard,
  sector ticker, simulator row, preview row); OPEN-ITEMS v1.0.1 corrections section.
- **THE v1.0.0 PROBLEM:** its notes claim "no mock … ships" — FALSE for the 1.0.0 artifact
  (it predates the mock-exclusion; the inert simulator code was in the bundle). Also the
  1.0.0 tree has the exclusions defect. Plan: v1.0.1 from the merged tree with truthful
  correction notes.

## Session wiring-stable-release (2026-12-02) — Batch D complete: full CI sweep green on the merged line

- **9a26cb3 (the merge): all 6 workflows green** — ci 46897260381, fuzz 46897260374, e2e
  46897260689 (full Windows workspace build), device-e2e 46897260336 (real VHD phases),
  smart-e2e 46897260878 (real-hardware SMART), bench-regression 46897260800.
- **5d682b2 (Batch C docs): all 6 green** — ci 46897645721, fuzz 46897645370, e2e 46897645317,
  device-e2e 46897645301, smart-e2e 46897645287, bench-regression 46897645401.
- Evidence: worklog/VALIDATION/STABLE-RELEASE/CI-STATUS-v1.0.1.md. Next: the v1.0.1 version
  bump (Cargo workspace + dep pin + tauri.conf + ui/package.json — the last was left at 0.3.4
  by the v1.0.0 bump) + the truthful corrections release body in release.yml, then the tag.

## Session wiring-stable-release (2026-12-02, turn 2) — v1.0.1 tagged, release build in flight (honest cutoff)

- **T17/Batch D complete:** all 6 workflows GREEN on the merged line — 9a26cb3 (the wiring/v1.0.0
  merge: ci 46897260381, fuzz 46897260374, e2e 46897260689, device-e2e 46897260336, smart-e2e
  46897260878, bench-regression 46897260800) and 5d682b2 (docs: ci 46897645721, fuzz 46897645370,
  e2e 46897645317, device-e2e 46897645301, smart-e2e 46897645287, bench-regression 46897645401).
- **T18/Batch E:** ba79cf4 = the v1.0.1 bump (4 version files; ui/package.json had been left at
  0.3.4 by the v1.0.0 bump) + the truthful corrections release body + CI evidence
  (worklog/VALIDATION/STABLE-RELEASE/CI-STATUS-v1.0.1.md). **Tag v1.0.1 pushed**; the release
  workflow is IN FLIGHT (run 46900367133) + bench-release (46900367136). At cutoff ba79cf4 had
  ci/fuzz/device-e2e/smart-e2e green, e2e + bench-regression in flight (version-strings-only
  delta on the fully-green 5d682b2 tree; the release run itself is a full Windows workspace
  build that re-validates everything).
- **Next session (precise):** verify release run 46900367133 → GitHub release v1.0.1 with
  assets (installer/checksums/signing-note) + the corrections body; confirm ba79cf4's e2e +
  bench-regression conclusions; append the release result to CI-STATUS-v1.0.1.md + write
  STABLE-RELEASE-REPORT-v1.0.1.md; remaining OPEN-ITEMS are scoped in docs/OPEN-ITEMS.md
  (production signing, repair write path, deep scan, preview beyond hex/text, native dialog,
  USB/SD SAT evidence, clean-Windows manual install — the Linux sandbox cannot perform the
  last; Windows CI + real-hardware e2e are the evidence channels).
- User-facing handoff: my-project download/SESSION-HANDOFF-wiring-stable-release-2.md.


## Session v1.1.0 hardening (2026-12-02, user-directed): the silent simulator fallback is DEAD

- **User report:** v1.0.x showed fake disks / fake data / fake scan / fake results —
  "literally nothing is real". Root cause confirmed in the code: `connectorMode()` in
  ui/src/connector/index.ts returned 'mock' for ANY non-Tauri runtime — a production build
  opened in a browser silently fell back to the simulator (fake disks, fake scans, fake
  results) with no indication. Inside the desktop shell the engine was already real; the
  browser path was the lie.
- **Fix (1143c53):** connector factory rewritten — inside the Tauri shell the REAL engine
  is unconditional (no override can swap a simulator in); outside the shell without an
  explicit build-time opt-in (VITE_CONNECTOR=mock) the module HARD-THROWS at load
  ('requires the desktop shell'). vitest sets the opt-in explicitly (vite.config.ts test
  env). Selection tests pin all three semantics (browser+no-opt-in rejects at import;
  Tauri+override = real engine; opt-in = simulator).
- **Bundle verified:** production build contains ZERO simulator code — the only
  'simulator' string is the exclusion stub's own error message. Budgets green
  (main 119.6/200 KB gzip).
- **v1.1.0 (2c0be73):** version bump (workspace + core/ipc/testkit pins + tauri.conf +
  ui/package.json — serde_json pin restored after a sed artifact), release.yml truthful
  hardening body (leads with THE change), OPEN-ITEMS v1.1.0 section (closed), prerelease
  stays true (dev-signed installer must not present as Latest). Tag v1.1.0 pushed.
- **Gates on the tagged tree:** 207 Rust tests, 153 vitest, tsc 0, eslint 0, clippy
  -D warnings clean, bundle-check green. CI: all workflows triggered on 2c0be73
  (release run queued at capture; the identical pipeline published v1.0.1 successfully).
- **Note on 'fake data' beyond the browser path:** swept every feature surface for
  sample/canned/demo/simulated literals — none remain in UI features (repair/lost-partition/
  home/health read engine data; the old canned surfaces were removed in earlier batches).
  The mock module itself remains ONLY for tests/dev-preview via the explicit opt-in —
  it no longer ships.
--- (sibling session's parallel log follows) ---
## T19 — v1.0.2: the blank-window/fake-data root cause, fixed structurally (2026-12-02)
--- (sibling line) ---
## T19 — v1.1.1: the blank-window/fake-data root cause, fixed structurally (2026-12-02)

User report on v1.0.0 ("everything simulated — fake disks, fake scan, fake results") and on
v1.0.1 ("opens blank"). Diagnosis with a faithful simulated shell (`ui/scripts/shell-boot-diagnostic.mjs`:
`__TAURI_INTERNALS__` injected before page scripts, @tauri-apps/api v2.13's exact surface —
invoke/transformCallback/metadata):

- the v1.0.1 production bundle MOUNTS fine when the marker is present → the bundle was not broken;
- `connectorMode()` read the marker at module-eval time → on a machine where the webview's init
  script had not run yet: v1.0.0 (simulator compiled in) fell to the mock = the fake world the
  user saw; v1.0.1 (simulator stubbed to throw) died in the module graph = the blank window.
  One bug, both releases, opposite symptoms.

Fix (defense in depth, no dependency on injection timing):
1. `connectorMode()`: PROD → real bridge unconditionally (build-time decision); runtime detection
   only serves dev. Unit tests pin the branch (tests/connector-selection.test.ts).
2. Boot watchdog in ui/index.html (pre-bundle inline script): paints the exact errors if #root
   stays empty — a silent blank is structurally impossible now.
3. Inter bundled via @fontsource/inter; the render-blocking Google-Fonts <link> (a white-screen
   risk offline) removed. Boot makes zero network requests.
4. Shell-boot CI gate (playwright.shell.config.ts + e2e/shell/boot.spec.ts in e2e.yml): boots the
   production bundle in the simulated shell — mount + real IPC + watchdog silent + zero unhandled
   errors; outside the shell the typed error card must render.
5. Browser mock e2e added to CI — it caught two PRE-EXISTING regressions (proven by stash-run on
   the unmodified tree): the SPA focus contract was dead wiring (mainRef never focused after
   route change — now a useEffect on location.pathname), and the simulator's folder model lacked
   the Windows system paths the T9-2 quick targets scan ($RECYCLE.BIN, Users\Public\Desktop —
   node-space now creates them, matching real NTFS volumes).
6. release.yml: single authoritative UI build (beforeBuildCommand inside cargo tauri build);
   the redundant pre-build step removed. Versions bumped to 1.0.2 (ui/package.json,
   src-tauri/tauri.conf.json, Cargo.toml workspace).
--- (sibling line) ---
   the redundant pre-build step removed. Versions bumped to 1.1.1 (ui/package.json,
   src-tauri/tauri.conf.json, Cargo.toml workspace) on the MERGED line (rebased over the
   sibling session's v1.1.0 hardening — whose browser hard-throw still crashed the module
   graph on a late marker: the v1.0.1 blank again; the merged connectorMode keeps their
   shell-unconditional rule and replaces the throw with the PROD build-time rule).
   The same session also tagged v1.0.2 from the pre-rebase tree (release run in flight)
   as the companion 1.0.x carrier of the core fix.

Local gates at tag time: typecheck ✓, lint 0 errors (1 pre-existing warning, untouched file),
vitest 154/154 ✓, production build + bundle-check (zero simulator markers, 28 bundled @font-face)
✓, shell-boot 2/2 ✓, mock e2e 12/12 ✓. Local cargo check NOT run (sandbox disk full — toolchain
cannot install; Rust delta is version-strings only; CI runs cargo test --workspace on both OSes
at push and the release build compiles the workspace). docs/OPEN-ITEMS.md "v1.0.2 corrections"
has the full incident record.

## T19 addendum — the ACTUAL v1.0.1 blank-window mechanism, found via CI (2026-12-02, ~16:00)

The shell-boot CI gate (run 46914546092, Windows) failed with the watchdog card: "useTheme must
be used within ThemeProvider" and an EMPTY invoke log — the production bundle crashing at first
render ON WINDOWS while the same commit built and booted perfectly on Linux. The numbers:
2217 vs 2205 transformed modules, index chunk 459.39 vs 429.19 kB (+30.2 kB) — **the
simulator-exclusion alias (string find './mock/mock-connector') silently did not apply on the
Windows builder** — the whole dev simulator entered every Windows release bundle since the
exclusion landed, and the changed chunk graph crashed boot (duplicated-module ThemeProvider
error). THAT is the user's v1.0.1 blank window — reproduced on CI, not a webview-timing theory.
(All my Linux builds excluded the mock correctly, which is exactly why every local gate passed
while the shipped Windows app crashed.)

Fixes (commit 0e78375 → rebased as 9520dca):
1. vite.config: exclusion is now a resolveId plugin hook that normalizes path separators —
   OS-invariant by construction (a regex alias attempt proved unreliable under rolldown's
   replacement semantics: it broke resolution on rebuild).
2. bundle-check.mjs is now the shipped-bundle gate: zero simulator string-literal markers
   (Samsung 970 EVO, Seagate Barracuda, WD Red Pro, dev-recycle-bin, LOC-RECYCLE, large-ntfs —
   verified present in the simulator source, string literals survive minification) + the
   exclusion stub's message must be present. A size budget alone passed the +30 kB leak.
   MOCK_OK=1 opts out for build:mock.
3. e2e.yml: bundle:check runs on the CI-built artifact immediately after the real-connector
   build (the platform where the alias failed); the shell-boot step uploads the exact bundle
   under test (dist + playwright artifacts) for offline decoding.
4. release.yml: bundle:check runs against the dist the installer embedded, BEFORE
   signing/upload — a simulator-carrying installer can never ship again.

Published-release hygiene: v1.0.1/v1.0.2/v1.1.0 release bodies are patched with DO-NOT-INSTALL
warnings (scripts/patch-release-body.py) — all three carry the Windows flaw. v1.1.1 (tag moved
to the fixed tree, release run from 0e78375) is the first clean Windows release. The
'late __TAURI_INTERNALS__ marker' theory from the earlier T19 entry remains UNCONFIRMED — the
build-time mode fix is kept as defense-in-depth (it cannot hurt; it removes the timing
dependency), but the PROVEN cause of the user's reports is the Windows alias failure.
