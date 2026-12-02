# P0 port validation (Task 13)

Every port below is proven by a test on a controlled fixture that pins the
reference's documented behavior, with the corpus citation in the port commit.

| Port (commit) | Reference citation | Proof |
|---|---|---|
| T5 MFT bootstrap @ 95af35b | FUN_18001a3c0 @ :20718, FUN_18001a540 @ :20769, FUN_1800411d0 @ :52109, FUN_180040d70 @ :51895 | fragmented_mft.rs (4): chain walks both fragments, fragment-2 recovery byte-identical (SHA-256 verified), mirror rescue, gate rejection; mft.rs unit: install/dedupe/rebase + map refusal |
| T6 record validation @ 482816f | FUN_180041bb0 @ :52513, FUN_1800411f0 @ :52129, FUN_180041a20 @ :52442, FUN_180046160 @ :55187 | record.rs (6): first-2-tail USN, ToleratedRaw on walk-valid, rejection on walk-broken, plausibility bounds, partial-USA tolerance; seeded_image.rs: torn-outside-attrs salvaged, torn+broken-walk rejected |
| T7 $FILE_NAME @ 143f466 | FUN_1800448b0 @ :54124, FUN_1800434f0 @ :53397, FUN_18001acc0 @ :21186, FUN_180040f20 @ :52006 | filename.rs picker matrix + invalid-char table; attribute.rs gate (9 invalid chars + unparsable); seeded: metafiles with $DATA never listed, root kept |
| T8 viability @ c4c4c36 | FUN_18001acc0 @ :21190-21263 (errata #1/#2/#7), FUN_18001bf30 @ :22233 | seeded_image.rs: fully-reclaimed destroyed (not listed, counted), partial stays listed, size-1023/resident fast path |
| T9 $Bitmap by name @ fcbe3d0 | FUN_1800410e0 @ :52049, FUN_180040d70 @ :51895 | seeded_image.rs: record-6 swap — bitmap found by name, confidence intact |
| T9-fix $Bitmap real form + T7-fix recycle exemption (Task 15 continued, parallel session) | mkntfs.c record-6 builder (AT_DATA), fs/ntfs3/super.c (ntfs_iget5+NAME_BITMAP, unnamed $DATA stream), FUN_18002e5b0 @ :37388-37403, FUN_180044490 @ :53987 | seeded_image.rs (4): the real 0x80 form loads with locations+grading; the legacy 0xB0 form loads; the name-corrupt record-6 structural fallback loads; the recycle-bin subtree stays in results with the $R twin byte-identically recoverable while "System Volume Information" stays filtered |
| T11 recovery-chance @ 701f818 | FUN_14038ac90 @ :605686, FUN_14038b0e0 @ :605920 | size-1023 deleted-reclaimed → High (fast path) in the fast-path test; middle bands bitmap-verified (PARITY-DELTAS D7) |
| T13 lost-file root @ 701f818 | FUN_180037ea0 @ :44708 | orphan path root "File Path Lost/" (build_paths) |

Gates per push: `cargo fmt --check`, `clippy --all-targets -D warnings`, full
workspace suite green (73 tests), `scripts/dev/check-windows.sh` (windows
target clippy) OK. Real-Windows legs: device-e2e.yml runs on every push (the
surgical-delete scenario now simulates a real deletion including $Bitmap
freeing); live statuses at github.com/heicfast/DiskWizard/actions — the runs
of the last pushes (95af35b..701f818) were in flight at session close; their
logs are the next session's first input if any is red.
