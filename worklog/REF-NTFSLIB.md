# REF-NTFSLIB — NTFSLib.mo + NTFSUtil.mo behavior surfaces (the PartitionRecovery .mo line)

> Extraction agent C (NTFSLib/NTFSUtil surfaces session). Corpus:
> `/home/z/my-project/DiskWizard_research` (read-only; the re-verified mirror of the
> corpus REF-NTFS.md cites as `/home/z/my-project/repos/DiskWizard_research`). RESEARCH
> ONLY — one sheet, no product code touched.
> Decompile abbreviations (paths under the corpus root `re-workspace/reversed/ghidra-mo/`):
> - `[NL]` = `NTFSLib_decompiled.c` — 25,791 lines, 832 fns (module census: artifacts/MOM-modules/NTFSLib.md §Decompilation)
> - `[NU]` = `NTFSUtil_decompiled.c` — 132,414 lines, 2,871 fns (artifacts/MOM-modules/NTFSUtil.md §Decompilation)
> Citations: `([NL]/[NU] FUN_xxxxx @ :line)`; the Ghidra address is `0x` + the FUN suffix.
> Log-internal `file/line` arguments (e.g. `decompress.cpp, 0x80`) cite the ORIGINAL source
> line, byte-exact in the decompile. Doc claims cite `corpus-path §section`.
> NOT restated here (already extracted, see REF-NTFS.md): MFT bootstrap/walk, record
> parsing (fixup), runlist decode, $FILE_NAME, $Bitmap grading, deleted detection,
> recovery-chance, resident/non-resident/sparse recovery reader of the SEARCH-ENGINE copy
> ([SD] = NTFSSearchDLL). Overlaps are marked **[OVERLAP-S]** with the REF-NTFS.md section.
> The already-ported DiskWizard engine covers the [SD] items; this sheet is the source for
> the UNPORTED .mo surfaces: decompression, attribute-value read for compressed data,
> attribute walking beyond the standard set, multi-record assembly, IO-cache model.

## 0. Lineage & scope split

