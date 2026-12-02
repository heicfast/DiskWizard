# Open items — precise scope (v1.0.0 truthfulness)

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
