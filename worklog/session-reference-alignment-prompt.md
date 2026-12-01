# Session prompt — Reference-aligned behavior agent (DiskWizard ← og-codebase) (token redacted)

Saved at session open per worklog protocol. The GitHub token was provided in-band
for env/git-config use only; it is redacted here and never committed.

---

Senior systems engineer (25+ years), reverse engineering, NTFS recovery engines,
reference-parity implementation.

Align DiskWizard's recovery behavior with the reference product — not by guessing,
but by reading the research corpus (architecture docs, RE raw artifacts, decompiled
sources) and implementing what the reference actually does for: quick scan → deep
scan transition, scan parameters, BitLocker detection/unlock behavior, engine
algorithms, filtering semantics, filesystem reconstruction rules, recovery-chance
calculation. Every behavior change cites the corpus artifact that drove it. Every
behavior change is proven on real Windows against seeded data.

Repos:
- Product (target): https://github.com/heicfast/DiskWizard
- Reference corpus (ground truth): https://github.com/heicfast/easeus-drw-research
- GitHub token (env/git config only, never committed): [REDACTED]

Read both repositories end to end with parallel agents before changing anything.
Every behavior claim is a corpus citation. Every performance claim is a measurement.
No hallucination. No shortcuts.

Phase 0 — Parallel read, then plan

Agents (mandatory, before any change):

· A — Product state: every scan stage, every stage-transition condition, every
  parameter, every filter, every reconstruction rule, every recovery-chance
  formula, every BitLocker code path. → worklog/PRODUCT-BEHAVIOR.md
· B — Corpus scan architecture: the reference's quick scan (what it reads, what it
  emits, when it ends), the transition trigger to deep/advanced scan (automatic,
  user-driven, threshold), the deep scan's own stages, progress computation,
  cancellation, streaming cadence. → worklog/REF-SCAN.md
· C — Corpus parameters: every threshold, size limit, retry count, queue depth,
  buffer size, sector alignment rule, cluster-size assumption, file-count bound,
  time bound. → worklog/REF-PARAMETERS.md
· D — Corpus BitLocker: detection at enumeration, surface behavior (lock icon,
  "encrypted" state), legitimate unlock path (recovery key, password via Windows
  API), refusal behavior for unlocked-but-unreadable volumes, scope of "raw read"
  on a locked volume (should be refused). → worklog/REF-BITLOCKER.md
· E — Corpus engines and algorithms: NTFS parser stages, MFT walk order,
  deleted-record detection, orphan handling, path reconstruction, $UsnJrnl/$LogFile
  use (if any), $Bitmap grading, ADS handling, hard-link handling, sparse handling,
  recovery-chance model and thresholds. Cite decompiled sources with file +
  address. → worklog/REF-ENGINES.md
· F — Corpus filtering: every filter the reference exposes (category, extension,
  date, size, confidence, deleted/live, path glob), the semantics of each, where it
  applies (during scan, after scan, both), how the reference's filters interact,
  the priority order of results. → worklog/REF-FILTERING.md
· G — Corpus filesystem reconstruction: how the reference reassembles the original
  tree, how it names deleted folders, how it handles live children of deleted
  folders, orphans, cycles, empty folders, alternate namespaces ($FILE_NAME 8.3 vs
  long name preference), the reconstructed-files-only option if the reference has
  one. → worklog/REF-RECONSTRUCTION.md
· H — Corpus recovery-chance / confidence grading: the reference's model, its
  inputs, its thresholds, its per-category behavior, its display contract (what the
  UI shows for each grade). → worklog/REF-CONFIDENCE.md
· I — Cross-reference plan: every divergence between DiskWizard's behavior and the
  reference. For each: what the reference does (with citation), what DiskWizard
  does (with code reference), the change required, and the test that proves the
  change. → worklog/PARITY-PLAN.md

Consolidate → push → then implement. Nothing changes before
worklog/PARITY-PLAN.md is pushed as the gate document.

Phase 1 — Implement the reference behavior

Implement in the order the plan establishes, prioritizing behaviors that affect
correctness (scan transition, recovery-chance, reconstruction) before behaviors
that affect presentation (filtering order, UI labels).

· Scan flow: quick scan runs first with the reference's exact scope and
  termination. The transition to deep scan triggers exactly as the reference
  triggers it. Deep scan parameters match the reference's. Progress weighting
  matches the reference's weighting. Cancellation matches the reference's
  cancellation behavior — every stage cancellable, partial results preserved.
· Parameters: every threshold, limit, buffer size, retry count, and alignment rule
  matches the reference — with a citation per constant. Where the reference's value
  is inappropriate for DiskWizard's architecture (e.g., a legacy buffer size on a
  modern device), the divergence is documented in docs/PARITY-DELTAS.md with the
  reason and the measured justification.
· BitLocker: detect encrypted volumes at enumeration. Present them with the
  correct state. Unlock only via the legitimate Windows flow (recovery key or
  password through the OS API); never bypass. Refuse raw read on a locked volume
  with a truthful state. If the reference unlocks via a specific API or shows
  specific UI, match it.
