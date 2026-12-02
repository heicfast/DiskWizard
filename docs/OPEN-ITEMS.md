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
