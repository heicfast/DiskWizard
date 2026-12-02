# Contributing to DiskWizard

This document codifies the project's conventions so they do not drift again.
Every deviation found in the production-hardening audit
(`docs/audits/AUDIT-NAMING.md`, 2026-12-01) was fixed against these rules; new
code follows them, and review enforces them. When a rule and reality
conflict, fix reality here first — in a commit that changes the rule and the
code together.

## Naming convention

One convention per category. No exceptions without a written exemption in
this file.

1. **Crates:** every workspace member is named `diskwizard-*`.
2. **Rust types:** PascalCase for structs/enums/traits; enum variants
   PascalCase.
3. **Rust traits:** named for the capability they grant, preferring `-er`/
   `-or` nouns (`BlockReader`); established domain capability nouns
   (`Sink`) are allowed.
4. **Rust functions/methods:** snake_case, verb-first (`read_at`,
   `build_paths`). Pure converters may be `noun_to_noun`; getters `get_*`;
   small private helpers may be noun-named when that reads better.
5. **Rust constants:** SCREAMING_SNAKE_CASE, with a source comment citing
   where the value comes from when it encodes an on-disk or wire format
   fact. Function-local constants are exempt from the naming rule, not from
   the comment rule.
6. **Errors:** one enum per domain named `<Domain>Error` with typed variants
   that carry enough context to diagnose the failure (code, operation,
   target). Never map a typed variant to a generic `unknown` code at a
   boundary. Error-code strings are kebab-case and come from the shared
   `ConnectorErrorCode` union in `ui/src/connector/contract.ts` — Rust may
   emit a subset, may not invent codes outside it.
7. **IPC commands:** snake_case, verb-first, named identically on both sides
   of the wire — Tauri 2 does **not** rename commands; only camelCase
   argument keys are converted to snake_case parameters. The Rust command
   name is the `invoke('...')` string.
8. **IPC events:** snake_case, past/present participle when event-like.
   (Today no named events exist: high-frequency progress streams use
   `tauri::ipc::Channel<T>` carrying DTOs.)
9. **IPC DTOs:** every type that crosses the Tauri boundary carries
   `#[serde(rename_all = "camelCase")]` — including nested structs and
   **enum variant fields** (`#[serde(rename_all_fields = "camelCase")]` or
   a per-field `#[serde(rename)]`; enum-level `rename_all` does not apply to
   variant fields). `ui/src/connector/contract.ts` is the camelCase source
   of truth. No exceptions — the first bridge shipped a `node_ids`/
   `nodeIds` mismatch that broke recover-selected silently (audit N-01).
10. **Wire-shape tests:** every DTO gets round-tripped in
    `crates/diskwizard-ipc/tests/bridge.rs` with the exact key spelling the
    TS adapter sends/reads.
11. **Tauri config:** one schema, one product identity, one shell
    (`src-tauri`). `devUrl`/ports must match the Vite config. Config keys
    follow the Tauri 2 schema.
12. **File names:** Rust `snake_case` modules (`<mod>.rs` or
    `<dir>/mod.rs`); TS kebab-case, with two sanctioned exceptions: the
    `.worker.ts` worker suffix and BCP-47 locale-tag i18n files
    (`zh-CN.ts`).
13. **TS:** interfaces/types/classes/components PascalCase; functions
    camelCase verb-first (accessors `nounOf`/`nounFor` allowed); hooks
    `use*`; module-level constant data SCREAMING_SNAKE_CASE; `invoke()`
    appears only under `src/connector/**` (lint-enforced).
14. **Product identity:** the product is **DiskWizard** everywhere
    user-visible (strings, titles, About, installers). No third-party
    trademarks, no second identity. The identifier is
    `com.heicfast.diskwizard`.
15. **Stale-name hygiene:** doc comments, prompts and README claims that
    cite counts/paths are updated in the same commit that changes them.

## Quality gates (run before every push)

From the repository root:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
bash scripts/dev/check-windows.sh   # clippy the cfg(windows) surface for
                                    # x86_64-pc-windows-msvc — Linux clippy
                                    # cannot see it
pnpm --dir ui typecheck && pnpm --dir ui test && pnpm --dir ui build
```

Rules behind the gates:

- No `unwrap()`/`expect()` in production paths (tests and true
  startup-total invariants are the only exceptions, with a comment saying
  why). No `panic!` outside provably-impossible branches.
- Every `unsafe` block carries a `// SAFETY:` comment naming the invariants
  it relies on **and the code that maintains them**.
- No magic numbers: on-disk format offsets, wire limits and thresholds are
  named constants with a comment citing the source (Microsoft docs page,
  spec section, or reference implementation).
- One responsibility per function; a function that parses *and* decides
  *and* reports is three functions.
- Public API carries `///` docs, with `# Errors` and `# Panics` sections
  where applicable.
- Dead code is removed with evidence in the commit message (rg proof of
  zero references), not parked behind `#[allow(dead_code)]`.
- `cargo deny check` (licenses + advisories) must stay green;
  `deny.toml` is committed.

## Windows-specific code

- `cfg(windows)` code is linted for the Windows target before every push
  (`scripts/dev/check-windows.sh`); Linux clippy alone is not a green
  light. The engine crates are pure Rust so the check runs directly; the
  Tauri shell compiles on the Windows CI runner.
- Win32 calls live in the device layer (`device/raw.rs`) and the system
  domain of the bridge; every call, its contract, error surface and
  privilege requirement is documented in `docs/WINDOWS-API.md`. New API ⇒
  new docs row, in the same commit.
- Handles have a single owner with `Drop`; every early-return path closes
  what it opened; no `DuplicateHandle` without a matching close.
- Unbuffered (`FILE_FLAG_NO_BUFFERING`) transfers must be aligned to the
  physical sector size in offset, length, **and buffer address**; if
  alignment cannot be guaranteed, read buffered.

## Worklog protocol

Append to `worklog.md` (never rewrite): task id, agent, work log bullets,
stage summary. Every measurement cites its run id or command; every claim
is a captured measurement or a source citation. Prior worklogs and ADRs
are preserved — sessions add, never overwrite. Token/credential material
never lands in the repository; session prompts are archived redacted.