· Engines and algorithms: the parser stages, the MFT walk order, the
  deleted-record detection, the orphan handling, the $Bitmap grading, the
  ADS/hard-link/sparse handling, and the recovery-chance model all match the
  reference's documented behavior, cited per stage.
· Filtering: every filter the reference exposes is present in DiskWizard with the
  same semantics, the same pushdown behavior, the same priority ordering. Filters
  that the reference does not expose are removed or documented as
  DiskWizard-specific additions (with rationale) — no invented filters that change
  the recovery story.
· Filesystem reconstruction: the tree the reference reconstructs — same rules for
  naming, same handling of live children of deleted folders, same handling of
  orphans, same handling of cycles, same naming preference between 8.3 and long
  names, same empty-folder behavior — is the tree DiskWizard reconstructs. If the
  reference has the "reconstructed files with directory structure preserved,
  deleted only" option, DiskWizard has it with the same behavior.
· Recovery-chance calculation: the reference's model, its inputs, its thresholds,
  its per-category behavior, its display contract — matched exactly.

Phase 2 — Validate against the reference

For each behavior change, two validations:

· Unit / fixture validation: a test that reproduces the reference's behavior on a
  controlled fixture. Where the reference can be run against the same image, run
  it and compare the output. Where the reference cannot be run, the corpus
  citation is the standard and the test asserts the documented behavior.
· End-to-end validation on Windows: seeded NTFS image, run DiskWizard's scan,
  confirm the behavior at each stage matches what the reference does. Capture the
  artifacts.

Every validation is captured in worklog/VALIDATION/<behavior>/.

Phase 3 — Document

· docs/PARITY-DELTAS.md — every deliberate divergence from the reference, with
  rationale and measurement.
· docs/BEHAVIOR.md — the aligned behavior, documented, with the corpus citations
  that establish each behavior.
· worklog/REF-*.md files are the extraction record and are preserved.
· docs/ADR/ — an ADR per significant decision (e.g., "why our deep-scan trigger
  differs by X ms" if it does).

Rules

· No guessing. Every behavior change cites the corpus artifact — architecture doc,
  RE raw source, or decompiled source with file + address. No behavior is inferred
  from memory of how recovery "usually" works.
· No hallucination. If the corpus does not document a behavior, DiskWizard's
  current behavior is preserved (if it is sensible) or the gap is recorded in
  worklog/PARITY-PLAN.md as UNRESOLVED — corpus does not document — never invented.
· No behavior change without a test. Every change is proven by a unit test, a
  fixture, or an end-to-end validation on real Windows. No exceptions.
· Reference wins where it is documented. Where DiskWizard currently does something
  different from a documented reference behavior, DiskWizard changes — unless the
  divergence is a documented improvement over a reference weakness, in which case
  it is recorded in docs/PARITY-DELTAS.md with the rationale and the measurement.
· No regression. Every previously working surface still works.
· No shortcuts, no stubs, no TODOs. If a behavior cannot be matched this session,
  disable the surface truthfully and document the gap with precise scope.
· Preserve audit trail.
· Token in env/git config only.
· Push after every coherent unit. Never force-push. main green.

Validation gates

1. worklog/PARITY-PLAN.md produced and pushed before any change.
2. Every behavior change in the plan implemented, tested, and validated.
3. Scan flow matches the reference's quick → deep transition, stage parameters,
   progress weighting, and cancellation.
4. BitLocker detection and unlock path matches the reference's documented
   behavior; locked-volume raw read is refused truthfully; no bypass.
5. Engine algorithms (MFT walk, deleted detection, orphan handling, $Bitmap
   grading, ADS/hard-link/sparse) match the reference's documented behavior.
6. Filtering semantics match the reference's per-filter behavior and priority
   ordering; no invented filters without documented rationale.
7. Filesystem reconstruction matches the reference's tree assembly rules — every
   edge case.
8. Recovery-chance calculation matches the reference's model and thresholds.
9. Every deliberate divergence documented in docs/PARITY-DELTAS.md with citation
   and measurement.
10. End-to-end validation on Windows with seeded data captures every behavior.
11. Full Windows CI green for the right reason.
12. Docs updated: behavior, parity deltas, ADRs.

Final reminder

· The reference is the standard, not a suggestion. Quick → deep transition,
  parameters, BitLocker, engines, filtering, reconstruction, recovery-chance —
  every behavior cites the corpus artifact that establishes it.
· No hallucination. If the corpus does not document a behavior, DiskWizard's
  current behavior is preserved or the gap is recorded as UNRESOLVED. Never
  invented.
· No behavior change without a test. Unit test, fixture, end-to-end — every change
  proven.
· No regression. Every previously working surface still works.
· No shortcuts, no stubs, no TODOs. If a behavior cannot be matched this session,
  disable the surface truthfully and document the gap.
· Deltas are documented. Where DiskWizard deliberately diverges from the reference,
  docs/PARITY-DELTAS.md says why, with a citation and a measurement.
· Work long-horizon. Commit and push often. main green at every push.
