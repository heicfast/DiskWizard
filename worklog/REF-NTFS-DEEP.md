# REF-NTFS-DEEP — MFT-corruption recovery pipeline extraction (Phase-0, Agent B)

Date: 2026-11-30. Scope: algorithm extraction from two reference repos for DiskWizard
(Windows NTFS file-recovery engine, pure Rust). All citations are `file:line` against the
read-only checkouts under `/home/z/my-project/refs/`. "NR" = ntfs-recover, "MR" = mft-rescue.
Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content); 0/0 corpus citations resolve (this sheet cites only the external ntfs-recover / mft-rescue reference repos under `/home/z/my-project/refs/`, not the corpus).

---

## 0. Repo stats

### 0.1 `ntfs-recover` (mjgil-rust/ntfs-recover) — local: `/home/z/my-project/refs/ntfs-recover`

- **Language:** Rust 100% of source (edition 2021, `Cargo.toml`).
- **LOC (cloc-style `find … | wc -l`):** 4,005 lines across 16 `.rs` files in `src/`
  (`find src -name '*.rs' | xargs wc -l` → 4005 total). Largest: `src/repairer.rs` 858,
  `src/scanner.rs` 566, `src/rebuilder.rs` 391, `src/main.rs` 388, `src/extractor.rs` 349.
  Plus 54 lines of shell in `tests/create_test_image.sh`.
- **License:** BSD Zero Clause (0BSD). LICENSE header, verbatim:
  > "BSD Zero Clause License
  > Permission to use, copy, modify, and/or distribute this software for
  > any purpose with or without fee is hereby granted."
- **Last commit:** `2026-05-08 15:28:05 -0500` (`git log -1 --format=%ci`), subject
  "add license" (prior: "fix ntfs-3g parsing").
- **What it does:** A Rust CLI (`rust-ntfs-recover`) that recovers files from NTFS volumes
  whose `$MFT`/`$MFTMirr` data-run lists are too corrupted for chkdsk/ntfsfix/TestDisk.
  Four phases, each independently resumable via a binary `.rntfs` index: (1) `scan` —
  brute-force whole-disk scan at record-size boundaries for `FILE` signatures, rayon-
  parallel, fixing up USA and collecting every candidate record; (2) `list`/`extract` —
  rebuild the directory tree from `$FILE_NAME` parent references (handling duplicates,
  orphans, cycles, extension records) and copy file contents out via decoded data runs or
  resident data; (3) `repair` — reconstruct the `$MFT`'s own fragment map either from
  record 0's parsed runs or by delta-grouping all scanned records, re-encode the runs and
  patch them in-place into MFT record 0 (optionally also `$MFTMirr`), leaving ntfsfix to
  finish. Targets Linux raw devices or images (`/dev/nvme1n1p1`), up to 4+ TB volumes.

### 0.2 `mft-rescue` (hasithahaththella/mft-rescue) — local: `/home/z/my-project/refs/mft-rescue`

- **Language:** Python 3.10+ (standard library only; no third-party deps, per README line 33).
- **LOC:** 1,154 lines across 4 `.py` files + 1 empty `__init__`: `recovery/ntfs_recover.py` 655,
  `recovery/image_disk.py` 307, `tests/test_ntfs.py` 190, `recovery/__init__.py` 2.
- **License:** MIT. LICENSE header, verbatim:
  > "MIT License
  > Copyright (c) 2026 Hasitha Haththella
  > Permission is hereby granted, free of charge, to any person obtaining a copy
  > of this software and associated documentation files (the "Software"), to deal
  > in the Software without restriction…"
- **Last commit:** `2026-05-10 23:03:02 +1200` (`git log -1 --format=%ci`), subject
  "Initial commit: read-only NTFS recovery + ddrescue-style imager".
- **What it does:** A Windows-focused, strictly read-only recovery kit with two modules.
  `recovery/image_disk.py` is a ddrescue-style forensic imager: clones `\\.\E:` or an image
  file to a flat `.img` on a different volume in 1 MiB chunks, falls back to 512-byte
  sector reads on error (zero-filling and logging bad ranges), and checkpoints progress to
  `<out>.progress.json` for `--resume`. `recovery/ntfs_recover.py` targets volumes whose
  boot sector is destroyed but whose MFT is intact: it auto-detects the MFT record size,
  does a single-pass record-size-aligned scan for `FILE` records with mandatory USA fixup,
  parses `$FILE_NAME`/`$DATA` (resident + non-resident runlists), rebuilds the tree from
  parent references with an `__orphans__/` fallback, filters by extension/regex/max-size,
  and writes recovered files (with mtime restored) to a different drive. It never repairs
  anything — no `$MFT` patching, no mirror handling.

### Coverage matrix

| Item | ntfs-recover | mft-rescue |
|---|---|---|
| 1 Brute-force FILE scan | YES (parallel, resumable) | YES (single pass) |
| 2 USA fixup | YES (error ignored in scan path) | YES (mandatory — rejects torn) |
| 3 $FILE_NAME parsing | YES | YES |
| 4 $DATA / runlist decode | YES | YES |
| 5 Tree reconstruction | YES (`__ORPHANED__`/`__CYCLE__` prefixes) | YES (`__orphans__/` dir) |
| 6 Resumable index | YES (`.rntfs` v4, back-compat v3/v2/legacy) | Scan: NO. Imager progress JSON: YES |
| 7 $MFT run rebuild + in-place patch | YES | NOT PRESENT |
| 8 Record size / MFTMirr / seq | Boot sector + defaults; mirror write-only; seq for dedup | Header-diff detection; no mirror; seq unused for dedup |
| 9 Cancellation/bounding | Structural bounds only, no cancel API | Structural bounds only, no cancel API |

---

## 1. Brute-force FILE record scan

### 1.1 ntfs-recover

Entry: `src/scanner.rs:211 scan_device()`. Geometry comes from the boot sector
(`src/scanner.rs:180 read_boot_sector`), with hard defaults if it cannot be parsed
(`src/scanner.rs:219-222`): sector 512, cluster 4096, record 1024, `mft_start_offset = 0`.
The main loop (`src/scanner.rs:263-296`) reads 64 MiB chunks (`CHUNK_SIZE`,
`src/scanner.rs:16`) and hands 1 MiB sub-chunks to rayon (`par_chunks(sub_size)`,
`src/scanner.rs:276-279`). The scan always starts at device offset 0 and walks every
`record_size` bytes — the stride, not the MFT's own runlist, drives discovery:

```rust
// src/scanner.rs:314-358  fn scan_chunk(...)
    let mut records = Vec::new();
    let mut pos = 0;

    while pos + record_size <= chunk.len() {
        let slice = &chunk[pos..pos + record_size];
        if has_file_signature(slice) && validate_mft_record(slice) {
            let mut raw = slice.to_vec();
            match parse_mft_record(&mut raw, sector_size) {
                Ok(header) => {
                    let disk_offset = base_offset + pos as u64;
                    let mft_num = if let Some(logical) = resolve_mft_record_number(disk_offset, fragments, cluster_size, mft_record_size) {
                        logical
                    } else if header.mft_record_number != 0 {
                        header.mft_record_number as u64
                    } else {
                        disk_offset / record_size as u64
                    };

                    records.push(ScannedRecord { disk_offset, mft_record_number: mft_num, /* … */ });
                }
                Err(e) => { debug!("Parse fail at {:#x}: {}", base_offset + pos as u64, e); }
            }
        }
        pos += record_size;
    }
```

