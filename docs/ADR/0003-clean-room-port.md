# ADR 0003 — Clean-room port of reference algorithms (behavior in, code never)

Status: Accepted.
Date: 2026-12-01.
Owners: Task-13 clean-room port session (gate document:
docs/audits/PORT-MATRIX.md; Phase-0 sheets: worklog/PRODUCT-STATE.md,
REF-INVENTORY.md, REF-NTFS.md, REF-LOADERS.md, REF-SIGNATURES.md,
REF-GRADING.md; corpus: heicfast/easeus-drw-research @ be0cfe9).

## Context

DiskWizard (MIT, this repository) builds its recovery behavior from a
reverse-engineering research corpus of a commercial Windows data-recovery
product ("Data Recovery Wizard", EaseUS). The corpus contains multi-tool
static-RE output — Ghidra decompilations (>10M lines of C across ~90
binaries), string tables, extracted configuration data — of proprietary
binaries. This ADR records what that means for licensing and how the port is
performed so the result stays a clean-room re-implementation.

## Licensing state (read before any port)

- **This repository**: MIT (LICENSE). `cargo deny` (deny.toml) enforces the
  permissive allowlist; nothing copyleft or unreviewed enters the tree.
- **The corpus** (`heicfast/easeus-drw-research`): a private research
  artifact. It carries **no open-source license** — no LICENSE/COPYING at the
  repository root. The `og-codebase/License/` directory inside it is the
  *vendor's own shipped EULA folder* (aliyun/cjson/cpprest/… license notices
  for the vendor's third-party components), not a grant of rights over the
  corpus or the vendor's code. **The corpus is not a distributable library
  and is never a build input.** It is ground truth for *behavior* only, read
  in this workspace and cited as evidence.
- **What that means for the port**: no file, fragment, or verbatim text from
  the corpus may be copied into this repository. Only *behavior* —
  algorithms, semantics, and functional constants — crosses over, expressed
  in fresh idiomatic Rust written from understanding.

## The discipline

1. **Read the decompiled source to understand behavior; write fresh Rust from
   understanding.** Never copy decompiled code. Never translate a decompiled
   function line by line. The understanding is of the algorithm and its
   observable behavior; the implementation is idiomatic Rust (ownership,
   `Result` with typed errors, `Option` for absence, iterators where they
   clarify, enums over integer constants where semantics are known, no
   `unwrap()` on user input, no `unsafe` without documented invariants).
2. **Every port cites the corpus artifact** (file + function + address, or
   file + line) in its commit message and, where a behavior is subtle, in a
   code comment pointing at the behavior (not the code). The citation is the
   evidence that the behavior is reference-derived.
3. **Every port is proven**: a unit test against a controlled input that
   asserts the reference's documented observable behavior, plus fixture
   validation on seeded NTFS images, plus the windows-e2e/device-e2e CI legs
   for the real-Windows run (standing constraint: the development sandbox is
   Linux; "real Windows" validation runs through the repo's windows-latest
   CI machinery, as recorded since Task 8).
4. **No hallucination.** If the corpus does not document a behavior, that
   surface is not ported; the gap is recorded as UNRESOLVED in
   docs/audits/PORT-MATRIX.md §5. Current behavior is preserved where sensible,
   with a PARITY-DELTAS entry where the corpus is silent.
5. **No behavior change beyond the port.** Existing working surfaces keep
   working; ports are additive or replace a weaker implementation with the
   reference-equivalent one. Regression suites stay green per push.

## What is ported vs. never ported

**Ported — functional facts of behavior** (each with its corpus citation):

- Algorithm structure: parse walks, fixup chains, viability rules, grading
  inputs and thresholds, ordering rules, filter predicates.
- Functional constants: magic numbers and offsets (`0x454C4946`, record
  header field offsets), bounds and caps (`0x3FF < size` gate, `usa_count`
  bounds), size thresholds (`< 0x400`), sentinel values (sparse run = no
  LCN, the reference's −1 representation mapped to `Option::None`).
- Functional data tables: file-format signature tables (magic bytes are
  public format facts, e.g. `PK\x03\x04`, `%PDF`), extension→category
  membership lists, junk-filter name lists. These are behavioral data the
  observable results depend on; they are reproduced as data with citations,
  not derived from vendor source code text.

**Never ported:**

- Decompiled code text — structure, identifiers, expression, or any verbatim
  fragment.
- Vendor-copyrightable expression: creative UI copy beyond the short
  functional labels the product already mirrors, string tables beyond the
  functional minimum, the vendor's internal code organization.
- The corpus itself as a build input, vendored file, or redistributed
  artifact.

## Divergence policy

Where idiomatic Rust or a deliberate product decision diverges from the
reference's implementation, the divergence is recorded in
docs/PARITY-DELTAS.md with: the behavior, the reference's documented
semantics (citation), the product's semantics, the rationale, and — for
performance claims — a measurement. Observable behavior stays equal unless
the divergence is a deliberate documented improvement. Where the corpus does
not document a behavior the product implements, that is recorded as a
preserve-entry in PARITY-DELTAS (not invented parity).

## Clean-room status of this port

Every Phase-0 sheet was produced by agents reading the corpus and citing
file + function + address; the sheets contain no copied code. The ports that
follow (docs/audits/PORT-MATRIX.md §1–§3) are fresh Rust implementations from
those behavioral descriptions. The audit trail is: corpus citation in commit
+ test proving the behavior + PARITY-DELTAS for every divergence.
