# Open items — precise scope (v1.1.0 truthfulness)

## v1.1.0 — the simulator hardening (closed)

The silent simulator fallback (`connectorMode() → 'mock'` for any
non-Tauri runtime) is DELETED (commit 1143c53). The simulator is now
reachable ONLY by explicit build-time opt-in (VITE_CONNECTOR=mock:
vitest, Playwright, `build:mock`); inside the shell the real engine is
unconditional; browser + no opt-in hard-errors at module load. The
shipped bundle contains zero simulator code (bundle-check verified).
Tests pin the semantics: import rejection without opt-in, real-engine
override inside the shell.

## v1.0.0 truthfulness (prior scope)

Deferred capabilities (each disabled TRUTHFULLY in the product — no fake):

1. **Repair write path** — `apply_repair`/`undo_repairs` return typed
   `not-implemented` (engine is read-only on scanned sources). The repair
   page surfaces the engine's verdict verbatim (status 'unavailable' +
   the real message). Dry-run findings ARE real (volume-check walk).
2. **Lost-partition recovery** — the scan itself is real (the same MFT
   walk); partition-table REBUILD is not implemented. The page's CTA runs
   the real scan and never fakes a completed table.
3. **Preview beyond hex/text** — images/pdf/av/office are typed
   `preview-unsupported` ("preview not available"), not simulated.
4. **Deep-walk / carve stages** — quick scan only (MFT walk); see
   docs/ROADMAP.md.
5. **Native file/folder dialogs** — `pick_directory` returns null
   (rfd/webkit2gtk dependency conflict); typed-path inputs +
   `validate_destination` do the real work. The repair queue takes typed
   or dropped real paths.
6. **File Repair content repair** — the repair page is the truthful queue
   + engine verdict surface; no content-repair engine exists.
7. **Installer signing** — self-signed DEV certificate (no production
   identity exists); release notes state it and SmartScreen warns.

Known environmental limits: Linux sandbox cannot build src-tauri (no
webkit2gtk) — Windows CI owns that gate (e2e.yml builds the full workspace).

## v1.0.1 corrections (post-v1.0.0 wiring-merge, 2026-12-02)

The v1.0.0 line and the parallel wiring line merged AFTER the v1.0.0 tag;
v1.0.1 ships the merged tree. Two v1.0.0 facts change:

1. **CLOSED in v1.0.1 — simulator in the shipped bundle.** v1.0.0's notes
   said "no mock, no simulated value ships"; the 1.0.0 artifact predates the
   vite mock-exclusion and still CONTAINED the (inert, unreachable-inside-
   the-shell) simulator code. v1.0.1's production build aliases the
   simulator module to a throwing stub — the installer carries no simulator
   code at all; `pnpm build:mock` exists for dev preview/e2e.
2. **CLOSED in v1.0.1 — recover-all ignored UI exclusions.** `RecoverySelection::All`
   dropped the UI's per-row exclusions at the IPC boundary, so recover-all
   restored files the user had excluded (the count subtracted them; the
   engine did not). `excludeIds` is now honored by both the selection
   resolution and `get_results_stats` (bridge-tested).
3. **CLOSED in v1.0.1 — smart select unified engine-side** (`smart_selection`
   over the full filtered set) and selected-bytes/neededBytes come from the
   engine index, never client estimates over loaded pages.

Everything else carries over from the v1.0.0 scope above.

## v1.1.1 corrections (post-v1.0.1/v1.1.0 user reports, 2026-12-02)

User reports: v1.0.0 "everything is simulated — fake disks, fake scan,
fake results"; v1.0.1 "opens blank". Root cause of BOTH (one bug, two
symptoms): `connectorMode()` consulted the webview's `__TAURI_INTERNALS__`
marker at module-evaluation time. On machines where the webview's init
script had not run by then:

1. **v1.0.0 (fake everything)** — mode resolved `'mock'`, and v1.0.0's
   bundle still contained the simulator → the deterministic fake world
   rendered (fixture disks, tick-driven scan, procedural results).
2. **v1.0.1 (blank window)** — mode resolved `'mock'`, but v1.0.1's
   build-time simulator exclusion had replaced the mock module with a
   stub that throws on construction → the module graph died before React
   mounted → white window, no error.

The repro harness (`ui/scripts/shell-boot-diagnostic.mjs`) boots the exact
production bundle in a faithful simulated shell — with the marker present
the v1.0.1 bundle mounts fine, proving the bundle was correct and the
failure was the selection timing, not the bundle contents.

CLOSED in v1.0.2:

1. **Build-time mode for shipped builds** — `import.meta.env.PROD` → the
   real engine bridge, unconditionally; no runtime detection participates
   in the shipped decision (runtime detection only serves `pnpm dev`).
   Two unit tests pin the branch (PROD + missing marker → real engine).
2. **Boot watchdog** (`ui/index.html`, pre-bundle inline script) — if
   `#root` stays empty or an early error fires, the exact errors are
   painted as a visible diagnostic card. A silent blank window is now
   impossible by construction.
3. **Zero boot network** — Inter is bundled via `@fontsource/inter`; the
   render-blocking Google Fonts `<link>` (a white-screen risk on
   offline/firewalled machines) is gone.
4. **Shell-boot CI gate** (`ui/playwright.shell.config.ts` +
   `ui/e2e/shell/boot.spec.ts`, wired into e2e.yml) — every push boots
   the exact production bundle in a simulated Tauri shell and asserts:
   mount, real IPC invoked (`list_devices`), watchdog silent, zero
   unhandled errors; outside the shell the typed error card renders
   (never blank, never simulator data).
5. **Browser e2e added to CI** — the mock-mode suite caught (and this
   release fixes) two more pre-existing regressions it had found locally:
   the SPA focus contract was dead wiring (`mainRef` never focused after
   route change), and the simulator's folder model lacked the Windows
   system paths (`$RECYCLE.BIN`, `Users\Public\Desktop`) the T9-2 quick
   targets scan — so Recycle Bin quick scans failed in dev preview.
6. **Release pipeline** — one authoritative UI build (inside
   `cargo tauri build` via beforeBuildCommand); the redundant
   pre-build step is gone.

Verification status: all local UI gates green (typecheck, lint, 154 unit
tests, production build + bundle-check, shell-boot 2/2, mock e2e 12/12);
Rust source is untouched by this release (version bump only) — `cargo
test --workspace` runs on both OSes in CI at push, and the release build
itself compiles the workspace. Local cargo check was skipped (sandbox
disk space; noted for honesty, not silently dropped).

## v1.1.1 FINAL root-cause correction (post-CI, 2026-12-02 ~16:00)

The section above documented the late-marker theory. CI run 46914546092
(the shell-boot gate on the Windows runner) PROVED the actual mechanism:
the simulator-exclusion alias (string find './mock/mock-connector') did
not apply on the Windows builder — every Windows release bundle since the
exclusion landed (v1.0.1, v1.0.2, v1.1.0) contained the entire dev
simulator (+30.2 kB, +12 modules), and the changed chunk graph crashed
boot ("useTheme must be used within ThemeProvider", empty invoke log —
the user's blank window, reproduced). Linux builds excluded correctly,
which is why every local gate passed while the shipped Windows app
crashed. Fixed by an OS-invariant resolveId plugin + a real marker gate
(bundle-check: zero simulator string literals + stub message present,
run on the CI-built artifact and pre-signing in the release workflow).
The build-time mode decision is kept as defense-in-depth. v1.0.1/v1.0.2/
v1.1.0 release pages carry DO-NOT-INSTALL warnings; v1.1.1 is the first
clean Windows release.
