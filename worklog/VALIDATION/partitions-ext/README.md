# VALIDATION — EBR chain walk + GPT hardening (port-surface-ext 8.6)

Ported: `crates/diskwizard-core/src/partitions.rs` — the extended-chain
walk and the hardened GPT parse.

## Evidence base

`worklog/REF-PARTITION-EXT.md` §1-§3 (Agent F, 2026-12-02) — every rule
cited at FUN-address level:
- The walk FUN_18002de80 @ Partition_decompiled.c :32060-32133: base
  semantics (first hop absolute, then EBR-relative links against the fixed
  first-EBR base :32119-32121), self-loop guard :32111-32115, iteration cap
  0x31 :32099, read-failure stop :29981-29989, chain terminator
  FUN_18002a570 :29882-29887.
- IsExtended {0x05, 0x0F, 0x85} FUN_18002e150 @ :32165-32178; IsUsed
  FUN_18002e110 @ :32148-32160; logical volumes container-relative
  FUN_18002b280 @ :30139-30155.
- The CExtendMBR structural rule FUN_18000a110 @ :6457-6508 (≥2 data or ≥2
  link entries = invalid EBR, the walk's `< 0` stop).
- The bad-signature MBR = zeroed entries FUN_180009d40 @ :6332-6361.
- MBR "at most one used extended" FUN_1800097d0 @ :6116-6154.
- GPT: header validation FUN_1800078d0 @ :4805-4856 (signature, rev
  0x00010000, HeaderSize 0x5C, reserved 0, MyLBA/AlternateLBA pair,
  usable bounds, entries LBA outside usable, entry size == 0x80), header
  CRC32 FUN_1800078d0 :4834-4845 (poly 0xEDB88320 @ :3977-4005), entries
  CRC FUN_180007b50 :4861-4878, backup detection IsGPTDisk :4166-4234,
  count clamp FUN_180002bd0 :1295-1300, overlap walk FUN_180007720
  :4727-4771 ("Partition overlapped!").

## Test matrix (16 tests, all green)

- MBR primary parse + NTFS boot probe (unchanged behavior pinned).
- GPT parse + probe on a spec-valid image (correct structural fields and
  BOTH CRCs — the fixture computes them with the ported crc32).
- CRC32 standard check value: crc32("123456789") == 0xCBF43926 (pins the
  algorithm family the corpus's 0xEDB88320 table implements).
- Bad MBR signature → EMPTY table, not an error (behavior change from the
  typed error — the reference's zeroed-entry rule).
- Non-NTFS MBR probe fails closed.
- EBR chain: two logical volumes walked (container-relative starts, link
  base-relative resolution, Windows 5+ logical indices).
- Self-loop cycle guard: an EBR linking to itself stops the chain, prior
  volumes kept.
- Iteration cap: a 60-EBR chain truncates at 49 logicals (the 0x31 cap
  counting the MBR as iteration 0).
- Invalid EBR (2 data entries) stops the chain, EBR1's volume kept.
- MBR with two extended entries → corrupt-table parse error.
- Backup GPT serves a damaged primary (last-LBA header, entries CRC ok).
- Both headers damaged → the MBR fallback emits the protective 0xEE entry
  (probe-filtered).
- Header CRC mismatch → backup serves; both mismatched → MBR fallback.
- Entries-array CRC mismatch → MBR fallback.
- Entry size != 0x80 → rejected → MBR fallback.
- Overlapping entries (second starts inside the first) → rejected.

## Interpretation boundaries

`docs/PARITY-DELTAS.md` D28 (7 items): the empty-table behavior change, the
hybrid-BIOS rule's absence, the logical-index convention, the cap
reconciliation, the MBR-validation call-site note, the 0xEE fallback, and
the raised GPT strictness.

## Windows note

The device-e2e workflow (real VHDs, MBR + GPT formatted by diskpart)
exercises parse_partitions on real headers with real CRCs — the runs on
this push are the real-hardware leg.
