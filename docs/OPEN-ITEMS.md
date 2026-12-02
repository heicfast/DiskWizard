# OPEN-ITEMS — every known open or unfixed item, precisely scoped

Observed 2026-12-02. Scope: every gap named by the Phase-0 sheets and
docs/ROADMAP.md, one line of scope plus a pointer to its source. **[IN
FLIGHT]** marks items owned by the wiring-stable-release session
(worklog/WIRING-PLAN.md — plan status: nothing implemented yet, so treat
these as planned, not done). Unmarked items are deferred engineering or
awaiting external validation. Nothing here is silently faked in shipped
Rust source: zero TODO/FIXME markers; unimplemented surfaces are typed
errors, empty lists, or honest nulls (PRODUCT-STATE §9).

Sources: PRODUCT-STATE §9/§10 · CORE-SURFACE §11 · MOCK-INVENTORY (78
entries, M-xxx ids) · SMART-MATRIX · SMART-REMAINING §5 (G/R items) ·
docs/ROADMAP.md (items 1-4 + deferred list) · WIRING-PLAN (T9-T15) ·
worklog/VALIDATION/SMART/T16-TEST-MACHINE-RUNBOOK.md. Path keys:
`cmds` = src-tauri/src/commands.rs, `ipc` = crates/diskwizard-ipc/src,
`core` = crates/diskwizard-core/src, `ui` = ui/src.

## (a) Engine gaps