Line 355 `pos += record_size;` is the stride; `has_file_signature` (`src/parser/mft_record.rs:44-47`,
`buf[0..4] == b"FILE"`) is the magic test. Candidate validation is `validate_mft_record`
(`src/parser/mft_record.rs:115-134`), the only sanity gate:

```rust
// src/parser/mft_record.rs:115-134
pub fn validate_mft_record(buf: &[u8]) -> bool {
    if buf.len() < 48 || &buf[0..4] != FILE_SIGNATURE {
        return false;
    }
    // Sanity check: allocated size should be reasonable (≤ 4096 for typical records).
    let allocated = u32::from_le_bytes([buf[0x1C], buf[0x1D], buf[0x1E], buf[0x1F]]);
    if allocated == 0 || allocated > 4096 {
        // Most MFT records are 1024, some could be up to 4096.
        // If > 4096, suspicious but not necessarily invalid. Let's accept up to 65536.
        if allocated > 65536 {
            return false;
        }
    }
    // First attribute offset should be within the record.
    let first_attr = u16::from_le_bytes([buf[0x14], buf[0x15]]);
    if first_attr < 0x30 || first_attr as u32 >= allocated {
        return false;
    }
    true
}
```

Fields checked: minimum length 48, `FILE` magic, allocated size (header offset `0x1C`),
first-attribute offset (header offset `0x14`) in `[0x30, allocated)`. Record-number
resolution order (`src/scanner.rs:332-339`): (1) map the disk offset back through the MFT
fragment table (`resolve_mft_record_number`, `src/scanner.rs:158-176`), (2) else the
header's own `mft_record_number` at `0x2C`, (3) else `disk_offset / record_size`.

Note the `allocated == 0` case is NOT rejected by the first branch (it falls into the
inner `if allocated > 65536` which is false for 0); it is only caught accidentally by the
`first_attr as u32 >= allocated` test at line 130. Also note the USA fixup is applied
*after* acceptance and its failure is swallowed (see §2.1), so this validation is much
weaker than it looks — `FILE` bytes inside ordinary file data with a plausible header
pass the gate.

### 1.2 mft-rescue

Entry: `recovery/ntfs_recover.py:420 scan_mft()`. Single pass, 16 MiB buffers
(`BUF_SIZE`, line 428), only record-size-aligned offsets, fixup must succeed for a record
to count at all (line 448 `parse_record` → `_apply_fixup` returns False → `None`):

```python
# recovery/ntfs_recover.py:432-459
    while offset < total:
        want = min(BUF_SIZE, total - offset)
        try:
            buf = src.read(want)
        except OSError as e:
            log.warning("Read error at %d: %s. Skipping 1 MiB.", offset, e)
            offset += 1 << 20
            src.seek(offset)
            continue
        if len(buf) < want:
            buf = buf + b"\x00" * (want - len(buf))

        # Process record_size-aligned positions only
        for local in range(0, len(buf) - record_size + 1, record_size):
            if buf[local : local + 4] != FILE_SIG:
                continue
            rec = parse_record(buf[local : local + record_size], record_size)
            if rec is None:
                continue
            rec.raw_offset = offset + local
            if rec.base_ref == 0:
                # base record
                if rec.rec_num not in records or rec.in_use:
                    records[rec.rec_num] = rec
                found += 1
            else:
                base = rec.base_ref
                extension_targets.setdefault(base, []).append(rec)
```

`parse_record` (`recovery/ntfs_recover.py:180-292`) checks `len(rec_bytes) < expected_size
or rec_bytes[:4] != FILE_SIG` (line 181) and requires `_apply_fixup` success (line 184).
Extension records (base_ref != 0) are collected separately and merged later
(lines 471-477). Base-record dedup at line 454 is last-in-use-wins (see §8.2 weakness).

**Shared weakness (alignment):** both scanners assume MFT records are aligned to
`record_size` from device offset 0 (`scanner.rs:326/355`; `ntfs_recover.py:445`). This
holds when `mft_start_cluster * cluster_size` is a multiple of `record_size` (true for
typical 4096-byte clusters), but can miss every record on unusual geometry (512-byte
clusters with an odd MFT start cluster). DiskWizard should scan at 512-byte alignment or
probe both alignments.

---

## 2. USA (update sequence array) fixup

### 2.1 ntfs-recover

`src/parser/fixup.rs:15-60 apply_fixup_array(buf, usa_offset, usa_size, sector_size)`.
Signature word = USA[0]; `num_sectors = usa_size - 1`; each sector's last 2 bytes must
equal the signature or the record is reported torn; the saved original word from USA[1+i]
is written back:

```rust
// src/parser/fixup.rs:21-57
    if usa_size < 2 {
        return Ok(());
    }
    // Read the expected signature (first word of the USA).
    let signature = read_u16_le(buf, usa_offset)?;
    // Each subsequent word corresponds to one sector.
    let num_sectors = usa_size - 1;
    for i in 0..num_sectors {
        let sector_end = (i + 1) * sector_size - 2;
        if sector_end + 2 > buf.len() {
            // Record is shorter than expected; stop here.
            break;
        }
        // Read the current value at the sector boundary.
        let found = u16::from_le_bytes([buf[sector_end], buf[sector_end + 1]]);
        if found != signature {
            return Err(ParseError::FixupMismatch { sector: i, expected: signature, found });
        }        // Read the original value from the USA.
        let original_offset = usa_offset + 2 + i * 2;
        let original = read_u16_le(buf, original_offset)?;
        // Restore the original bytes.
        let orig_bytes = original.to_le_bytes();
        buf[sector_end] = orig_bytes[0];
        buf[sector_end + 1] = orig_bytes[1];
    }
    Ok(())
```

Torn-record semantics: `FixupMismatch` (`src/parser/error.rs:17-22`) is the "torn"
signal. **BUT** the caller discards it — `src/parser/mft_record.rs:99-112`:

```rust
// src/parser/mft_record.rs:104-109
    // Apply fixup array (best-effort: if it fails, we still return the header
    // but log a warning via the error).
    let _ = apply_fixup_array(
        buf,
        header.usa_offset as usize,
        header.usa_size as usize,
        sector_size,
    );
```

