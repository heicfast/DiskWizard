# RELEASE.md — the release process as it actually exists

DiskWizard ships development releases through one tag-triggered workflow,
`.github/workflows/release.yml`. The first release, `v0.1.0-dev.1`, was
published from it on a real Windows runner (run 46857674647, `worklog.md:569-573`).
This document describes that pipeline, the versioning scheme, and the
release-notes honesty rules — no aspirational process.

## Trigger and versioning

- **Trigger:** `push: tags: ['v*']` (`release.yml:2-4`); `contents: write`
  permission (`release.yml:5-7`).
- **Versions today:** workspace 0.1.0 (`Cargo.toml:13`), Tauri app 0.1.0
  (`src-tauri/tauri.conf.json:4`), UI package 0.3.4 (`ui/package.json:4`,
  separate lineage). The NSIS artifact is named from the tauri.conf version
  (e.g. `DiskWizard_0.1.0_x64-setup.exe`, `worklog.md:566`).
- **Version sync is a manual pre-tag step.** There is no automated
  check-version-sync script in the tree (the `check-version-sync.mjs` mentioned
  at `worklog.md:44` belonged to the removed pre-merge scaffold). Before
  tagging: bump `Cargo.toml [workspace.package]` and
  `src-tauri/tauri.conf.json` together in one commit (see BUILD.md).
- **Dev releases are always prerelease** — a dev release must never present as
  "Latest" (`release.yml:71-73`). The flag was first applied post-publish via
  the API and then hard-coded into the workflow (`worklog.md:569`).

## The pipeline (release.yml, windows-latest, 60 min timeout)

1. **Toolchain:** pnpm 10 + Node 24 (`release.yml:18-24`).
2. **UI deps:** `pnpm --dir ui install --frozen-lockfile` (`release.yml:25`).
3. **UI build with the REAL connector:**
   `$env:VITE_CONNECTOR='tauri'; pnpm --dir ui build` (`release.yml:26`) —
   the real IPC adapter is baked in; the mock connector exists only in
   dev/test builds (`e2e.yml:31-34` convention).
4. **NSIS installer:** `cargo install tauri-cli --locked; cargo tauri build`
   (`release.yml:27-28`). Note the workflow comment (release.yml:9-14) claims
   "no mock anywhere"; in practice `beforeBuildCommand`
   (`src-tauri/tauri.conf.json:9`) re-runs the UI build inside this step, and
   `VITE_CONNECTOR` was set only in the previous step's shell — set it for
   this step as well if the real connector must survive that rebuild.
5. **Signing — self-signed DEV certificate, structural gate**
   (`release.yml:29-56`):
   - `New-SelfSignedCertificate -Type CodeSigningCert -Subject
     "CN=DiskWizard Development Signing (self-signed, NOT for production)"`
     (`release.yml:42`) — created and used inside this one runner job.
   - `Set-AuthenticodeSignature` with the DigiCert timestamp server, SHA-256
     (`release.yml:46`) — PowerShell built-in because `signtool.exe` is not
     on the runner PATH (run 46850939919, `release.yml:33-35`).
   - **The hard gate is structural:** every exe must carry a signature by
     exactly the created cert's thumbprint, re-read with
     `Get-AuthenticodeSignature`; a missing or wrong signer throws
     (`release.yml:49-53`).
   - **Chain status is recorded honestly, not gated:** a self-signed cert can
     never chain-validate on an untrusting machine ("terminated in a root
     certificate which is not trusted", run 46854779057) — that state IS
     expected; Windows shows users "Unknown publisher" (`release.yml:36-40`,
     `48`). The real statuses land in `signing-note.txt` (`release.yml:48-56`).
6. **Checksums:** `Get-FileHash -Algorithm SHA256` over the NSIS exes →
   `checksums.txt` (`release.yml:57-59`).
7. **Artifact:** `diskwizard-dev-installer` = exes + checksums + signing-note
   (`release.yml:60-67`).
8. **GitHub release:** `softprops/action-gh-release@v2`, name
   `<tag> — development release`, `prerelease: true`, body per the honesty
   rules below, attaching the same three files (`release.yml:68-91`).

A tag also triggers `bench-release.yml`: the full 13-scenario bench matrix
against the **tagged tree** (release code, not development HEAD), publishing
metrics for `docs/BENCHMARKS.md` (`bench-release.yml:1-3`, `16-24`, `31-32`).

## The v0.1.0-dev.1 chain (four red-to-green iterations)

Recorded at `worklog.md:564-573` — every failure was diagnosed from its
downloaded log and fixed at the root:

| Run (tag) | Failure | Fix |
| --- | --- | --- |
| 46843715980 (2c55ae4) | tauri crate 2.13.0 vs @tauri-apps/api npm 2.12.4 version gate | 72f6221: npm api bumped to 2.13.0, lockfile regenerated |
| 46847304525 (72f6221) | signing/checksum/upload steps globbed `src-tauri\target\`; the workspace puts artifacts in root `target/` | be11de9: paths corrected |
| 46850939919 (be11de9) | `signtool` not on the runner PATH | 9101ad6: `Set-AuthenticodeSignature` |
| 46854779057 (9101ad6) | gate demanded chain Status `-eq 'Valid'` — impossible for a self-signed cert | 2ce2ec7: structural thumbprint gate, chain status recorded truthfully |
| **46857674647 (2ce2ec7)** | — | **RELEASE GREEN** |

Published artifacts (`worklog.md:569`): `DiskWizard_0.1.0_x64-setup.exe`
(2,756,760 bytes), `checksums.txt` (SHA-256
`A435CD4DCCDE4004556B976CE734C5C1515FF1D10B632929309ACD770D7F0E24`),
`signing-note.txt` (cert thumbprint
`882556C34465C1D10F32C1FBD1D5D0E6D6990A31`), prerelease-flagged.

## Release-notes honesty rules

The release body is the contract with the user; it must never claim more than
was validated. The shipped v0.1.0-dev.1 body (`release.yml:74-87`) is the
working example:

1. **State what it is:** "Development release for real-device testing …
   Install on a test machine; do not use on production data."
2. **State the signing reality:** self-signed DEVELOPMENT certificate,
   SmartScreen will warn (expected), verify the SHA-256 in checksums.txt
   before installing.
3. **State what to exercise and what evidence exists:** the surfaces the
   release is meant to test (the Disk Health page across transports,
   including truthful "not available on this transport" states) and the
   evidence runbook (`worklog/VALIDATION/SMART/`, the T16 runbook).
4. **Never claim unvalidated surfaces.** Known limitations stay in the notes
   or in `docs/ROADMAP.md`; deferred surfaces return typed
   `not-implemented` errors in the product rather than silence
   (worklog/PRODUCT-STATE.md §9). What remains open after a release is
   recorded — e.g. T16 real-hardware SMART validation is explicitly the
   user's part, never fabricated (`worklog.md:575`).