| Item | Scope (one line) | Source |
| --- | --- | --- |
| Deep scan unwired (incl. raw tree empty page) | the deep pass is the bitmap-gated free-space sector sweep + RSTR-page anchor + INDX 8-sector block claim + deep-finalize region merge; until it lands, raw-origin tree returns an honest empty TreePage | docs/ROADMAP.md item 1; ipc/results.rs:388-394 |
| Bad-sector map always empty | fixed empty `Vec` in every ScanProgressEvent — no bad-sector detection exists anywhere | PRODUCT-STATE §9 (ipc/dto.rs:78; ipc/state.rs:666) |
| Recovery progress placeholder fields | currentFile/currentFileProgress/failedCount/skippedCount/verifying/etaSeconds are constant None/0 in the broadcast (per-item progress, not per-byte) — the DTO promises more than the machinery fills. **[IN FLIGHT — T12: fill from core or mark truthfully unavailable]** | CORE-SURFACE §11.4 (ipc/results.rs:897-913, 935-959) |
| Mid-file cancel missing | recovery cancellation is per-file only; `read_data`'s run loop has no cancel hook, so one large file cannot be interrupted mid-stream. **[IN FLIGHT — T15.2 cancel hook]** | CORE-SURFACE §11.2 (core/recover/mod.rs:125-148) |
| `Error::Cancelled` dead variant | defined but never constructed by any core path (only ipc's `From` maps it) — kept for the boundary contract. **[IN FLIGHT — T15.3: construct on real cancel paths]** | CORE-SURFACE §11.1 (core/error.rs:18) |
| No incremental session checkpoint | sessions are whole-file `.rsf` JSON reloaded into memory; a resumed scan restarts from record 0 (the old core SQLite SessionStore was removed as dead code) | CORE-SURFACE §11.3, §4; ROADMAP "What is implemented" |
| $ATTRIBUTE_LIST following in scan | entry parsing is implemented and unit-tested; remaining scope: follow entries to extension records for $DATA runs, depth limit 4, visited-set cycle guard, sorted by start_vcn | docs/ROADMAP.md item 2 (core/ntfs/mft.rs) |
| Overlapped sliding-window reader | FILE_FLAG_NO_BUFFERING handle + N-slot OVERLAPPED reads with completion-driven refill; 16 MiB sweep against a physical device — no throughput claims until measured | docs/ROADMAP.md item 4 |

## (b) IPC / contract gaps

| Item | Scope (one line) | Source |
| --- | --- | --- |
| `get_recovery_state` missing options | the IPC response omits the job's RecoveryOptions; the tauri connector substitutes DEFAULT_RECOVERY_OPTIONS after a webview reload. **[IN FLIGHT — T15.4 DTO alignment]** | MOCK-INVENTORY M-074 (ui/connector/tauri/tauri-connector.ts:158-164) |
| Recovery unsubscribe missing | no `unsubscribe_recovery_progress` command exists (the scan domain has a twin); recovery sinks are strong `Arc` refs with `add_sink` only, so they cannot be detached — a leak. **[IN FLIGHT — T12]** | WIRING-PLAN T12; PRODUCT-STATE §2 (cmds:285-296; ipc/results.rs:580, 916) |
| Node-id convention divergence | mock `f{idx}` vs real `mft-<record>` / `cat:{label}` / `{prefix}:volume-{n}` / `mount:{letter}`; ids are opaque strings today — needs a contract test pinning the real format. **[IN FLIGHT — T15.1]** | MOCK-INVENTORY M-073; CORE-SURFACE §11.6 |
| `pick_directory` → None | rfd conflicts with tauri 2.13 webkit2gtk on Linux dependency resolution; native picker deferred (rfd when GTK resolves, or IFileDialog via the windows crate). **[IN FLIGHT — T15.5 native dialog or truthful disabled]** | CORE-SURFACE §11.5; ROADMAP item 3 (cmds:520-528) |
| `Device.serial` always `""` | real serials flow only through SMART's model (WMI MSFT_Disk); the registry Device DTO carries an empty string. **[IN FLIGHT — T15.10 real serial or truthful absence]** | CORE-SURFACE §11.7 (ipc/state.rs:302); SMART-REMAINING G7 |
| Legacy DiskHealth fields without a source | trimEnabled has no provider anywhere (must stay None); diskClass only NVMe→"ssd" else "unknown"; temperatureC f64 conversion point if the adapter is reworked | SMART-REMAINING R11, R12; PRODUCT-STATE §9 (cmds:378-394) |
| Stale command-count comments | cmds header says "36 ops, 37 commands"; PRODUCT-STATE §2 header says 38 (its table lists 39); CORE-SURFACE §6 and the tree say 39 registered commands — update atomically per CONTRIBUTING rule 15 | SMART-REMAINING G9; src-tauri/src/lib.rs:59-99 |

## (c) UI wiring debt — all owned by the wiring session **[IN FLIGHT — WIRING-PLAN T9–T14]**

| Item | Scope (one line) | Source |
| --- | --- | --- |
| Mock is the default connector | anything other than `VITE_CONNECTOR='tauri'` selects MockConnector — dev/preview/Playwright all talk to the simulator; release builds are protected only by the env-var convention. Plan: real connector becomes default, mock demoted to explicit dev/test opt-in, excluded from production bundles (bundle-check) | MOCK-INVENTORY M-001 (ui/connector/index.ts:17-31); WIRING-PLAN §Mock removal mechanics |
| The 78-entry mock/fake inventory | resolutions: 44 REPLACE-REAL / 11 DISABLE-TRUTHFUL / 5 REMOVE-ENTIRELY / 18 MOVE-TO-TEST-SCOPE; concentrated in ui/connector/mock/** plus six feature pages (repair, lost-partition, activation, home, sd-card, recovery) | MOCK-INVENTORY §Summary; WIRING-PLAN §Worklist |
| Fake success flows shipping in every build | worst three: instant client-side "Repair All" (M-038), lost-partition no-scan "Scan Completed" (M-040/M-041), choose-folder invented subfolder tree (M-046) — they fake success even with the real connector active | MOCK-INVENTORY headline 3; WIRING-PLAN T9/T13 |
| Remaining T15 root defects | beforeunload/window-close guard mid-scan undecided (T15.6); RecordingScanSink/RecordingRecoverySink `lock().unwrap()` in the shipped ipc rlib → move to test scope (T15.7, M-063); dev panel omits the failing-disk scenario (T15.8, M-056); hardcoded aria/i18n bypass strings (T15.9) | WIRING-PLAN §Defects to fix at root |
| Mock-era defaults still in product paths | query-client cache defaults tuned for the mock (M-060); SmartSelect ranks only loaded rows client-side (M-052); neededBytes 2.4 MB average-size fallback (M-048); scan-progress sector math hardcodes 512 B (M-051); "C:" system-drive checks (M-049); "Standard recovery engine" euphemism for mock mode (M-055); unbacked backup-page/buy-toast copy (M-059); mock-coupled location ids (M-044/M-045/M-047); NVMe 0.512 magic constant (M-054) | MOCK-INVENTORY; WIRING-PLAN T10–T14 |

## (d) Validation debt

| Item | Scope (one line) | Source |
| --- | --- | --- |
| Real-hardware SMART values (NVMe/SATA/USB/SD) | runner evidence landed (worklog/VALIDATION/SMART/runner-2c55ae4: smart-e2e run 46841797418, commit 2c55ae4) proving the pipeline + honesty contract on real Windows — but the runner disks are SMART-less Azure virtual SAS, so no NVMe health log or ATA table has been parsed from SMART-capable hardware, and USB-bridged/SD/SATA-HDD classes do not exist on Azure runners; all PENDING the user's test machine (per-drive screenshots, source chips, Get-StorageReliabilityCounter + smartctl cross-checks). Note: the folder README "STATUS: PENDING first run" is stale — the run landed in runner-2c55ae4/ | worklog/VALIDATION/SMART/T16-TEST-MACHINE-RUNBOOK.md; runner-2c55ae4/EVIDENCE-SUMMARY.md; SMART-MATRIX |
| USB/SAT ATA-passthrough fallback | SMART-MATRIX's USB cell says "implemented but untested"; SMART-REMAINING G3 says unimplemented — the tree agrees with G3 (no ATA-passthrough code in core/smart/win.rs; `Win32_Storage_IscsiDisc` declared but unused, core Cargo.toml:21-30). Implement the passthrough or trim the feature + fix the matrix cell | SMART-REMAINING G3 vs SMART-MATRIX (disagreement; newer/code wins) |
| WMI power_on_hours UInt16-capped | documented cap, widened at read; record in SMART-MATRIX | SMART-REMAINING G8 (core/smart/wmi.rs:89, 280) |
| BusType 15/16 mapping divergence | `Sd` in the adapter-descriptor domain vs `Virtual` in the WMI domain; cross-check on hardware and record the winner in SMART-MATRIX | SMART-REMAINING G6 (core/smart/win.rs:186 vs wmi.rs:143) |
| WQL reliability-counter route unverified on SMART-capable hardware | direct enumeration of MSFT_StorageReliabilityCounter on real disks (the runner proved the association query executes live; values need SMART-capable hardware) | SMART-REMAINING R13; runner-2c55ae4/EVIDENCE-SUMMARY.md |
| Bench baseline.json bootstrap | unpopulated ("BOOTSTRAP: no completed full benchmark run has populated values yet"); the regression gate treats every metric as a record-candidate, never a silent pass/fail; first green bench-full run populates it via a reviewed commit. Linux reference runs (TSK, ntfs-recover, mft-rescue) recorded NOT-COMPARABLE | PRODUCT-STATE §6/§9; tests/bench/baseline.json:5 |
| Clean-Windows install validation of the stable release | install v0.1.0-dev.1 on a clean Windows machine (self-signed DEV cert; elevation prompt expected), exercise every drive, cross-check values, report failures as issues; the stable release ships only when the wiring session's gates 2–12 pass — all pending | worklog/VALIDATION/SMART/T16-TEST-MACHINE-RUNBOOK.md; WIRING-PLAN §Gate status |

Resolved since the SMART-REMAINING research sheet (recorded to avoid
re-chasing): G1 production provider — landed as `WindowsSmartProviders`
(ipc/health.rs:14-105); G2 get_health fate — kept as the honest legacy
adapter (cmds:330-394); R14 wmi-crate msvc build — proven by the runner
run above (WMI path built and executed on windows-latest).

## (e) Deferred product surfaces

| Item | Scope (one line) | Source |
| --- | --- | --- |
| Licensing / activation | no backend command exists; the dialog is UI-only chrome. UI side is wiring-session worklist **[IN FLIGHT — M-042 fallback key REMOVE, M-043 DISABLE-TRUTHFUL or REMOVE]**; the backend stays deferred (connector contract has no home for licensing — decision needed before wiring) | PRODUCT-STATE §9; ROADMAP deferred list |
| File repair | photo/document/video repair is product intent only — no code exists; the repair-page queue is canned samples **[IN FLIGHT for the UI side — T13]** | ROADMAP deferred list; MOCK-INVENTORY M-037 |
| Non-NTFS filesystems | FAT12/16/32, exFAT, ext2/3/4, HFS+, Btrfs, ZFS, ReFS — partition enumeration first (MBR+EBR+GPT done), then one filesystem at a time behind the same Device + scan/recover traits | ROADMAP deferred list |
| Cloud destinations | placeholder Cloud tab with no provider; wiring session decides DISABLE-TRUTHFUL vs REMOVE **[IN FLIGHT for the UI side]** | MOCK-INVENTORY M-50 |
| Further ROADMAP deferrals | exact scopes in docs/ROADMAP.md: VSS/LVM/LDM/imaging, USN journal backfill, result-group presentation contract (Reconstructed/File Path Lost engine semantics + recycle result group), Windows 7 SP1 target (toolchain-blocked), MSIX/NSIS packaging rebuild | ROADMAP |

## (f) Documentation debt **[IN FLIGHT — WIRING-PLAN T4/T16/T19, from DOC-INVENTORY]**

- 8 of 10 CREATE-MISSING docs remain: ARCHITECTURE.md, BUILD.md, TESTING.md,
  RELEASE.md, SECURITY.md, SCOPE.md, docs/IPC-CONTRACT.md (39 commands +
  2 channels, error map, cancellation), docs/audits/ —
  docs/CAPABILITY-MATRIX.md and docs/OPEN-ITEMS.md were created by this pass.
- UPDATE 5: README (line 14 SQLite claim → `.rsf` JSON), CORE-STATE,
  DB-SURVEY (mark Part 1 historical), UI-SURFACE, ROADMAP.
- MARK-HISTORICAL ~17 sheets → docs/audits/ with headers; DELETE 4
  placeholders/duplicates.

Companion doc: docs/CAPABILITY-MATRIX.md maps each of these to the
user-facing surface it affects and its current honest status.
