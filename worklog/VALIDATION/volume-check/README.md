# VALIDATION — NTFS volume validation (port-surface-ext 8.7)

Ported: `crates/diskwizard-core/src/ntfs/volume_check.rs` + the
`dryRunRepair` IPC upgrade (the connector's deferred surface now backed by
the reference's checks).

## Evidence base

`worklog/REF-VOLUME-CHECK.md` (Agent D, 2026-12-02):
- Strict DBR validator FUN_1800637c0 @ RawFixer_decompiled.c :68170-68246
  (OEM 8 bytes, 512-multiple bps, reserved 0, spc ∈ powers of two
  {1..0x80}, total ≠ 0, zero-padding fields, 0x55AA) — typed error classes.
- Loose recognizer CNtfsVolume::IsNtfsPartition @ NTFSLib L :19182-19192
  (OEM "NTFS", bps multiple, spc × MFT_LCN < total; no signature test).
- The 6-step CCheckNTFSVolume::CheckVolume FUN_1800045a0 @
  FileSystemCheck F :2758-3049 — steps 1 (0x1001 size), 2 (0x1008 $MFT
  name), 3 (0x1009 mirror "$MFT"-named), 5 (0x100b bitmap); steps 4/6
  UNRESOLVED, not invented.
- CheckMFT FUN_180062bd0 @ R :67742-67966 — $MFT/$MFTMirr LCNs
  re-derived from the records' own $DATA runs (:67875-67876, :67912-67913);
  IsValidRootDir FUN_180063480 @ R :68035-68125 (FILE + flags&3 + ".");
- GetTotalSectors FUN_180063410 @ R :68011-68030 — $Bitmap's $DATA size ×
  8 × spc (FUN_18005ea10's resident/non-resident size rule @ R
  :65345-65373), partition fallback.

## Test matrix (9 unit + 1 bridge; all green)

Unit (`ntfs::volume_check::tests`): the strict validator accepts a
spec-valid boot and rejects EACH of the seven field classes; the loose
recognizer's three legs; the 6-step check on a healthy seeded volume
(empty codes) and the 0x1001 size-mismatch + reference-code identity; the
broken mirror position → 0x1009; the CheckMFT re-derivation of the LCN pair
+ record-0 name + root verdict; is_valid_root_dir's gates (directory flag
leg); total_sectors_from_bitmap's re-derivation.

Bridge (`tests/bridge.rs::repair_dry_run_*`): a healthy MBR-wrapped seed
volume produces NO findings and canApply=false; an spc-corrupted NTFS boot
(the strict validator's class) surfaces the boot-sector-mismatch finding
(and never errors — the short-circuit). The testkit now writes the NTFS
backup boot sector at the volume's last sector (the real-volume shape the
backup probe checks).

## Integration

`dryRunRepair` (state.rs) — previously ad-hoc OEM/signature probes — now
runs the ported checks (strict DBR, loose gate, 6-step, CheckMFT root
verdict, backup probe at the $Bitmap-derived last sector) and maps the
verdicts onto the contract's RepairFinding kinds. The write ops
(FixFromDBR/UpdateDBR/Undo — the corpus's §4-§6 transactional chain) stay
deferred: the Device trait is read-only; scope in docs/ROADMAP.md.

## Interpretation boundaries

`docs/PARITY-DELTAS.md` D29 (6 items).