- **Two NTFS codebases in the corpus**: (a) `NTFSSearchDLL.dll` — the standalone scan/recovery
  engine (REF-NTFS.md's subject); (b) the **PartitionRecovery monorepo .mo line** — `NTFSLib.mo`
  + `NTFSUtil.mo`, loaded by MainModule.dll via the MOM contract (artifacts/MOM-modules/NTFSLib.md
  §Role; artifacts/PartitionRecovery/mo-module-map.md §Module inventory: "NTFS library:
  `CNtfsMFT`, `CNtfsMultiFileRecord`, `CMultiRecordWrapper`, `CAttributeBase/I`,
  `CNoresidentAttribute`, `CExtendMFT`, `CHardDriveIO(Setting)`"). Per REF-NTFS.md §12
  ([SD] is standalone, does not link the .mo line) these are **separate codebases that
  re-implement the same on-disk format** — the .mo line serves partition ops (resize/merge,
  NTFS→FAT convert) and carries the format surfaces the engine copy lacks
  (**decompression, full attribute-type walking, multi-record $ATTRIBUTE_LIST assembly**).
- Module roles (artifact docs): NTFSLib.mo = on-disk structure library; NTFSUtil.mo =
  high-level queries + convert workflow (`Ntfs2FATProc::` log namespace throughout [NU]).
- Source-file trace strings (byte-exact): `[NL]` embeds `mod.ntfslib\{extendmft.cpp,
  mftwith0x20.cpp, ntfslib.cpp, ntfsmft.cpp, recordattributerw.cpp}`; `[NU]` embeds
  `mod.ntfsutil\{attributeparser.cpp, cntfsclusterresize.cpp, decompress.cpp, harddriveioex.cpp,
  ntfsanalyze.cpp, ntfscopy.cpp, ntfsitemproc.cpp, ntfsmerge.cpp, ntfsresizemove.cpp, …}`
  (artifacts/MOM-modules/NTFSUtil.md §Source-file trace strings).

## 1. decompression — THE priority target (documented at TRUE algorithm level)

**Verdict: LZNT1 only** — the single compression format implemented anywhere in the .mo line.
`rg -i 'xpress|lzx|rtldecompress'` over `[NL]`+`[NU]` = **zero hits**; no XPRESS/Huffman/LZX
anywhere. The format family: LZNT1 block compression (the `0x0001` RtlCompressBuffer family —
NTFS compressed attributes on ≤Win7-class volumes), plus `RLECompression` and
`LZDummyCompression` policies on the COMPRESS side only (§1.5).

### 1.1 Decompressor core — `[NU] FUN_1800213e0 @ :25865–26080` (decompress.cpp)

One LZNT1 **chunk** (a.k.a. block/compression sub-block) → output bytes. Signature:
`char FUN_1800213e0(unit_ptr, void *out, int out_cap, ushort *in, uint chunk_len, int *out_len)`.
Guards (each logs `decompress.cpp` + line): out null → :0xE6, out_cap 0 → :0xE7, in null →
:0xE8, chunk_len ≤ 2 → :0xE9 (all @ :25872–25892). Algorithm, byte-exact:

1. `h = *(u16*)in` — chunk header. `chunk_total = (h & 0xFFF) + 3` @ :25903 — **the whole
   chunk (header included) occupies `(h & 0xFFF) + 3` bytes**; caller passes that as chunk_len.
2. **`if ((short)h < 0)`** @ :25907 — header bit 15 set → COMPRESSED chunk → token loop
   (step 3). Else → UNCOMPRESSED chunk: `memcpy(out, in + 2, chunk_total − 2)` @ :25976-25980
   (payload = `(h & 0xFFF) + 1` bytes), with `if (out_cap < chunk_total − 2) → fail :0x14F`
   (:25971-25975).
3. **Token stream**: descriptors are **ONE byte covering EIGHT tokens, LSB first** —
   `flags = *(u8*)cursor; cursor++;` @ :25912 then 8 iterations of `if (flags & 1) … else
   literal; flags >>= 1` @ :25916-25919 + :25961 (`bVar9 & 1`, `bVar9 = bVar9 >> 1`,
   `iVar15 < 8` @ :25965). (Symmetric with the compressor's 8-bit descriptor — §1.5 — so
   this is the format's real descriptor width, not a decompile artifact.)
4. **Literal token** (flag bit 0): `out[out_pos] = *(u8*)cursor; out_pos++; cursor++;` —
   1 byte; bounds: `out_cap ≤ out_pos → fail :0x142` @ :25919-25923.
5. **Copy token** (flag bit 1): 2 bytes at cursor, `token = *(u16*)cursor`:
   - position scale: `n = 0; for (p = out_pos − 1; p > 15; p >>= 1) n++;` @ :25930-25932
     — i.e. n = number of halvings of (out_pos−1) until ≤ 15 (n=0 while out_pos ≤ 16;
     n=1 for 17–32; n=k for out_pos ∈ [16·2^(k−1)+1, 16·2^k]; n caps at 8 for out_pos ≥ 2049).
   - `len = (token & (0xFFF >> n)) + 3` @ :25933 — length field = low (12−n) bits, +3 bias.
   - `disp = (short)(token >> (12 − n))` @ :25937 — displacement = high (4+n) bits (stored
     **displacement−1**: the encoder writes `(disp−1)·multiplier` — §1.5 — so the true
     source is `out_pos − disp − 1`; the byte-copy reads `out[ivar4 − 1]` with
     `ivar4 = out_pos − disp` @ :25938-25941, exactly consistent).
   - **byte-by-byte overlap-safe copy**: `src = out_pos − disp; for (i = 0; i < len; i++)
     out[out_pos + i] = (src+i−1 < 1 || …) ? 0 : out[src + i − 1];` @ :25942-25961 — reads
     zero when the source runs before the chunk start (tolerant of undersized history);
     bounds `out_cap ≤ src−1 || out_cap ≤ src+len → fail 0x12B (299)` @ :25944-25949.
   - cursor += 2, out_pos += len.
6. Loop while `bytes_consumed < chunk_total` (outer do/while over descriptors @ :26004) and
   stop early if a subsequent chunk header would be 0 (`*(u16*)cursor == 0` @ :26006-26007).
7. `*out_len = out_pos` @ :26008.

### 1.2 Compression-unit block driver — `[NU] FUN_180020e90 @ :25644–25768` (decompress.cpp)

`char FUN_180020e90(uint *unit_p, src, uint src_len, dst, uint *dst_len)` — iterates the
attribute's compressed stream **one compression unit at a time**:

- Guards (decompress.cpp line tags): src null :0x1A, dst null :0x1B, src_len 0 :0x1C,
  `*unit_p == 0` :0x1D (@ :25654–25680); per-block: src null :0x6A, `block < 2` :0x6B,
  dst null :0x6C (@ :25705–25720).
- Loop: `block = min(*unit_p, src_len − offset)` @ :25695-25699; `dst_cursor` advances by
  accumulated output (`uVar6 = *param_5` @ :25707 region).
- **`if (*(u16*)(src + offset) == 0)` @ :25710 — a compression unit whose first u16 is ZERO
  is STORED RAW**: `memcpy(dst_cursor, src+offset, block); produced += block;` @ :25711-25712.
  (This is the "unit didn't compress / zero unit" representation; note it copies the leading
  zero bytes verbatim — byte-exact as decoded.)
- Else decode chunks within the block: while `(cursor − block_start) < block − 2`
  @ :25718: `chunk_total = (h & 0xFFF) + 3` @ :25719; `if (block < chunk_total) →
  fail decompress.cpp :0x80` @ :25720-25726; `FUN_1800213e0(unit_p, dst_cursor, 0x10000,
  cursor, chunk_total, &produced)` — **per-chunk output cap 0x10000 (64 KiB), a generous
  bound** @ :25729; advance `cursor += chunk_total`; break when block consumed or next u16
  == 0 @ :25731-25735.
- `if (produced == 0) return` @ :25754; `*dst_len += produced` @ :25755; `offset += *unit_p`;
  `while (offset < src_len)` @ :25759-25760. Return 1 = ok.

### 1.3 Alternate driver — `[NU] FUN_180021160 @ :25770–25862` (decompress.cpp)

`u64 FUN_180021160(int *unit_p, ushort *src, uint src_budget, uint block_len, void *dst,
uint *dst_len)` — same LZNT1 chunk walk with a **caller-supplied remaining-capacity window
per chunk: `cap = min(remaining_capacity, 0x10000)`** @ :25834-25837; chunk > block → fail
:0xBF @ :25825-25831; guards src null :0x42, dst null :0x43, block 0 :0x44, unit 0 :0x45,
src_budget < 2 :0xA8 @ :25808-25813; zero-header chunk → raw memcpy of the whole budget
(@ :25815-25817); advances dst by produced, consumed += chunk_total, capacity -= produced
(:25841-25844); break at budget end or next-u16==0 (:25845-25846).
Callers use it when feeding a sliding output buffer (ntfscopy staging — §7).

### 1.4 Compression-unit size provenance

- `[NU] FUN_180064d30 @ :78247–78255`: `unit = *(u16*)(item + 0x70) *
  *(int*)(DAT_1800d36d0 + 0xC)` — the item's compression-unit field × **bytes-per-cluster**
  (global volume-info +0xC). Whether the +0x70 field holds `clusters-per-unit` (2^exponent) or
  the raw exponent is not line-certain at the write site — UNRESOLVED (provenance not traced
  to the field's writer); the byte formula `u16-field × bytes-per-cluster` is byte-exact.
- `[NL] CNtfsFileRecordAttribute::GetCompressionUnitSize @ :6854–6866`: returns the RAW
  on-disk field `*(u16*)(attr + 0x22)` for non-resident attributes, 0 for resident —
  i.e. NTFSLib exposes the exponent-style field at the canonical non-resident header offset
  **+0x22** (§3.1).
- `[NU] FUN_18005b3b0` (ntfscopy.cpp, §7) computes `unit = FUN_1800799f0(ctx) << 4` —
  i.e. **16 × the +0x2040 size field** (sector-or-cluster getter, §7) — the canonical
  "16 clusters per compression unit" default.

### 1.5 Compressor side (NTFSLib) — cross-validates the format

NTFSLib embeds a complete **LZ77/LZNT1 codec library** (template classes visible in vftable
names): `ChunkCacheBuffer<65536>`, `ChunkCacheImplDiscrete<4096,16>`,
`ChunkCacheImplPiece`, `LZCompression`, `LZStandardCompression`, `LZDummyCompression`,
`RLECompression`, plus ntdll-internal-style helpers `LZNT1FindMatchStandard` /
`LZNT1FindMatchMaximum` ([NL] :3247–:3296, :9376–:9460; census in artifacts/MOM-modules/
NTFSLib.md §Vftable-instantiated classes). Evidence:

- **Policy selection** `[NL] FUN_1800052a0 @ :3241–3296`: mode 0 → `LZDummyCompression`,
  mode 1|2 → `LZStandardCompression` (with `LZNT1FindMatchStandard` +
  `memset(&DAT_18002ca38, 0, 0x10020)` workspace = 0x1000-entry × 0x10 hash table), else →
  `RLECompression` (:3286-3296). Object = `operator_new(0x20058)` = 0x20020 chunk store +
  0x38 tail (§5).
- **Chunk compressor** `[NL] FUN_1800012b0 @ :143–560`: input capped at **0x1000 bytes per
  chunk** (`if (start + 0x1000 < end) end = start + 0x1000` @ :188-190); output budget
  check `0xC0000023` (STATUS_BUFFER_TOO_SMALL) when < 0x1002 @ :414 — the RtlCompressBuffer
  status family.
- **Token encoding scales** (position class index 0..8): `token = (len−3) & mask |
  (disp−1) · multiplier` with (mask, multiplier) = (0xFFF,0x1000), (0x7FF,0x800),
  (0x3FF,0x400), (0x1FF,0x200), (0xFF,0x100), (0x7F,0x80), (0x3F,0x40), (0x1F,0x20),
  (0xF,0x10) @ :276-300 — the exact mirror of the decompressor's `n`-shift split (§1.1 step 5).
- **Descriptor emission is 8 tokens per byte**: `flags |= 1 << (tokidx & 0x1F)` for copies /
  cleared for literals @ :272 & :433-434; `tokidx = (tokidx + 1) & 7; if (tokidx == 0)
  *(char*)cursor = flags;` @ :488-504 — **byte-exact symmetric with §1.1 step 3**.
- **Chunk header emission**: `hdr = (chunk_len − 3) & 0xFFF; high = (u8)(hdr >> 8) | 0xB0`
  @ :567-570 — compressed chunk header = **0xB000 | ((total−3) & 0xFFF)**: bit 15 compressed,
  bits 12–14 = 3 (level hint). Uncompressed chunk total = payload + 2 (its header keeps bit 15
  clear), so `(h & 0xFFF) + 3 = total` in both forms — consistent with §1.1 step 1/2.
- **Match finders**: `LZNT1FindMatchMaximum` = brute-force longest match within window
  ([NL] :9379-9418); `LZNT1FindMatchStandard` = 3-byte hash `((b1<<4 ^ b2)<<4 ^ b3) ×
  (−0x61A1) >> 4 & 0xFFF` into a 0x1000 × 0x10-slot table, best of hash-chain candidates,
  match must beat length 3 (:9424-9460).
- Driver dispatch `[NL] :3886-3897`: policy with null find-match → dummy path; else
  FUN_1800012b0 with the policy's callback + workspace.

### 1.6 "Decompress" via the OS (not an algorithm) — convert workflow

`[NU] :64333-64353` (`CNtfsAnalyze` context): CreateFileW on the live file then
**DeviceIoControl(0x9C040 = FSCTL_SET_COMPRESSION, in=2 bytes value 0)** — log
`"[CNtfsAnalyze] Decompress open fail,%d,err : %d!"` / `"Decompress fail"` @ :64341/:64349
— disables compression per-file so the OS materializes plain bytes during NTFS→FAT convert.
Second site `[NU] :24203-24212` (same 0x9C040, in-buffer 2 bytes). This is the surface
REF-NTFS.md §10 saw from outside; the actual algorithm is §1.1–1.3.

### 1.7 Rust-port spec (from the corpus alone)

```
fn lznt1_decompress_chunk(in: &[u8], out: &mut [u8]) -> usize {
    let h = u16::from_le_bytes([in[0], in[1]]);
    if h & 0x8000 == 0 {                       // uncompressed chunk
        let n = (h as usize & 0xFFF) + 3 - 2;   // payload bytes
        out[..n].copy_from_slice(&in[2..2+n]); return n;
    }
    let (mut ip, mut op) = (2usize, 0usize);
    while ip < in.len() && in.len() - ip >= 2 {
        let flags = in[ip]; ip += 1;
        for k in 0..8 {
            if ip >= in.len() - 1 { break; }            // corpus: stop at chunk end
            if flags >> k & 1 == 0 { out[op] = in[ip]; op += 1; ip += 1; }
            else {
                let tok = u16::from_le_bytes([in[ip], in[ip+1]]); ip += 2;
                let mut n = 0; let mut p = op.wrapping_sub(1);
                while p > 15 { p >>= 1; n += 1; }        // (out_pos-1) halvings
                let len = ((tok as usize & (0xFFF >> n)) + 3) as usize;
                let disp = (tok >> (12 - n)) as usize;   // stored disp-1
                let mut src = op - disp;                  // reads out[src-1] per corpus
                for i in 0..len { let b = if src >= 1+i { out[src-1] } else {0};
                                  out[op+i] = b; src += 1; }
                op += len;
            }
        }
    }
    op
}
```
Unit driver: for `unit` bytes at a time: first u16 == 0 → raw copy of the unit; else decode
chunks of `(h & 0xFFF) + 3` bytes until the unit's bytes are consumed (stop early when the
next chunk header u16 == 0). Constants: +3 bias, 0xFFF field, 12−n/4+n split, 8 tokens/byte,
0x1000 compressor chunk cap, 0x10000 generous per-chunk out cap, unit = field ×
bytes-per-cluster (or 16 clusters when derived per §7).

## 2. attributeparser.cpp — full attribute-type walking `[NU] :1900–3100`

- **Parse driver** (the function ending @ :1983-2160; its per-attribute dispatch is
  `FUN_1800036f0 @ :2129-2768`): reads the MFT record (record reader `FUN_180004020`), then
  **follows $ATTRIBUTE_LIST**: reads every referenced extension record with raw device reads
  (`FUN_18002d680` @ :1923-1931, error tag attributeparser.cpp :0xEA), builds a
  record-number→record map, and merges the extension records' attributes into a per-type
  attribute map (type-keyed `std::map` insert idiom at :1926-1953). Attribute descriptors
  are 0x39-stride array entries `{type, u64 VCN, u64 base-ref (low 48), attr-id u16, name}`
  (fields read at :1976-1985: `local_e0 = *(u64*)(e+4)…`— VCN at +4 of the entry store,
  base ref `*(u64*)(puVar16+4)&0xFFFF…` — decompile local noise; the entry walk consumes
  `*(ushort*)(entry+1)·?` strides, matching $ATTRIBUTE_LIST entry order).
- **Type dispatch** (`FUN_1800036f0` switch @ :2161-2768): distinct handlers for
  **0x10 $STANDARD_INFORMATION** (timestamps+flags copied into the descriptor slots
  `param_3[8..0xB]` @ :2242-2247, map-insert at :2184-2203), **0x20 $ATTRIBUTE_LIST**
  (→ `FUN_180002f00` @ :2425-2427), **0x30 $FILE_NAME** (→ `FUN_180004320` @ :2428-2430),
  **0x80 $DATA** (→ `FUN_180003e00` @ :2536-2539); **generic map-registration** (same
  insert idiom) for **0x40 $OBJECT_ID, 0x50 $SECURITY_DESCRIPTOR, 0x60 $VOLUME_NAME,
  0x70 $VOLUME_INFORMATION, 0x90 $INDEX_ROOT, 0xA0 $INDEX_ALLOCATION, 0xB0 $BITMAP,
  0xC0 $REPARSE_POINT/$SYMBOLIC_LINK, 0xD0 $EA_INFORMATION, 0xE0 $EA, 0xF0,
  0x100 $LOGGED_UTILITY_STREAM**, plus a large fall-through list of all other byte values
  (@ :2431-2424 pass-through case group `caseD_11` @ :2416-2423). Name compare buffer 0x104
  bytes (260 wchars) in the lookups (@ :19886-19893 region idiom).
- **Port delta vs [SD]**: the engine copy walks only 0x10/0x30/0x80/0x90/0xA0/0x20/0xB0
  (REF-NTFS §2/§7); the .mo parser is the corpus's only full-type walker — a Rust attribute
  registry can take the type set above verbatim; the per-type payloads beyond the standard
  set are NOT parsed field-by-field (registration only) — UNRESOLVED (corpus does not
  document field layouts for $EA/$SD/$LOGGED_UTILITY_STREAM).

## 3. NTFSLib class surface (the format library proper)

### 3.1 CNtfsFileRecordAttribute — attribute header model (all offsets byte-verified)

| member | resident path | non-resident path | citation |
|---|---|---|---|
| non-resident flag | byte @ +0x08 | — | ([NL] FUN_…IsResidual? `IsResident` @ :7728-7737 reads `*(char*)(attr+8)==0`) |
| attribute length | u32 @ +0x04 | same | ([NL] GetAttributeLength @ :6818-6827) |
| name length / offset | u8 @ +0x09 / u16 @ +0x0A | same | ([NL] GetName @ :7198-7218; GetNameLength @ :7222) |
| flags | u16 @ +0x0C | same | ([NL] GetFlags @ :6924-6932) |
| attribute instance id | u16 @ +0x0E | same | ([NL] GetID @ :6960-6966) |
| header size (content/run offset) | u16 @ +0x14 | u16 @ +0x20 | ([NL] GetAttributeHeaderSize @ :6800-6816) |
| **compression unit** | 0 | **u16 @ +0x22** | ([NL] GetCompressionUnitSize @ :6854-6866) |
| start VCN / last VCN | — | u64 @ +0x10 / u64 @ +0x18 | ([NL] GetStartVCN @ :7329; GetLastVCN @ :6990-6998) |
| allocated / real / initialized size | u32 @ +0x10 (all three) | u64 @ +0x28 / +0x30 / +0x38 | ([NL] GetDataAllocatedLength @ :6870; RealLength @ :6906; InitiatedLength @ :6888) |
| **IsCompressed** | — | flags(+0x0C) **bit 0 (0x0001)** & non-resident | ([NL] :7700-7713) |
| **IsSparseFile** | — | flags(+0x0C) **bit 15 (0x8000)** (sign test) & non-resident | ([NL] :7740-7752) |

(Standard NTFS attribute-header layout — matches the on-disk spec; the flags bits confirm
compressed=0x0001, sparse=0x8000; encrypted 0x4000 is never tested in the corpus —
UNRESOLVED for $EFS flag handling.)

### 3.2 $ATTRIBUTE_LIST codec — CNtfsAttributeList

- **Parse** `[NL] InitFromAttributeListData @ :13460-13620`: entry = type u32 @ +0x00;
  entry length u16 @ +0x04 (== 0 → FAIL, :13480-13482); type == 0 → END (return 1,
  :13483-13485); **VCN u64 @ +0x08; base MFT reference u64 @ +0x10 (used masked to low 48
  by callers); attribute id u16 @ +0x18**; name length u8 @ +0x06; name offset u8 @ +0x07;
  name at `entry + name_offset` (:13517-13522). Internal store = 0x30-stride elements.
- **Serialize** `[NL] Convert2AttributeListData @ :13360-13443`: entry length =
  `(name_len·2 + 0x21) & 0xFFF8` (0x21 = 0x1A header + 7 align; GetElementDataLength
  `name_len·2 + 0x21 & 0xFFFFFFF8` @ :13444-13450); writes type @+0, len @+4, VCN @+8,
  base ref @+0x10, id @+0x18, namelen @+6, **name offset byte @+7 = 0x1A constant**, name @
  +0x1A; entries pre-sorted by `SortAttribute` @ :13529+.
- **[OVERLAP-S]** REF-NTFS.md §9 (engine copy): same on-disk entry layout, but the engine
  consumes ONLY the +0x10 base-ref; the .mo line consumes VCN (+0x08) too (in
  Convert2AttributeArray — §3.4) and can round-trip (serialize).

### 3.3 CNtfsMultiFileRecord — the multi-record assembly

- **Initiate(mft, record_no)** `[NL] @ :18036-18190`: (1) clear arrays; (2) ReadFileRecord
  the main record; (3) `IsAttributeListPresent == 0 → return 1` (single record is success);
  (4) find the 0x20 attribute; its value length = resident content u32@+0x10 else real
  u64@+0x30; read the WHOLE value via **`CNtfsMFT::GetDataFromAttribute`** (§3.6);
  (5) `InitFromAttributeListData` (§3.2); (6) for each element: base record number =
  `*(u64*)(elem+0x10) & 0xFFFFFFFFFFFF` (:18113); **skip if == main record number or already
  loaded (dedupe, :18110-18120); read each extension record via ReadFileRecord into a
  0x28-stride array {record_no, CNtfsFileRecord}** (doubling growth, :18122-18150).
  **NO recursion into extension records' own attribute lists and no depth cap — a flat,
  single-level expansion** (the reference trusts a one-level chain; nested lists would be
  silently ignored — port note).
- `IsMultiFileRecord` = attr-list present && loaded-record count > 0 @ :18191-18205.
- **GetAttribute(attr_out, FILE_REF, type, id)** (protected) `[NL] @ :17971-18034`: find the
  record (main if `ref == this+8`'s number, else scan the extension array by low-48 ref),
  then inside that record find the attribute by `type` AND instance id (u16@+0xE) —
  (:17998-18010).
- **Convert2AttributeArray — the assembly core** `[NL] @ :17843-17960`: if no attr-list
  elements → copy the main record's attributes verbatim; else iterate the attr-list in order:
  skip type 0x20 itself (:17879-17881); `GetAttribute(out, **VCN = *(u64*)(elem+0x08)**,
  type, id)` (:17886-17890 — the VCN field IS consumed here); **consecutive same-(type,name)
  NON-resident attribute fragments get their run lists CONCATENATED** — `GetDataRunList(prev)`
  + `GetDataRunList(cur)` + `CNtfsRunList::Append` + `SetDataRunList(prev)` (:17908-17919),
  with $FILE_NAME (0x30) and resident attributes exempted from merging (added as separate
  entries, :17900-17906). This is exactly how a file whose $DATA spans several extension
  records is reassembled into one run list — **the unported surface the port needs**.
- [OVERLAP-S] REF-NTFS.md §9 documents the engine-side fragmented-$MFT chain following;
  this .mo assembly is the general-file counterpart (deeper: VCN-keyed, run-merging).

### 3.4 CMultiRecordWrapper / recordattributerw.cpp

- **CMultiRecordWrapper::GetAttribute(type, name)** `[NL] @ :19837-20050` (log:
  recordattributerw.cpp **:0x199**, "Call CNtfsMultiRecord::Convert2AttributeArray() failed
  in CMultiRecordWrapper::GetAttribute()!"): calls `Convert2AttributeArray` once (cached by
  count at +0x60), then walks (a) the main record's attribute array, (b) each extension
  record's attribute array (0x18-stride `tagCNtfsFileRecordForMultiRecord` sub-arrays),
  matching type AND name (≤0x104-byte wchar buffers), constructing `CResidentAttribute`
  (0x20-byte wrapper: vtable, attr ptr, parent ptr) or the non-resident wrapper
  (`FUN_180016880` product, :19893-19905).
- **Reader/writer factories** `[NL] CreateRecordAttributeReader @ :19704-19732`,
  CreateRecordAttributeWriter @ :19734-19762` (+ Delete @ :19730): 0x38-byte
  `CRecordAttributeReader/Writer` objects (vtbl, CRWContextI/CAttributeReadWriteBase @ +8,
  CHardDriveIO* @ +0x10, CNtfsVolume* @ +0x18, CNtfsMFT* @ +0x20, cached wrapper @ +0x28).
  Reader path: `FUN_180017050 @ :19785-19835` — on attr-list present, build wrapper
  (FUN_180017cf0 → reads via CNtfsMFT::ReadFileRecord in a `CRecordWrapper` (0x30 bytes,
  recordattributerw.cpp **:0xA3** error tag), then loads the multi-record set and GetAttribute
  by type/name; record-header failure tag **:0x49**).
- `CRecordAttributeReader::GetAttributeLength` `[NL] FUN_180017fd0 @ :20509-20519`:
  resident → u32@+0x10, non-resident → u64@+0x30 (real size) — the read-length contract.

### 3.5 Attribute-value readers (the recovery-read surface of the .mo line)

- **CNoresidentAttribute::GetData** `[NL] FUN_180017900 @ :20305-20376` (error tags
  recordattributerw.cpp **0x28F / 0x2A3 / 0x2B4**): iterates the attribute's 0x18-stride
  run entries {LCN, start-offset (cumulative bytes), length (bytes)}; per requested window:
  **sparse run (`LCN == −1`) → `memset(dst, 0, n)` — sparse holes read as ZEROS**
  (:20337-20341 — this resolves REF-NTFS §10's open question for the .mo copy);
  absolute sector math `sec = (offset/run)/sectorSize + sectorsPerCluster·LCN +
  volumeStartSector` (:20345-20347 + :20356-20358); **sector-granular IO with a one-sector
  staging buffer for unaligned head/tail** (read whole sectors, memcpy the needed slices,
  :20344-20390); device reads through the CHardDriveIO vtable slot +0x10 (ReadSector).
- **CResidentAttribute::GetData** `[NL] FUN_180017b90 @ :20322-20326` →
  `CNtfsFileRecordAttribute::GetResidentData(attr, buf, len)` — plain resident memcpy
  (with an internal sanity param).
- **CNtfsMFT::GetDataFromAttribute** `[NL] @ :17094-17172`: resident → GetResidentData;
  non-resident → GetDataRunList + walk runs with **`if (LCN != −1)` device reads** and the
  output buffer PRE-ZEROED (`memset(buf, 0, len)` @ :17111) — sparse runs are skipped and
  the pre-zero covers them (:17117-17140); **caller must supply len ≥ allocated size or the
  call fails** (`param_3 < allocated → return 0`, :17105-17109).
- **[NL] does NOT decompress**: no decompression call anywhere in NTFSLib — compressed
  attribute values are read raw by these readers; decompression lives only in [NU] (§1/§7).
  Encrypted ($EFS) values: **no decryption algorithm exists in either module** — the only
  "Decrypt" surface is `Ntfs2FATProc::CFatVirtualFileItem::DecryptDataProc`
  ([NU] :28252-28288) which just streams ranges through the extent reader/`CBasePartData::
  WriteBuffer` (`FUN_18004b6a0 @ :58297-58308`) — UNRESOLVED: corpus does not document any
  EFS decrypt algorithm.

### 3.6 CNtfsMFT / ntfsmft.cpp — MFT object + routing

- Class layout `[NL] CNtfsMFT ctor @ :16941-16958`: {vtable, CNtfsVolume @ +8, CNtfsRunList
  @ +0x60, CHardDriveIO @ +0x78, initiated @ +0xD8, has0x20 @ +0xEC, 0x20-handler ptr @
  +0xF0}.
- **InitMFT** `[NL] @ :17232-17420`: [OVERLAP-S] mirror handling and boot math already
  extracted in REF-NTFS.md §1/§12 (log lines 0x7C/0x7F/0x82 @ :17274-17292;
  `"$MFTMirror::$DATA is resident!"` hard-fail @ :17379; record-size exponent rule —
  REF-NTFS §12). NEW here: **when the $MFT record has $ATTRIBUTE_LIST, InitMFT constructs
  the mftwith0x20 handler object — `operator_new(0x101C8)` @ :17323-17327, sets flag
  +0xEC = 1 — and delegates ReadFileRecord/WriteFileRecord/Get0XB0*/AdjustMftPos/ClearCache
  to it** (dispatch at ReadFileRecord :17454-17455, WriteFileRecord :17683-17684,
  AdjustMftPos :17004-17012, ClearCache :17017-17025). Plain path:
  **`__InitMftRunList` @ :17694-17785 logs `"$MFT has 0x20 attribute!"` and FAILS** — the
  plain engine refuses a fragmented $MFT; the 0x20 handler owns that case.
- **ReadFileRecord (plain path)** `[NL] @ :17428-17539`: **64-KiB run-granular record
  cache in the STATIC GLOBAL `s_u8FileRecordCache`** — hit test on cached base (+0xE0) /
  count (+0xE8) (:17456-17461, hit copies from `&s_u8FileRecordCache + (rec−base)·
  recordSize` :17522-17527); miss loads the containing run of up to **`0x10000 / recordSize`
  records** (:17475) directly into the cache via the IO vtable (:17497-17502), then
  re-enters virtually for the hit. Cache cleared by ClearCache (:17017-17025).
- **WriteFileRecord** `[NL] @ :17541-17685`: read-modify-write — when recordSize <
  sectorSize, reads the containing sector into a `bytesPerRecord×recordsPerSector` buffer,
  memcpy's the record in, writes the sector back (:17586-17620); plain overwrite otherwise.
- **Get0XB0\*** family `[NL] :17004-17092`: $BITMAP accessors on the 0x20-handler
  (Get0XB0AllocSize/Get0XB0DataRun/Get0XB0FileRecord — the $MFT's bitmap maintenance for
  extension during resize — partition-ops surface, marked [ADJ]).

## 4. mftwith0x20.cpp + extendmft.cpp — the $ATTRIBUTE_LIST-driven MFT machinery

- **The 0x20 handler class (unnamed in symbols; "CMFTWith0x20")** — object 0x101C8 bytes =
  0x128-byte header + ~0x100A0 record cache + run arrays: destructor `[NL] @ :10330-10355`
  tears down runlists @ +8/+0x18, `TBitmap` @ +0x10188, `CNtfsFileRecordAttribute` @
  +0x118, `CNtfsVolume` @ +0xC0, `CHardDriveIO` @ +0x60.
- **Its ReadFileRecord** `[NL] FUN_18000dc10 @ :11451-11575` (error tags mftwith0x20.cpp
  **:0x12D, :0x153, :0x160**): record-count = MFT-bytes(+0x58)/record-size(+0xE0), bounds
  check; batch buffer = records-per-chunk × record-size via FUN_18000c1d0 (:11504); per
  record-slot: `FUN_18000d450(obj, vcn)` cache lookup — **hit → memcpy from the internal
  cache at `obj + 0x128 + offset`** (:11523-11524); miss → `FUN_18000e390` VCN→byte-offset
  through the extent map, then one IO-vtable read (:11511-11520); finally
  `InitFromSourceFileRecord` at the slot + remainder (:11530-11535).
- **Run installation** `[NL] FUN_18000c8b0 @ :10398-10460` (tag :0x3F3 @ :10419) and
  `FUN_18000ca40 @ :10463-10545` (tag :0x95): resolve the $MFT's data runs (via
  `FUN_18000d9a0`/`FUN_18000de50` = GetMftRunListFromRecord — reads the 0x20-MFT record and
  extracts the 0x80 runlists, tags **:0xA6**), append 0x18-stride runs into the run array /
  a VCN-keyed std::map, and set `*(obj+0x70) = last-run extent math` — the extent map the
  reads above resolve against.
- **[ADJ] relocation machinery** (resize-path, out of scope for the recovery port but present):
  `FUN_18000cc80` (tags :0x273/:0x25D "NeedDataRun") splits runs at VCN boundaries and
  re-marks `TBitmap::SetBit` ranges; `FUN_18000ce60` (tag :0x1B2) collects runs beyond the
  target volume bound and relocates the MFT tail — used by AdjustMftPos (§3.6).
- **extendmft.cpp**: `FUN_180008ff0` @ :7040-7110 — GetMftRunListFromRecord: finds the
  nameless 0x80 DATA attribute in the record's array, `CNtfsRunList::Append` into the MFT
  runlist (+0x60), sets `*(obj+0x70) = bytesPerRecord(+0x20) × bytesPerSector(+0x24) ×
  clusters / sectorsPerCluster(+0x28)` (MFT extent size, :7079-7083). `FUN_180009150` @
  :7123-7188 — reads the $MFT's own first record via GetMainFileRecord run info
  (extendmft.cpp tags **:0x135 / :0x147**, "Call InitFromSourceFileRecord for $MFT
  failed!"). **GetMftOtherRunList** `[NL] @ :7489-7632` (tags **:0xCF / :0xD8**): parses the
  $MFT's 0x20 attribute value, and for every entry with type 0x80, name length 0 and
  base-ref (low 48) ≠ 0 → `ReadFileRecord(ref)` + `GetMftRunListFromRecord` → register into
  the record map (+0xF8) — the extension-record chain for the $MFT itself.

## 5. ChunkCache / CHardDriveIO — IO-cache & codec-cache layer [ADJ] (performance-model only)

- **ChunkCache styles** `[NL] CheckStyle @ :3698-3720 / CreateImpl @ :3934-4000`: valid
  style codes {0x101, 0x112, 0x122, 0x142, 0x182, 0x204, 0xFFFF-auto}; 0xFFFF maps by
  size: `< 0x8000001 → 0x101, else 0x122` (:3709-3717/:3958-3966); "invalid cache style!"
  logic_error @ :3972-3976. Mode bits: bit0 (0x101) = plain 0x10-byte buffer allocator;
  bit1 + high-nibble policy = codec impl (nibble 0x10→dummy, 0x20→LZNT1 standard mode 1,
  0x40→mode 2, 0x80→mode 3) with `operator_new(0x20058)` objects (policy table in §1.5);
  bit2 (0x204) = **ChunkCacheImplPiece** (no teardown work, DeleteImpl @ :4070-4080).
  `ChunkCache::DeleteImpl` frees the impl and — for the codec impl — the run-array stores
  (`FUN_180005780` on +0x4007, `FUN_1800056b0` "buffer allocator memory leak detected!"
  on +0x4005, :4083-4087).
- **Chunk geometry**: `ChunkCacheImplDiscrete<4096,16>` = 4096-byte codec chunks × 16 units
  (0x10000 store) + 0x10020 match-finder workspace (§1.5); `ChunkCacheBuffer<65536>`.
- **CHardDriveIO** `[NL] ctor @ :8226-8247`: fields — storage iface @ +0x10, manager
  device @ +0x18, disk number @ +0x20, LDM bits @ +0x28..; **static globals
  `s_pStorage` (IBlockDevice) / `s_pDeviceManager` (IManager)** installed by
  `CHardDriveIOSetting::CHardDriveIOSetting(IManager*, IBlockDevice*)` @ :8250-8266;
  `CHardDriveIO::LoadSetting` is an EMPTY function @ :3442-3447. `OpenDisk(n)` @ :8751-8850
  enumerates the manager's devices by index (RTTI interface cast) and stores the nth device.
  `SetLdmInterface`/`SetLdmVolumeAsDisk` @ :9059/:9190 route LDM volume-as-disk IO (LDM
  census: mo-module-map §LdmManager).
- **CHardDriveIOEx** `[NU] :35311-35354` (4 vtable instantiations): adds 4 pointer fields
  (+0x68/+0x70/+0x78/+0x80); its read helper `[NU] FUN_18002d150 @ :35414+` keeps a
  **0x540000-byte (5.5 MB) aligned staging buffer** (field set at +0xd, grow policy
  `max(2×cap, 0x540000)`) for unaligned-range device reads — the convert-workflow IO buffer.
- [ADJ] note: none of these caches change semantics (identical bytes out); they only model
  IO batching for performance parity in the port.

## 6. NTFSUtil .mo line — convert-workflow census (out-of-scope confirmation)

- All FAT-side machinery is `Ntfs2FATProc::` namespaced: `CFatVirtualView` (vftable @
  [NU] :32337/:32444; `_initFat16DbrProc` @ :33423, `_initFat32DbrProc` @ :34130,
  `FatClusterAllocation` @ :32916, `MetaDataWriteProc`, `DirItemWriteProc`),
  `CFatTableProc::FatProc` (:32886/:32954), `CClusterAllocator` (`AllocClusters` @ :56050,
  `_initFreeRangeBySectors` @ :56401, `MarkCluster` @ :56541), `CFatVirtualFileItem::
  DeCompressDataProc` ([NU] :28199 — the copy tree driver calling the extent reader +
  §1 drivers), `CFatVirtualFileItem::DecryptDataProc` (:28288), `CNtfsBaseItem::
  DeCompress/Decrypt(+Over)` (:77497-77601), `CNtfsFileItem::GetAllDataRangeByCluster`
  (:77819), `CNtfsDirItem::_getIndexByContend/_getIndexByInlineData` (:78051/:80539 —
  INDEX_ROOT/INLINE index walking), `CBasePartData::WriteBuffer` (`FUN_18004b6a0` @
  :58297). Per mission scope: the resize/merge/virtual-FAT machinery is EPM-shared
  partition-ops and NOT part of the recovery port; the surfaces that DO serve recovery are
  §1 (decompress) + §2 (attributeparser) + §7 (ntfscopy read path).
- `CNtfsAnalyze::Parse/_parseMFT` exist as vtable symbols ([NU] census :21) — the analyze
  layer feeding the convert; its MFT walk reuses the attributeparser (§2).

## 7. ntfscopy.cpp — the attribute-value copy/read path

- **FUN_18005b3b0** `[NU] @ :70491-71000` (error tags ntfscopy.cpp **:0x981, :0x982,
  :0x985, :0x988, :0x98B, :0x9C3, :0x9E8, :0xA06, :0xA19, :0xA25, :0xA36, :0xA42**):
  the compressed-$DATA copy driver. Context fields: staging buffer `param_1[+0x827]`,
  output buffer `param_1[+0x824]`; **compression unit = `FUN_1800799f0(param_1) << 4`**
  (:70557, :70583 — the +0x2040 size field × 16, i.e. 16 clusters), stored into the unit slot
  via `FUN_180020e80` (:70584). Walks 0x18-stride extent entries `{LCN, ?, flags@+0x7F?…
  sparse flag @ +0x7E}`: **sparse extents → `memset(staging, 0, len)`** (:70870);
  device reads via `FUN_18002d680` (:70719); when the staging window fills
  (`local_a0 = getter << 4`), **either memcpy (when the window was pure zeros, `local_b8`)
  or `FUN_180020e90(unit_ptr, staging, staged_len, output, &out_len)` decompress** —
  :70881-70895 & :70940-70953 (tags :0xA19/:0xA36); then `FUN_18005b2c0` flushes the
  output window (:70897-70908/:70955-70966, tags :0xA25/:0xA42).
- **FUN_180014310** `[NU] @ :15828-16010`: the 64-MiB-staging copy driver (buffer at
  `param_1+0x180`, staging window at +0x4000000 offset — :15888-15891): 0x18-stride run
  entries `{offset, length, flags@+0x10, sparse@+0x11}`; sparse → memset 0 (:15915);
  **compression unit from the attribute context `*(uint*)(*param_2 + 0x7C)`** (:15890);
  decompress via `FUN_180021160(unit, staging, staged, block, dst, &len)` @ :15957-15959;
  the copy also handles the "fill 0xFF" mode (`memset(pvVar10, 0xFF, len)` @ :15990 — a
  wipe/blank mode in the convert workflow).
- **FUN_180059020** `[NU] @ :68821+` (ntfscopy.cpp :0x7E9/:0x7ED/:0x7F0/:0x7F3 tags):
  the 0x540000-buffer copy loop with src/dst cluster-size math (`uVar5 = dstCluster /
  srcCluster`) — convert-workflow framing, cited for the buffer-size table only.
- Net recovery-read semantics from §7 + §1: **resident → memcpy; non-resident plain →
  sector-granular run reads; sparse → zeros; compressed → LZNT1 unit-by-unit decompress
  with zero-header units copied raw; all-zero windows memcpy'd without decode.**

## 8. Constants table (new in this sheet)

| constant | meaning | citation |
|---|---|---|
| (h & 0xFFF) + 3 | LZNT1 chunk total bytes (header included) | ([NU] FUN_1800213e0 @ :25903; FUN_180020e90 @ :25719) |
| h bit 15 (sign test) | chunk compressed flag | ([NU] FUN_1800213e0 @ :25907) |
| 0xB000 \| ((len−3) & 0xFFF) | compressed chunk header (bit15=1, bits12-14=level 3) | ([NL] FUN_1800012b0 @ :567-570) |
| (len−3) & (0xFFF >> n) \| (disp−1) << (4+n) | copy-token: len = low(12−n) bits + 3; disp = high(4+n) bits, stored disp−1 | ([NU] FUN_1800213e0 @ :25933-25941; [NL] FUN_1800012b0 @ :276-300) |
| n = halvings of (out_pos−1) until ≤ 15 (0..8) | position scale for the token split | ([NU] FUN_1800213e0 @ :25930-25932) |
| 1 flag byte / 8 tokens, LSB first | LZNT1 descriptor | ([NU] FUN_1800213e0 @ :25912-25919, :25961, :25965; [NL] FUN_1800012b0 @ :272, :433-434, :488-504) |
| 0x1000 | compressor chunk input cap | ([NL] FUN_1800012b0 @ :188-190) |
| 0x10000 | per-chunk decompress output cap (both drivers) | ([NU] FUN_180020e90 @ :25729; FUN_180021160 @ :25834-25837) |
| first-u16-of-unit == 0 → raw copy | un-compressed compression unit representation | ([NU] FUN_180020e90 @ :25710-25712) |
| 0x1A / 0x21 & 0xFFF8 | $ATTRIBUTE_LIST entry: header size 0x1A, len = (name·2 + 0x21) & ~7 | ([NL] Convert2AttributeListData @ :13414, :13444-13450) |
| unit = u16(item+0x70) × bytes-per-cluster | compression unit (NTFSUtil getter) | ([NU] FUN_180064d30 @ :78247-78255) |
| unit = size(+0x2040) << 4 | compression unit = 16 clusters (ntfscopy path) | ([NU] FUN_18005b3b0 @ :70557, :70583-70584) |
| attr+0x22 (u16) | on-disk compression-unit field (NTFSLib getter, non-resident only) | ([NL] GetCompressionUnitSize @ :6854-6866) |
| flags 0x0001 / 0x8000 (u16 @ +0x0C) | attribute compressed / sparse | ([NL] IsCompressed @ :7700; IsSparseFile @ :7740) |
| 0x18-stride run entry {LCN, start, length} | run list entry model (LCN −1 = sparse) | ([NL] GetDataFromAttribute @ :17117-17140; FUN_180017900 @ :20305+; [NU] FUN_180014310 @ :15900+) |
| 0x10000 / s_u8FileRecordCache | CNtfsMFT record cache: 64 KiB static, run-granular load, fields +0xE0/+0xE8 | ([NL] ReadFileRecord @ :17475, :17495-17527) |
| 0x101C8 | the mftwith0x20 handler object (0x128 header + ~0x100A0 cache) | ([NL] InitMFT @ :17323-17327; ctor teardown @ :10330-10355) |
| 0x20058 / 0x10020 | ChunkCache codec object / LZNT1FindMatchStandard workspace | ([NL] :3983; :3274) |
| 0x540000 | CHardDriveIOEx staging buffer (5.5 MB) | ([NU] FUN_18002d150 @ :35414+) |
| 0x9C040 | FSCTL_SET_COMPRESSION (OS-side "decompress", convert workflow) | ([NU] :24210, :64349) |
| 0xC0000023 | compressor chunk output-undersize status | ([NL] FUN_1800012b0 @ :414) |
| −0x61A1 × 3-byte key >> 4 & 0xFFF | LZNT1FindMatchStandard 3-byte hash | ([NL] :9449) |
| style codes 0x101/0x112/0x122/0x142/0x182/0x204/0xFFFF | ChunkCache policy codes; 0xFFFF auto → 0x101 (<128 MB) else 0x122 | ([NL] CheckStyle @ :3698-3720; CreateImpl @ :3934-3966) |

## 9. Overlap ledger vs REF-NTFS.md ([SD] engine copy)

- **[OVERLAP-S] identical family** (do not re-extract): runlist decode
  ([NL] InitFromSourceDataRun @ :18581-18694 ≡ REF-NTFS §3 — same nibble/size/sign-extension
  semantics; the 7-byte case here is `+0xff00000000000000` ≡ §3's `−0x20000000000000`,
  same value modulo 2^64); record fixup/walk family (CNtfsFileRecord::CheckFileRecord/
  CheckFileRecordMagic/FixupFileRecord/UnfixupFileRecord exist in [NL] :13889-14448 region ≡
  REF-NTFS §2); volume boot checks ([NL] IsNtfsPartition/LoadNtfsVolume ≡ REF-NTFS §12);
  $ATTRIBUTE_LIST entry layout (REF-NTFS §9 — but the .mo line additionally consumes the
  +0x08 VCN and serializes — §3.2/§3.3).
- **Resolved from here for the engine sheet's open items**: (a) sparse-hole content reads =
  ZEROS (memset) — [NL] FUN_180017900 @ :20337-20341 + pre-zeroed GetDataFromAttribute
  (REF-NTFS gap 1); (b) compressed-$DATA read semantics = LZNT1 unit decompression, raw
  zero-header units, zero windows memcpy (REF-NTFS gap 2 — the engine copy itself never
  decompresses, the .mo copy does); (c) $ATTRIBUTE_LIST VCN field IS consumed by the .mo
  line (REF-NTFS gap 11).
- **Still UNRESOLVED (corpus does not document)**: (1) $EFS encrypted-attribute decryption —
  no algorithm anywhere (only the convert-workflow DecryptDataProc range copier, §3.5);
  (2) per-type payload field layouts for $EA/$SECURITY_DESCRIPTOR/$LOGGED_UTILITY_STREAM
  (registration-only, §2); (3) the exact provenance/write-site of the NTFSUtil item's
  +0x70 compression-unit field (formula verified, writer untraced, §1.4); (4) nested
  $ATTRIBUTE_LIST chains (extension records with their own 0x20) — flat single-level
  expansion only, §3.3; (5) XPRESS/LZX — confirmed absent (grep zero hits), so a Win8+
  XPRESS-compressed volume's attributes would fail these paths (documented absence, not a
  gap in extraction).

> Confidence: every claim marked with a citation was read in the decompile this session;
> the LZNT1 decode (§1.1) is presented at step level suitable for a from-scratch Rust
> implementation; the descriptor width (8/byte) is doubly confirmed by compressor+decompressor.
> Doc-only claims are marked. No constants were invented; all magic numbers above are
> byte-exact from the cited lines.