So during scan a record whose sector-tail USNs do NOT match is still accepted, with the
last 2 bytes of each sector left as the (torn) signature instead of the original data.
Records are only "rejected as torn" in effect by downstream attribute-parsing failures.
Also no bounds check on `usa_offset` itself here (a huge `usa_offset` is caught only by
`read_u16_le`'s BufferOverflow inside the loop). The repair path re-implements fixup
removal/application by hand and only *warns* on mismatch (`src/repairer.rs:499-504`).

### 2.2 mft-rescue

`recovery/ntfs_recover.py:66-88 _apply_fixup(rec, sector_size=512)` — same algorithm but
strictly validating, and a torn record kills the whole record (returns False →
`parse_record` returns None → record dropped):

```python
# recovery/ntfs_recover.py:66-88
def _apply_fixup(rec: bytearray, sector_size: int = 512) -> bool:
    """Apply NTFS Update Sequence Array fixup. Returns True on success."""
    if len(rec) < 0x30:
        return False
    usa_off = struct.unpack_from("<H", rec, 0x04)[0]
    usa_count = struct.unpack_from("<H", rec, 0x06)[0]
    if usa_off == 0 or usa_count < 2:
        return False
    if usa_off + usa_count * 2 > len(rec):
        return False
    usn = bytes(rec[usa_off : usa_off + 2])
    sectors = usa_count - 1
    if sectors * sector_size > len(rec):
        return False
    for i in range(sectors):
        end = (i + 1) * sector_size
        if end > len(rec):
            return False
        if bytes(rec[end - 2 : end]) != usn:
            return False  # corrupted record
        replacement = rec[usa_off + 2 + i * 2 : usa_off + 4 + i * 2]
        rec[end - 2 : end] = replacement
    return True
```

This version bounds-checks `usa_off`/`usa_count` against the record length (lines 74-79),
which the Rust one does not. Exact steps (both repos): read USN offset (`0x04`) and count
(`0x06`); USN signature = word at `usa_off`; for each sector i in `0..usa_count-1`,
compare the u16 at `(i+1)*sector_size-2` against the signature; on equality restore the
word stored at `usa_off + 2 + 2*i`. `usa_count` is in 16-bit words *including* the
signature word (`fixup.rs:12-13` doc comment).

---

## 3. $FILE_NAME parsing

### 3.1 Parent reference, namespace, name decoding (ntfs-recover)

`src/parser/filename.rs:53-109 parse_filename_attr(content)`. Struct layout in
`src/parser/filename.rs:10-38` (fields incl. `parent_reference`, `parent_record_number`,
`parent_sequence`, `namespace`, `filename`). Decode of the parent reference and the
UTF-16LE name:

```rust
// src/parser/filename.rs:62-92
    let parent_reference = read_u64_le(content, 0x00)?;
    let parent_record_number = parent_reference & 0x0000_FFFF_FFFF_FFFF;
    let parent_sequence = ((parent_reference >> 48) & 0xFFFF) as u16;

    let created = read_u64_le(content, 0x08)?;
    let modified = read_u64_le(content, 0x10)?;
    let mft_modified = read_u64_le(content, 0x18)?;
    let accessed = read_u64_le(content, 0x20)?;
    let allocated_size = read_u64_le(content, 0x28)?;
    let real_size = read_u64_le(content, 0x30)?;
    let flags = read_u32_le(content, 0x38)?;
    // 0x3C is reparse/EA — skip.
    let filename_length = read_u8(content, 0x40)?;
    let namespace = read_u8(content, 0x41)?;

    // Filename: UTF-16LE characters starting at offset 0x42.
    let name_bytes_needed = filename_length as usize * 2;
    if 0x42 + name_bytes_needed > content.len() {
        return Err(ParseError::BufferOverflow { /* … */ });
    }
    let name_slice = &content[0x42..0x42 + name_bytes_needed];
    let utf16: Vec<u16> = name_slice
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let filename = String::from_utf16_lossy(&utf16);
```

So: record number = low 48 bits (`& 0x0000_FFFF_FFFF_FFFF`), sequence = high 16 bits
(`>> 48`), name length (chars) at `0x40`, namespace at `0x41`, name UTF-16LE from `0x42`,
decoded with `from_utf16_lossy`. Namespace constants `NS_POSIX=0, NS_WIN32=1, NS_DOS=2,
NS_WIN32_DOS=3` (`src/parser/filename.rs:4-7`); predicates `is_win32_name`/`is_dos_only`
at `src/parser/filename.rs:41-49`. **Which name wins when several $FILE_NAME attributes
exist** — `src/rebuilder.rs:186-208 parse_record_to_entry()`, the "dominated" rule:

```rust
// src/rebuilder.rs:189-200
                        let dominated = match &best_filename {
                            None => true,
                            Some(existing) => {
                                if existing.is_dos_only() && !fn_attr.is_dos_only() {
                                    true
                                } else if fn_attr.is_win32_name() && !existing.is_win32_name() {
                                    true
                                } else {
                                    false
                                }
                            }
                        };
```

i.e. the first non-DOS name replaces a DOS-only one; any Win32 name replaces a non-Win32
one; otherwise the first stays. Note `parent_sequence` is parsed but **never compared**
against the parent record's actual sequence number anywhere in the repo.

### 3.2 mft-rescue

Same on-disk layout, decoded inline in `parse_record`, `recovery/ntfs_recover.py:228-250`:
`parent_ref = struct.unpack_from("<Q", content, 0)[0] & 0x0000_FFFF_FFFF_FFFF` (line 229),
sizes at `0x28/0x30`, `nlen = content[0x40]`, `nspace = content[0x41]`, name
`content[0x42 : 0x42 + nlen*2].decode("utf-16-le", errors="replace")` (line 235).
Name selection is explicit and ordered, `_pick_name` at `recovery/ntfs_recover.py:306-317`:

```python
# recovery/ntfs_recover.py:306-317
def _pick_name(rec: MftRecord) -> tuple[str, int] | None:
    """Pick best filename. Prefer Win32 / Win32_DOS, fall back to POSIX, last DOS."""
    if not rec.names:
        return None
    by_ns: dict[int, FileNameAttr] = {}
    for n in rec.names:
        by_ns.setdefault(n.namespace, n)
    for ns in (NS_WIN32_DOS, NS_WIN32, NS_POSIX, NS_DOS):
        if ns in by_ns:
            return by_ns[ns].name, by_ns[ns].parent_ref
    n = rec.names[0]
    return n.name, n.parent_ref
```

Priority: Win32+DOS (3) > Win32 (1) > POSIX (0) > DOS (2); within a namespace the first
seen wins (`setdefault`). mft-rescue keeps *all* names per record and picks at path-build
time; ntfs-recover picks once during record parsing. mft-rescue also sanitizes the chosen
name for the filesystem (`_sanitize_name`, `ntfs_recover.py:58-63`, regex
`[<>:"/\\|?*\x00-\x1f]` → `_`); ntfs-recover sanitizes only at extraction time
(`src/extractor.rs:259-273`).

---

## 4. $DATA parsing: resident vs non-resident, runlist decoding

### 4.1 Attribute headers (ntfs-recover)

`src/parser/attributes.rs:90-131 parse_attribute()` — common header: type u32 @+0x00,
length u32 @+0x04 (`length < 16 || length > 0x10000` rejected, line 97), non-resident
flag u8 @+0x08, name length u8 @+0x09, name offset u16 @+0x0A, flags u16 @+0x0C,
attribute id u16 @+0x0E. Resident part (`src/parser/attributes.rs:133-140`): content
length u32 @+0x10, content offset u16 @+0x14. Non-resident part
(`src/parser/attributes.rs:142-160`):

```rust
// src/parser/attributes.rs:142-149
fn parse_non_resident_header(buf: &[u8], offset: usize) -> Result<NonResidentData, ParseError> {
    let start_vcn = read_u64_le(buf, offset + 0x10)?;
    let end_vcn = read_u64_le(buf, offset + 0x18)?;
    let data_runs_offset = read_u16_le(buf, offset + 0x20)?;
    let compression_unit = read_u16_le(buf, offset + 0x22)?;
    let allocated_size = read_u64_le(buf, offset + 0x28)?;
    let real_size = read_u64_le(buf, offset + 0x30)?;
    let initialized_size = read_u64_le(buf, offset + 0x38)?;
```

Attr type constants: `$STANDARD_INFORMATION 0x10`, `$ATTRIBUTE_LIST 0x20`, `$FILE_NAME
0x30`, `$DATA 0x80`, end marker `0xFFFFFFFF` (`src/parser/attributes.rs:5-11`).
Iteration is best-effort, stopping at the first bad attribute
(`src/parser/attributes.rs:165-202 iterate_attributes`, breaks on `parse_attribute`
error, guards `offset + 4 > buf.len()`).

### 4.2 Runlist decoding with signed LCN deltas (ntfs-recover)

`src/parser/data_runs.rs:25-100 decode_data_runs()`. Header byte: low nibble = length-
field size, high nibble = offset-field size; 0x00 terminates; offset field is a **signed
relative** LCN delta accumulated across runs; `offset_bytes == 0` = sparse run:

```rust
// src/parser/data_runs.rs:35-96
        let header = buf[pos];
        if header == 0 { break; }
        pos += 1;

        let length_bytes = (header & 0x0F) as usize;
        let offset_bytes = ((header >> 4) & 0x0F) as usize;

        if length_bytes == 0 || length_bytes > 8 {
            return Err(ParseError::InvalidDataRun { /* invalid length byte count */ });
        }
        // Read cluster count (unsigned).
        let cluster_count = read_uint_le(buf, pos, length_bytes)?;
        pos += length_bytes;

        if cluster_count == 0 {
            // Zero-length run is unusual; skip.
            if offset_bytes > 0 { pos += offset_bytes; }
            continue;
        }

        if offset_bytes == 0 {
            // Sparse run: no offset, data is all zeros.
            runs.push(DataRun { cluster_offset: 0, cluster_count, is_sparse: true });
        } else {
            if offset_bytes > 8 {
                return Err(ParseError::InvalidDataRun { /* invalid offset byte count */ });
            }
            // Read cluster offset (signed, relative to previous).
            let rel_offset = read_int_le(buf, pos, offset_bytes)?;
            pos += offset_bytes;

            let abs_offset = prev_offset + rel_offset;
            prev_offset = abs_offset;

            if abs_offset < 0 {
                // Corruption: negative absolute offset. Return what we have
                // so far — partial results are better than nothing for
                // fragmented MFTs on corrupted drives.
                break;
            }
            runs.push(DataRun { cluster_offset: abs_offset as u64, cluster_count, is_sparse: false });
        }
```

Sign extension lives in `src/parser/error.rs:178-183 read_int_le`:

```rust
// src/parser/error.rs:177-183
/// Read `n` bytes as a signed integer (little-endian), up to 8 bytes.
/// Sign-extends from the highest bit of the last byte.
pub fn read_int_le(buf: &[u8], offset: usize, n: usize) -> Result<i64, ParseError> {
    let val = read_uint_le(buf, offset, n)?;
    // Sign-extend: if the top bit of the n-byte value is set, fill upper bits with 1s.
    let shift = 64 - (n * 8);
    Ok(((val as i64) << shift) >> shift)
}
```

**Sizes:** for extraction, only `real_size` is used as the byte budget —
`src/rebuilder.rs:216-229` (`file_size = nr.real_size` for non-resident;
`file_size = content.len()` for resident) and `src/extractor.rs:158-204`: `remaining =
entry.file_size`, per run `to_read = (run.cluster_count * cs).min(remaining)`, sparse
runs written as zeros (lines 168-180), short disk reads stop that run with a warning
(lines 192-201). `allocated_size` and `initialized_size` are parsed
(`NonResidentData`) but never consulted during extraction.

The encoder (`src/parser/data_runs.rs:109-134 encode_data_runs`) matters for repair (§7):
it deliberately reserves a sign bit, `min_bytes_unsigned` computes
`(bits + 1 + 7) / 8` "because NTFS decoders (including ntfs-3g) sign-extend from the MSB
when decoding run lengths" (`src/parser/data_runs.rs:137-148`).

### 4.3 mft-rescue

Resident content: `content_size` u32 @attr+16, `content_off` u16 @attr+20
(`recovery/ntfs_recover.py:220-222`). Non-resident: `runlist_off` u16 @attr+32,
`alloc_sz` u64 @attr+40, `real_sz` u64 @attr+48, `init_sz` u64 @attr+56
(`recovery/ntfs_recover.py:266-272`). Runlist decoder
`recovery/ntfs_recover.py:91-118 _decode_runlist`, returning `(length, lcn_or_None)`
with `None` = sparse:

```python
# recovery/ntfs_recover.py:91-118
def _decode_runlist(data: bytes) -> list[tuple[int, int | None]]:
    """Parse an NTFS data run list. Returns [(length_in_clusters, lcn_or_None)].
    None lcn means a sparse run (no clusters allocated)."""
    runs: list[tuple[int, int | None]] = []
    pos = 0
    prev_lcn = 0
    while pos < len(data):
        header = data[pos]
        pos += 1
        if header == 0:
            break
        len_size = header & 0x0F
        off_size = (header >> 4) & 0x0F
        if len_size == 0 or pos + len_size + off_size > len(data):
            break
        run_len = int.from_bytes(data[pos : pos + len_size], "little", signed=False)
        pos += len_size
        if off_size == 0:
            runs.append((run_len, None))  # sparse
        else:
            raw = data[pos : pos + off_size]
            pos += off_size
            offset = int.from_bytes(raw, "little", signed=True)
            prev_lcn += offset
            runs.append((run_len, prev_lcn))
    return runs
```

Differences vs the Rust decoder: Python `int.from_bytes(..., signed=True)` gives sign
extension for free; malformed runs **silently break** the loop (line 106) instead of
returning an error; there is **no negative-absolute-LCN check** (`prev_lcn` can go
negative; it is only saved by `_read_runs`'s `except OSError` at lines 380-387 which
zero-fills). Extraction budget is `real_size` again: `recovery/ntfs_recover.py:368-389
_read_runs` — `remaining = real_size`, `take = min(nbytes, remaining)`, sparse →
`b"\x00" * take`, short read → zero-padded (lines 383-384).

---

## 5. Directory-tree reconstruction

### 5.1 ntfs-recover

`src/rebuilder.rs:21-155 rebuild_tree()`. Key policy (doc comment, lines 17-20): ALL
records including deleted ones are parsed, because deleted *directory* records are still
needed to resolve paths; the `include_deleted` flag only prunes deleted files *after*
path resolution (lines 117-134). Dedup per MFT number — prefer in-use, then highest
sequence (`src/rebuilder.rs:66-75`):

```rust
// src/rebuilder.rs:66-75
    for (mft_num, mut entries) in entries_by_mft {
        entries.sort_by(|a, b| {
            // Prefer in-use (not deleted) records.
            let a_alive = !a.is_deleted;
            let b_alive = !b.is_deleted;
            b_alive
                .cmp(&a_alive)
                .then(b.sequence_number.cmp(&a.sequence_number))
        });
        let mut best = entries.into_iter().next().unwrap();
```

Extension records (base_record != 0) are parked during the first pass
(`src/rebuilder.rs:32-35`) and their `$DATA` runs merged into the base only when the base
itself has no runs (`src/rebuilder.rs:78-86`) — no `start_vcn` sorting anywhere.
Parent→children map at `src/rebuilder.rs:105-109`. Path resolution walks parent chains
with a memo cache and a `visited` set; root is record 5; cycles and missing parents get
path prefixes rather than loops (`src/rebuilder.rs:309-357 build_path_cached`):

```rust
// src/rebuilder.rs:314-347
fn build_path_cached(tree: &DirectoryTree, mft_num: u64, cache: &mut HashMap<u64, String>,
                     visited: &mut HashSet<u64>) -> String {
    if let Some(cached) = cache.get(&mft_num) { return cached.clone(); }
    if !visited.insert(mft_num) {
        return format!("__CYCLE__/{}", mft_num);
    }
    let entry = match tree.entries.get(&mft_num) {
        Some(e) => e,
        None => return format!("__ORPHANED__/{}", mft_num),
    };
    if mft_num == 5 {
        let path = String::new();
        cache.insert(mft_num, path.clone());
        return path;
    }
    let parent = entry.parent_record_number;
    let name = entry.filename.clone();
    if parent == mft_num {
        cache.insert(mft_num, name.clone());
        return name;
    }
    let parent_path = if parent == 5 { String::new() }
                      else { build_path_cached(tree, parent, cache, visited) };
    let path = if parent_path.is_empty() { name }
               else { format!("{}/{}", parent_path, name) };
    cache.insert(mft_num, path.clone());
    path
}
```

Cycle break: line 321 `__CYCLE__/<num>` prefix. Orphans: line 327 `__ORPHANED__/<num>`
when the parent record was never found; self-parented records (line 339) keep just their
name. `identify_orphans` (`src/rebuilder.rs:360-375`) collects every entry whose path contains `__ORPHANED__` or `__CYCLE__` (checked via `p.contains(...)` at
`src/rebuilder.rs:138-147`) into `tree.orphaned` (`src/types.rs:57`). There is no
"lost+found" directory per se — on extraction these become literal `__ORPHANED__/…`
directories on the output filesystem (the `ScannedRecord`/`FileEntry` structs are in
`src/types.rs:7-58`).

Weakness: `visited` is passed by value down the recursion but is a fresh set per top-level
walk; each entry's own chain is re-walked on cache miss, and a cycle is only detected
within one walk — fine for termination, but a cycle member reached first via a non-cyclic
sibling path caches a partial path. Also parent-sequence numbers are never validated
(§3.1).

### 5.2 mft-rescue

`recovery/ntfs_recover.py:320-351 _build_paths(records)` — same memoized walk, root = 5,
orphans land under a real `__orphans__/` directory with a reason tag:

```python
# recovery/ntfs_recover.py:324-347
    def resolve(rec_num: int, seen: set[int]) -> str:
        if rec_num in paths:
            return paths[rec_num]
        if rec_num in seen:
            return f"__orphans__/cycle_{rec_num}"
        seen.add(rec_num)
        if rec_num == 5:  # root
            paths[5] = ""
            return ""
        rec = records.get(rec_num)
        if rec is None:
            return f"__orphans__/missing_{rec_num}"
        picked = _pick_name(rec)
        if picked is None:
            return f"__orphans__/noname_{rec_num}"
        name, parent = picked
        name = _sanitize_name(name)
        if parent == rec_num or parent == 0:
            p = f"__orphans__/{name}"
        else:
            parent_path = resolve(parent, seen)
            p = f"{parent_path}/{name}" if parent_path else name
        paths[rec_num] = p
        return p
```

Cycle → `__orphans__/cycle_<n>`; missing parent → `__orphans__/missing_<n>`; no name →
`__orphans__/noname_<n>`; parent 0 or self → `__orphans__/<name>`. One extra step the Rust
repo lacks: names are sanitized *before* path assembly (line 340), so an orphan dir is
filesystem-safe immediately. Deleted directories are kept implicitly (no in-use filter on
the records map at all — `scan_mft` line 454 keeps base records regardless of `in_use`
once first inserted). Deleted *files* are recovered too (no `include_deleted` flag;
unlike ntfs-recover there is no way to exclude them).

---

## 6. Resumable index format (`.rntfs`)

### 6.1 ntfs-recover — format "RNTFS004"

Documented inline at `src/scanner.rs:21-45` and implemented in `create_scan_file` /
`flush_batch` / `update_header_offset` / `try_resume` / `read_all_batches`
(`src/scanner.rs:392-518`). Verbatim layout:

```rust
// src/scanner.rs:21-45
// ── Scan file format (v4) ───────────────────────────────────────────────────
//
//  Header (64 bytes):
//    [0..8]    magic: b"RNTFS004"
//    [8..10]   sector_size: u16 LE
//    [10..14]  cluster_size: u32 LE
//    [14..18]  mft_record_size: u32 LE
//    [18..26]  last_scanned_offset: u64 LE
//    [26..34]  device_size: u64 LE
//    [34..38]  total_records: u32 LE
//    [38..46]  mft_start_offset: u64 LE
//    [46..64]  reserved
//
//  Fragment table (variable):
//    frag_count: u32 LE
//    For each fragment: logical_start(u64), cluster_start(u64), cluster_count(u64) = 24 bytes
//
//  Body: length-prefixed bincode batches of Vec<ScannedRecord>.

const SCAN_MAGIC: &[u8; 8] = b"RNTFS004";
const SCAN_MAGIC_V3: &[u8; 8] = b"RNTFS003";
const SCAN_MAGIC_V2: &[u8; 8] = b"RNTFS002";
const HEADER_SIZE: u64 = 64;
const OFF_LAST_SCANNED: u64 = 18;
const OFF_TOTAL_RECORDS: u64 = 34;
```

- **Body records** are `ScannedRecord` (`src/types.rs:7-20`) serialized with bincode 1.3.3
  default config (fixint, little-endian; `Cargo.lock` pins `bincode 1.3.3`): fields
  `disk_offset u64, mft_record_number u64, sequence_number u16, flags u16, base_record
  u64, raw_data Vec<u8>` — i.e. the **full post-fixup record bytes (~1 KiB each)** are
  stored, so the index is roughly records × ~1 KiB plus overhead. Each batch is written as
  `u64-LE length prefix + bincode blob` (`flush_batch`, `src/scanner.rs:416-425`).
- **Checkpoint/resume semantics:** during scan, every `FLUSH_INTERVAL = 1 GiB` of scanned
  bytes (or at completion), the pending batch is appended and then the in-place header
  fields `last_scanned_offset` (offset 18) and `total_records` (offset 34) are rewritten
  (`src/scanner.rs:285-295`, `update_header_offset` at `src/scanner.rs:427-434`). On
  start, `try_resume` (`src/scanner.rs:436-491`) requires: magic ∈ {v4, v3, v2}, exact
  match of `device_size` (line 466) and of sector/cluster/record sizes (lines 467-469) —
  any mismatch or wrong magic aborts resume and forces a **fresh scan** (file recreated,
  `src/scanner.rs:236-241`). On success the scan file is reopened read+write, the body's
  batches are loaded into memory, and scanning resumes from `last_scanned_offset`
  (`src/scanner.rs:230-243`; `scan_out.seek(SeekFrom::End(0))` at line 243 appends new
  batches).
- **Corruption handling of the index:** `read_all_batches` (`src/scanner.rs:493-518`)
  stops at the first anomaly — truncated length prefix (UnexpectedEof, line 499), batch
  length `0` or `> 1_000_000_000` (line 503), truncated blob (line 510), or bincode
  deserialize failure (line 514) — each logs a warning and **keeps the records decoded so
  far**. The fragment table count is rejected above 10,000 entries
  (`src/scanner.rs:376-378`). `load_scan` (`src/scanner.rs:520-566`) additionally accepts
  a legacy pre-v2 format (whole-file bincode `ScanResult`, lines 557-565).
- **Known resume bug:** after a crash mid-batch, the trailing partial batch is *not*
  truncated before new batches are appended (`seek(End(0))`, `src/scanner.rs:243`), so the
  torn batch sits in the middle of the body; every later load stops at it and all
  batches appended after the crash are unreachable. Also, a crash *between* a batch
  append and the header rewrite leaves `last_scanned_offset` stale, so resume rescans and
  re-appends that 1 GiB window (duplicates in the body; dedup happens downstream in
  `rebuild_tree`/`reconstruct_fragments`, but the index grows).

### 6.2 mft-rescue

**NOT PRESENT in mft-rescue** as an MFT-scan index: `scan_mft` is a single in-memory pass
with no on-disk index and no way to resume it (a `--dry-run` re-scans from scratch).
The only resumable checkpoint in the repo is in the *imager*:
`recovery/image_disk.py` writes `<out>.progress.json` containing `{"offset": int, "bad":
[[start, end], …], "size": total}` — see `_save_progress` (atomic tmp + `os.replace`,
`image_disk.py:192-195`) called every progress tick/chunk boundary (lines 271-281), and
`--resume` reopening the image `r+b` and seeking both handles to the saved offset
(`image_disk.py:213-232`). Corruption handling: `_load_progress` (`image_disk.py:183-189`)
swallows JSON errors and returns `{}` — a corrupt progress file silently restarts the
imaging from offset 0 rather than failing.

---

## 7. $MFT data-run reconstruction and in-place patch

### 7.1 Fragment-map reconstruction from the scan (ntfs-recover)

Two sources. (a) Parse record 0's own `$DATA` runs: `src/scanner.rs:61-156
parse_mft_fragments()` — reads `record_size` bytes at `mft_start_offset`, requires the
`FILE` signature (warns and returns empty otherwise, lines 81-84), decodes the unnamed
non-resident `$DATA` runlist, converts clusters to logical record numbers via
`recs_per_cluster = cluster_size / record_size` (line 99), skips sparse runs (lines
103-106), and caps absurd cluster offsets:

```rust
// src/scanner.rs:107-115
                            // Sanity: stop at absurd cluster offsets (corruption).
                            if run.cluster_offset > 0x1_0000_0000_0000 {
                                info!(
                                    "MFT data runs corrupt at fragment {} (cluster {:#x}), stopping",
                                    fragments.len(), run.cluster_offset
                                );
                                break;
                            }
```

(b) Full reconstruction from the brute-force scan: `src/repairer.rs:179-290
reconstruct_fragments(records, cluster_size, record_size, max_record)`. The core idea —
all records of one physical MFT extent share a constant delta between disk offset and
`record_number × record_size`:

```rust
// src/repairer.rs:225-232
    // Step 2: Compute delta = disk_offset - mft_num * record_size.
    // Group by delta.
    let mut delta_groups: HashMap<i64, Vec<u64>> = HashMap::new();
    for (&mft_num, &(disk_offset, _)) in &best {
        let delta = disk_offset as i64 - (mft_num as i64 * rs as i64);
        delta_groups.entry(delta).or_default().push(mft_num);
    }
    info!("  {} distinct delta groups", delta_groups.len());
```

Pre-steps (lines 195-215): dedupe by MFT number keeping the **highest sequence number**,
skip extension records (`base_record != 0`), skip records beyond `max_record` if set.
Post-steps: each delta group becomes one fragment spanning [min, max] record numbers,
cluster-aligned (`make_fragment`, `src/repairer.rs:293-327` — rejects fragments whose
implied disk offset is negative or not cluster-aligned, lines 307-320); fragments under
4 clusters ("likely stale records from a previous MFT layout", line 249) are dropped
(`src/repairer.rs:250-255`); fragments are capped to `max_record` (lines 260-275); then
overlapping/adjacent fragments are merged (`merge_adjacent_fragments`,
`src/repairer.rs:330-369`). The `max_record` cap exists because the `$MFT`'s data may
span record 0 plus extension records (e.g. record 15 via `$ATTRIBUTE_LIST`); the cap is
derived from record 0's `$DATA` `end_vcn` found in the scan data: `max_rec = (end_vcn +
1) * recs_per_cluster - 1` (`src/main.rs:288-349`, esp. lines 307-326).

### 7.2 In-place patch of record 0

`src/repairer.rs:28-170 repair_mft()` → `src/repairer.rs:467-588
patch_record_data_runs()`. Steps: bail if no fragments or `mft_start_offset == 0`
(lines 34-47); read the boot sector (geometry required, lines 49-50); encode the runs
(`encode_data_runs`, `src/repairer.rs:76`); then patch: read record 0 from disk, verify
`FILE` (lines 484-486), remove the fixup by restoring each sector-tail word from its USA
entry (only *warning* on a mismatch, lines 493-507), walk attributes to the unnamed
non-resident `$DATA` (type 0x80, `non_resident == 1`, `name_length == 0`; lines 509-531),
zero the old run area and copy the new runs in (lines 558-562), bail if the new runs do
not fit the existing attribute space (lines 549-556), then re-apply the fixup with a
**new USA signature**:

```rust
// src/repairer.rs:570-585
    // Re-apply fixup array.
    // Generate a new USA signature (increment old one, avoid 0x0000 and 0xFFFF).
    let new_sig = if usa_sig == 0xFFFE { 0x0001 } else { usa_sig.wrapping_add(1) };
    buf[usa_offset] = new_sig.to_le_bytes()[0];
    buf[usa_offset + 1] = new_sig.to_le_bytes()[1];

    for i in 0..num_sectors {
        let sector_end = (i + 1) * sector_size - 2;
        let entry_offset = usa_offset + 2 + i * 2;
        // Save current bytes into USA entry.
        buf[entry_offset] = buf[sector_end];
        buf[entry_offset + 1] = buf[sector_end + 1];
        // Replace with signature.
        buf[sector_end] = new_sig.to_le_bytes()[0];
        buf[sector_end + 1] = new_sig.to_le_bytes()[1];
    }
```

Write-back: the original record is backed up first (`backup_record`,
`src/repairer.rs:808-820`), then `write_record` overwrites `mft_start_offset`
(`src/repairer.rs:149-151`); `--fix-mirror` additionally writes the same patched record
at `boot.mft_mirror_start_cluster * cluster_size` (lines 154-163). `--dry-run` prints the
fragment map and a 128-byte hex dump without writing (lines 117-140). The write is
confirmed interactively ("Type 'yes' to continue", `src/main.rs:358-374`).

Dead code to be aware of: `build_mft_record_0` (`src/repairer.rs:590-796`, a from-scratch
record-0 builder — USA at 0x30, `$FILE_NAME` parent `5 | (1 << 48)`, namespace 3, flags
0x06) is **never called**; `RepairOptions.fit_record` (`src/repairer.rs:19`) is never
read (always `false`, `src/main.rs:355`).

### 7.3 mft-rescue

**NOT PRESENT in mft-rescue.** The tool is read-only by design
(`recovery/ntfs_recover.py:8-11`, `README.md:11`); there is no `$MFT` repair, no run
re-encoding, no mirror handling anywhere in the repo.

---

## 8. Record-size determination, MFTMirr fallback, sequence numbers

### 8.1 Record size (1 KiB vs 4 KiB)

- **ntfs-recover** reads it from the boot sector, `src/parser/boot_sector.rs:20-76
  parse_boot_sector()` (OEM id `NTFS    ` at 0x03, bytes/sector u16 @0x0B,
  sectors/cluster u8 @0x0D, `$MFT` start cluster u64 @0x30, `$MFTMirr` start cluster
  u64 @0x38, volume serial u64 @0x48). The record-size field is a **signed i8 at 0x40**
  using the standard two-way encoding:

```rust
// src/parser/boot_sector.rs:46-53
    // MFT record size: if value > 0, it's clusters per record.
    // If < 0, record size = 2^(-value) bytes.
    let raw_mft_size = read_i8(buf, 0x40)?;
    let mft_record_size = if raw_mft_size > 0 {
        raw_mft_size as u32 * cluster_size
    } else {
        1u32 << (-raw_mft_size as u32)
    };
```

Same encoding for the index-record size at 0x44 (lines 55-61). If the boot sector cannot
be parsed, defaults are sector 512 / cluster 4096 / record 1024 / `mft_start_offset` 0
(`src/scanner.rs:219-222`); `--cluster-size` can override clusters only (`src/main.rs:42-44`).

- **mft-rescue** never parses a boot sector (its whole premise is a destroyed one). It
  auto-detects the record size by measuring the distance between plausible `FILE`
  signatures in the first 64 MiB, `recovery/ntfs_recover.py:392-417`:

```python
# recovery/ntfs_recover.py:392-417
def _detect_record_size(src: RawWinDevice, scan_bytes: int = 64 * 1024 * 1024) -> int:
    """Sample the first scan_bytes for FILE signatures and return distance between them.
    Falls back to 1024 (NTFS default) if detection fails."""
    src.seek(0)
    buf = src.read(min(scan_bytes, src.size))
    hits: list[int] = []
    pos = 0
    while True:
        i = buf.find(FILE_SIG, pos)
        if i < 0 or len(hits) >= 64:
            break
        # Must look record-like: non-zero alloc size at offset 28
        if i + 0x20 < len(buf):
            alloc = struct.unpack_from("<I", buf, i + 0x1C)[0]
            if alloc in (1024, 2048, 4096):
                hits.append(i)
        pos = i + 4
    if len(hits) < 4:
        return 1024
    diffs = [hits[i + 1] - hits[i] for i in range(len(hits) - 1)]
    diffs = [d for d in diffs if d in (1024, 2048, 4096)]
    if not diffs:
        return 1024
    return max(set(diffs), key=diffs.count)
```

Acceptance per hit: header allocated-size field (`0x1C`) must be exactly 1024, 2048 or
4096; at least 4 hits; final size = statistical mode of the pairwise diffs, restricted
to {1024, 2048, 4096}; fallback 1024. The header's own allocated-size value is thus
*both* the filter and (indirectly) the stride. Cluster size is NOT detected — fixed
default 4096 (`--cluster-size`, `ntfs_recover.py:631`), despite the module docstring
(lines 14-16) claiming both are auto-detected. This is a real gap: on a 512-byte-cluster
volume every non-resident extraction reads wrong offsets.

### 8.2 MFTMirr fallback

- **ntfs-recover:** a read-side `$MFTMirr` fallback is **NOT PRESENT**. The mirror is
  only ever *written* — the `--fix-mirror` option copies the patched record 0 to the
  mirror location (`src/repairer.rs:154-163`; `src/main.rs:140-142` help text "Also
  repair $MFTMirr (mirror of first 4 MFT records)"). When record 0 itself is unreadable,
  `parse_mft_fragments` just warns and returns an empty fragment map
  (`src/scanner.rs:81-84`), and `repair_mft` additionally refuses when
  `mft_start_offset == 0` (`src/repairer.rs:42-47`) — there is no attempt to recover the
  start cluster or geometry from `$MFTMirr`, `$Boot` copy, or a backup boot sector.
- **mft-rescue:** **NOT PRESENT** — `grep -ri mirr` over the repo's `.py` files returns
  nothing; the mirror is neither read nor written.

### 8.3 Sequence-number handling

- **ntfs-recover:** `sequence_number` (u16 @record 0x10, `src/parser/mft_record.rs:70`)
  is stored on every `ScannedRecord` and used for dedup twice: `rebuild_tree` sorts
  "in-use first, then highest sequence" (`src/rebuilder.rs:66-75`, quoted in §5.1), and
  `reconstruct_fragments` keeps the highest-sequence copy per MFT number
  (`src/repairer.rs:209-215`). Parent-record sequence numbers are decoded
  (`src/parser/filename.rs:64`) but never validated against the parent's live sequence.
- **mft-rescue:** `seq` is parsed (`ntfs_recover.py:191`) and stored on `MftRecord`
  (line 154) but is **not used for dedup**; the rule is `if rec.rec_num not in records
  or rec.in_use: records[rec.rec_num] = rec` (`ntfs_recover.py:453-455`) — the first
  base record wins unless a *later* record in disk order is in-use, in which case the
  later one (even a stale in-use copy with an older sequence) overwrites it.

---

## 9. Cancellation / bounding

Neither repo implements user-facing cancellation (no signal handler, timeout, or
cancel-token API). All loops terminate on device size; bounding is structural:

### 9.1 ntfs-recover

- Scan loop bounded by `device_size`; chunks 64 MiB (`CHUNK_SIZE`, `src/scanner.rs:16`);
  rayon pool sized by `--threads` (`src/scanner.rs:244`).
- Checkpoint every 1 GiB (`FLUSH_INTERVAL`, `src/scanner.rs:19`) — this is what makes an
  interrupted run cheap to resume rather than cancelled cleanly.
- Parser-level caps: record allocated size ≤ 65536 (`src/parser/mft_record.rs:121-127`);
  attribute length in `[16, 0x10000]` (`src/parser/attributes.rs:97`); data-run field
  sizes 1..=8 bytes (`src/parser/data_runs.rs:44, 71`); `$MFT` fragment run cluster
  offset cap `0x1_0000_0000_0000` (`src/scanner.rs:108`); fragment-table count cap
  10,000 on load (`src/scanner.rs:376-378`); batch length cap 1e9 on load
  (`src/scanner.rs:503`).
- Tree walk cycle guard: `visited: HashSet<u64>` (`src/rebuilder.rs:320-322`).
- Extraction: unique-name suffix attempts capped at 10,000 (`src/extractor.rs:288`).
- No bounds on per-file extraction size (only user filters `--min-size/--max-size`).

### 9.2 mft-rescue

- Scan bounded by `src.size`; 16 MiB buffer; on read error skips 1 MiB forward
  (`ntfs_recover.py:436-439`) — guarantees forward progress on a bad disk.
- `_detect_record_size` caps at 64 signature hits and 64 MiB sampled (lines 403-404).
- Attribute loop guards: `while off + 16 < len(rec_view)` with `total_len < 24 or off +
  total_len > len(rec_view)` break (`ntfs_recover.py:199-204`); runlist bounds check per
  run (`ntfs_recover.py:106`).
- Path walk cycle guard `seen` set (`ntfs_recover.py:327-329`).
- `--max-size` default 2 GiB skips oversized files during recovery
  (`ntfs_recover.py:571-574`, CLI default line 636).
- Imager: 1 MiB chunks with 512-byte sector fallback inside bad regions
  (`image_disk.py:37-38`, 250-269); progress JSON checkpoint each tick (line 279) makes
  interruption resumable.

---

## 10. Weaknesses / bugs to fix in DiskWizard (consolidated)

1. **Fixup failure swallowed in the scan path (NR):** `parse_mft_record` ignores
   `apply_fixup_array`'s error (`src/parser/mft_record.rs:102-109`, `let _ =`). Torn
   records are accepted with the signature still sitting in each sector's last 2 bytes.
   MR gets this right (record dropped, `ntfs_recover.py:84-85`). DiskWizard: treat
   FixupMismatch as reject-or-flag, never silently accept.
2. **Scan-time validation too weak (NR):** a `FILE` magic in ordinary file data with a
   plausible header passes `validate_mft_record` (no fixup check, §1.1). MR's mandatory
   fixup is the effective filter. DiskWizard: require USA validation before a candidate
   counts.
3. **Dead/confusing validation branch (NR):** `allocated == 0` is not rejected directly
   in `validate_mft_record` (`src/parser/mft_record.rs:119-127`); it is caught only
   accidentally via `first_attr >= allocated`. Make the check explicit.
4. **Alignment assumption (both):** records are only found at `record_size` strides from
   device offset 0 (`scanner.rs:326/355`; `ntfs_recover.py:445`). Misses every record if
   the MFT start is not `record_size`-aligned (possible with 512-byte clusters). Probe
   alignment (e.g. 512-byte stride with 1024/4096 candidate sizes) or scan at sector
   granularity.
5. **Resume bug (NR):** a torn trailing batch is never truncated before appending
   (`scanner.rs:243` seek-to-End vs `read_all_batches` stop-at-torn-batch,
   `scanner.rs:493-518`); post-crash batches become unreachable, and a crash between
   batch-append and header-rewrite duplicates the tail region. DiskWizard: on resume,
   truncate to the last verified batch (store batch CRCs or a per-batch end-offset), and
   make the header+batch update atomic (write-ahead or checksummed).
6. **Cluster size never detected (MR):** fixed 4096 default (`ntfs_recover.py:631`)
   despite the docstring's claim (lines 14-16). Only the record size is detected. NR
   reads the boot sector but has no fallback geometry detection when it is destroyed
   (defaults silently to 1024/4096, `scanner.rs:219-222`). DiskWizard: detect cluster
   size (e.g. from `$Boot` copy, MFTMirr position, or runlist plausibility) when the boot
   sector is gone.
7. **Parent sequence numbers never validated (both):** decoded (`filename.rs:63-64`) /
   masked away (`ntfs_recover.py:229`) but never compared with the parent's current
   sequence, so stale parent links are followed as if live.
8. **Weak dedup (MR):** last-in-use-wins by disk order (`ntfs_recover.py:453-455`),
   ignoring sequence numbers — a stale in-use copy can overwrite the fresh record.
   NR's rule (in-use first, then highest sequence, `rebuilder.rs:66-75`) is better.
9. **Extension-record merge is order-blind (both):** runs/names are appended in scan
   order without sorting by `start_vcn` (`rebuilder.rs:78-86`;
   `ntfs_recover.py:471-477`), so multi-record files can be concatenated in the wrong
   order. NR only merges when the base has no runs at all.
10. **`initialized_size` ignored (both):** extraction budgets only `real_size`
    (`extractor.rs:160-204`; `ntfs_recover.py:368-389`), so the uninitialized tail is
    returned as if it were data (zero-filled in MR's case, raw disk bytes in NR's).
    Flag or trim at `initialized_size`.
11. **Silent `except Exception: pass` around attribute parsing (MR)**
    (`ntfs_recover.py:287-288`): a corrupt attribute disappears without a trace.
    Similarly NR's `iterate_attributes` stops silently at the first bad attribute
    (`attributes.rs:194-197`) — fine, but unreported.
12. **No USA-offset bounds validation (NR scan path):** `usa_offset`/`usa_size` come
    straight from the corrupt record; `apply_fixup_array` has no pre-check that
    `usa_offset + usa_size*2 <= record_size` (MR does check, `ntfs_recover.py:74`).
13. **Negative absolute LCN not rejected (MR):** `prev_lcn` can go negative on a corrupt
    runlist (`ntfs_recover.py:115-117`); only the OSError from seek saves it (zero-fill
    at lines 386-387). NR explicitly breaks on negative absolute offset but returns
    partial runs (`data_runs.rs:84-89`).
14. **MFTMirr read-fallback missing (both):** mirror is write-only (NR §8.2) or absent
    (MR). A DiskWizard engine should try `$MFTMirr` (and a backup boot sector) before
    declaring the MFT start unknown.
15. **Dead code (NR):** `build_mft_record_0` (`repairer.rs:590-796`) and
    `RepairOptions.fit_record` (`repairer.rs:19`) are never used — do not treat them as
    the live repair algorithm; the live path is `patch_record_data_runs`.
16. **Repair overwrite risk (NR):** `patch_record_data_runs` proceeds to overwrite
    record 0 even when the fixup verification on read only *warned*
    (`repairer.rs:499-504`) — mitigated by the automatic backup (`repairer.rs:142-147`)
    but DiskWizard should refuse to patch a torn record 0.

---

## 11. Quick reference — where each algorithm lives

| Algorithm | ntfs-recover | mft-rescue |
|---|---|---|
| Whole-disk scan loop | `scanner.rs:263-310` (scan_device), `314-358` (scan_chunk) | `ntfs_recover.py:420-481` (scan_mft) |
| Candidate validation | `mft_record.rs:115-134` (validate_mft_record) | `ntfs_recover.py:180-192` (parse_record head) |
| USA fixup apply | `fixup.rs:15-60` (apply_fixup_array) | `ntfs_recover.py:66-88` (_apply_fixup) |
| USA fixup remove + re-apply (patch) | `repairer.rs:489-507`, `570-586` | — |
| $FILE_NAME decode | `filename.rs:53-109` | `ntfs_recover.py:228-250` |
| Name selection | `rebuilder.rs:186-208` (dominated rule) | `ntfs_recover.py:306-317` (_pick_name) |
| Runlist decode | `data_runs.rs:25-100` + `error.rs:178-183` (sign ext) | `ntfs_recover.py:91-118` (_decode_runlist) |
| Runlist encode | `data_runs.rs:109-179` | — |
| Tree / paths / cycles | `rebuilder.rs:285-375` | `ntfs_recover.py:320-351` (_build_paths) |
| Orphans | `__ORPHANED__`/`__CYCLE__` prefixes, `rebuilder.rs:321,327,360-375` | `__orphans__/{cycle_,missing_,noname_}<n>`, `ntfs_recover.py:328,335,338` |
| Index format | `scanner.rs:21-45` (layout), `392-434` (write), `436-518` (resume) | — (imager progress: `image_disk.py:183-195, 271-281`) |
| Fragment map from scan | `repairer.rs:179-290` (delta groups) | — |
| Record-0 in-place patch | `repairer.rs:467-588` (patch_record_data_runs) | — |
| Record-size detection | `boot_sector.rs:38-53` (BPB i8 @0x40) | `ntfs_recover.py:392-417` (header-diff mode) |
| Sequence handling | `rebuilder.rs:66-75`, `repairer.rs:195-215` | stored only (`ntfs_recover.py:191,454`) |
| Bounding/cancel | §9.1 | §9.2 |

— End of REF-NTFS-DEEP.
