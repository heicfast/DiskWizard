# DiskWizard v1.0.0 — stable release session report (2026-12-02)

## Landed this session (all pushed to main, no force-push)

1. **T10 (2e98492)** — real walk-time currentPath (parent-dir path cache,
   honest None) + beforeunload close guard for in-flight scans.
2. **T12 (6017b4e)** — recovery progress real fields (currentFile, failed/
   skipped counts, ETA from real rate), get_recovery_state real options,
   mid-file cancel (typed Error::Cancelled, temp cleanup), real unsubscribe.
3. **T13 (fa406f4)** — repair page: canned 'umar0' samples + fake instant
   'repaired' status GONE; real typed-path queue; Repair-All surfaces the
   engine's typed verdict. Lost-partition: CTA runs the REAL scan; the fake
   scan-completed step flip removed.
4. **T11 (44ff30a)** — smart selection ENGINE-side over the full filtered
   set (smart_selection command; deleted twin beats live — test-pinned).
5. **Merge (96712bc)** — integrated sibling Batch A (f3b2d37): took the
   sibling's superior T10 path-cache + T12 RecoveryPhase monitor; unified
   tree verified: 207 Rust + 148 UI tests green, clippy/fmt/tsc/eslint clean.
6. **T16 (65e763b)** — docs/IPC-CONTRACT.md: all 43 commands generated
   from the registry; channels, error mapping, truthfulness notes.
7. **T14/T15 (79026ad)** — Device.serial = REAL SMART identify serial
   (WMI provenance); dev-panel exposes every implemented scenario.
8. **T18 (919f672 + 9cbb0a5)** — v1.0.0: 3-file version bump, stable
   release semantics (prerelease=false, truthful notes), dependency-pin
   alignment (root-caused the CI red from the initial bump).
9. **T19/T20 (1441dc5)** — docs/OPEN-ITEMS.md (7 truthfully-deferred
   items) + worklog close-out. **Tag v1.0.0 → 9cbb0a5 pushed.**

## CI evidence (Actions API)

- **96712bc: ALL SIX workflows green** (ci, e2e, device-e2e, smart-e2e,
  fuzz, bench-regression).
- **79026ad: ci green** (full batch); remaining workflows queued at capture.
- 919f672 initial red (crate pin mismatch) root-caused and fixed (9cbb0a5).
- **release workflow on the v1.0.0 tag: in progress at capture** (Windows
  runner: NSIS build, self-signed dev cert, SHA-256 checksums, GitHub
  release publish with truthful stable notes).

## Verification summary

207 Rust tests (bridge 25/25 incl. 6 new this session), vitest 148/148,
tsc 0, eslint 0, clippy -D warnings clean, rustfmt applied — all on the
final tree.

## Honest not-finished (needs a follow-up)

1. Verify the release workflow run on tag v1.0.0 finished green and the
   GitHub release artifacts (installer + checksums) are published.
2. Verify remaining CI on 1441dc5/9cbb0a5 (in progress at capture).
3. Install-and-exercise evidence on a clean Windows machine (the release
   NOTES list every surface; the on-machine exercise is CI's Windows
   runner gates + the device-e2e real-volume runs, not a manual capture).

Resume point: this report + worklog.md; check the release run first.


## Final capture (post-wait)

- 1441dc5 (final doc commit): ci, fuzz, device-e2e, smart-e2e, e2e,
  bench-regression — ALL GREEN (verified via Actions API).
- The v1.0.0 release run on the tag was still building at capture
  (Windows runner ~30-40 min; the v0.1.0-dev.1 predecessor published its
  3 assets through the identical pipeline). Next follow-up: verify the
  v1.0.0 release + assets on the Releases page.
