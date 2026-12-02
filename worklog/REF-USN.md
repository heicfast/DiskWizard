# REF-USN — USN-change-journal backfill chain (behavior spec, port-ready)

> Clean-room reverse-engineering note. Corpus: `/home/z/my-project/DiskWizard_research`
> (read-only). Every claim below was verified against the decompile this session
> unless marked doc-only or UNRESOLVED. Decompile = `[SD]` =
> `re-workspace/reversed/ghidra-searchdll/NTFSSearchDLL_decompiled.c` (62,394 ln);
> citations `FUN_xxxx @ :line-range` (address = 0x + suffix). This expands and
> RE-VERIFIES REF-NTFS.md §7; corrections over §7 and over the task's KNOWN
> CITATIONS are marked **[CORRECTION]** inline. The decompile wins.

## 0. The USN context object (used by every stage)

Constructed by `[SD] FUN_180018570 @ :19349-19380`, destroyed by
`FUN_180018630 @ :19385-19417` (entry/name cleanup via `FUN_1800199a0 @ :20190-20210`).
Layout, all offsets verified against ctor/dtor/uses:

| offset | content | evidence |
|---|---|---|
| +0x00 | caller "owner/base" param (set from FUN_180018740 param_5 @ :19447-19448); no consumer found in the chain | :19448, ctor :19372 |
| +0x08 | device object (vtable: slot +8 = read, slot +0x28 = sector-size getter) | :19450, :20244 |
| +0x10 | unit = **sectors per cluster** (param_4; default 8) | :19452-19457, :20246-20250; source FUN_1800020f0 @ :980/:1015 (**[CORRECTION]**: REF-NTFS §7 left the unit ambiguous; it is spc, not sectors-per-record) |
| +0x18 | the `$UsnJrnl` props object (set when $J opened) | :19895, :20309; checked at :759 |
| +0x20/+0x28 | std::map #1 (heap sentinel; populated by no site found — stays empty) | ctor :19355-19358, cleared in FUN_1800199a0 @ :20206 |
| +0x30/+0x38 | **map A** = std::map<u64 record_number, Entry*> (embedded: +0x30 _Myhead, +0x38 _Mysize) | ctor :19359-19362; insert :20102-20103; consumer walk :20149-20167 |
| +0x40/+0x48/+0x50 | std::vector<Entry*> (all kept entries) | ctor :19363-19365; push :20111-20121; free :20196-20205 |
| +0x58 | 1 MiB staging buffer (cross-chunk record carry) | ctor :19376-19378; used :20008-20046 |
| +0x60 | leftover byte count in the staging buffer | :20016, :20037-20046 |
| +0x68/+0x70 | **map B** = directory map, std::map<u64 packed-ref, Entry*> | ctor :19366-19369; insert :20108-20109; walked by FUN_180010c00 |
| +0x78 | base byte offset added to every cluster-derived sector offset (boot path: 0 @ :19451; lost-MFT path: param_6 @ :20245) | :19634, :19947, :20245 |
| +0x80 | **mode flag**: 1 = keep ALL USN records (not just deletions) | ctor :19371; filter :20098; set to 1 in FUN_180010c00 (**[CORRECTION]**: this RESOLVES REF-NTFS gap #10 — the enabler is the lost-MFT/raw-scan path) |

Embedded MSVC map nodes: `_Left` +0x00, `_Parent` +0x08, `_Right` +0x10,
`_Color` +0x18, `_Isnil` +0x19, key +0x20 (node[4]), value +0x28 (node[5]) —
the consumer's walk (`:20153-20163`) matches this layout exactly.

The 0x38-byte **Entry** object (`FUN_1800196d0` alloc @ :20076):

| offset | content | source (USN record +X) |
|---|---|---|
| +0x00 | file reference (u64) | +0x08 |
| +0x08 | parent file reference (u64) | +0x10 |
| +0x10 | reason (u32) | +0x28 |
| +0x18 | timestamp (u64, FILETIME) | +0x20 |
| +0x20 | file attributes (u32) | +0x34 |
| +0x28 | converted name (char*, heap; freed at teardown :20200) | +0x3C (UTF-16 → UTF-8) |
| +0x30 | converted name byte length (u16) | converter output |

## 1. $Extend location (root-directory index walk)

Driver: `[SD] FUN_180018740 @ :19422-19563`, called once at controller open
(`FUN_1800019e0` @ :757-758, with the device at controller+0x98 and the USN
context at controller+0x318).

1. **Inputs**: param_3 = the `$MFT` run-descriptor list (a vector of 0x18-byte
   `{LCN, ?, length-clusters}` entries, produced by the boot bootstrap
   `FUN_1800020f0 @ :937+` → `FUN_18001a3c0` writing through its param_4+5
   out-slot into the caller's local at :757); param_4 = sectors per cluster;
   param_5 = owner param. `FUN_1800020f0` fills the out-struct: `param_4[0]` =
   $MFT start sector (LCN × spc, :972/:1009), `param_4[1]` = $MFTMirr, `+0x1C` =
   record size, `param_4[3]` low u32 = spc (:980/:1015) — the low half becomes
   param_4 of FUN_180018740 at :757.
2. **Run list copy** (:19467-19468): `FUN_180013230` makes an empty list sentinel
   (node {next,prev,data} 0x18 bytes, self-linked @ :14773-14782); `FUN_180040690`
   (@ :51596-51637) copies each 0x18-byte run descriptor element into it.
   Empty/absent run list → the `local_48 != 0` guard (:19469) fails → chain aborts.
3. **$MFT head read** (:19460, :19470-19475): a zeroed buffer of
   `sector_size × 0x14` bytes (`FUN_180019d40 @ :20329-20351`), read 0x14 (20)
   sectors at the first run's start (`spc × desc.field0`, :19470) via device
   vtable slot +8 — offsets/lengths at this vtable are **sector-granular**
   (confirmed by FUN_1800193c0's chunk math, §4).
4. **$Root record pointer** (:19477-19485): `piVar10 = buffer + 0x1400` when the
   sector size is 0x200, else `buffer + sector_size × 5` — i.e. MFT record 5
   ($Root) under the two standard configurations (1 KiB records on 512 B
   sectors; sector-sized records on 4 KiB sectors). Record 5 is validated by
   `FUN_180041bb0(piVar10, 0x400)` (:19486).
5. **$Extend lookup** `FUN_180018a80 @ :19568-19663` (param_2 = the $Root record):
   - Requires a `$INDEX_ALLOCATION` (type 0xA0) attribute — found directly in
     the raw record (`FUN_180041850(rec, 0xA0, 0)` @ :19597) or through the
     record wrapper (`FUN_180042ef0` + `FUN_1800431d0` @ :19607-19616, which
     follows `$ATTRIBUTE_LIST` extension records), then `FUN_1800430b0` @ :19618.
     **A resident `$INDEX_ROOT` of $Root is never consulted** — no $INDEX_ROOT
     fallback exists.
   - The attribute must be non-resident with a decodable runlist:
     `FUN_180043b40` (content ptr) / `FUN_180043b00` (length) → `FUN_180040b80`
     (:19625-19627), validated by `FUN_180040b50` (:19628-19629).
   - Reads **one** index block: 8 sectors at
     `run0_LCN × unit + ctx+0x78` into a 0x8000 buffer (:19632-19635) — a single
     4 KiB INDX block (0x8000 covers 4 KiB sectors). Only the FIRST index block
     of the B-tree is read; deeper trees are not walked.
   - `FUN_180046530 @ :55342-55395` parses it: INDX validation
     (`FUN_180045d60`), then entry iteration **per 0x1000-byte page**
     (:55369-55390), inserting entries via `FUN_1800304d0`; loop breaks on
     end-flag (`*(u16*)(entry+0xC) & 2` — INDEX_ENTRY_END), zero entry length,
     or the **0x1F5 (501) entries-per-page cap** (:55387).
   - Lookup `L"$Extend"` (7 wide chars, wstring assign `FUN_180019ee0` @ :19641,
     builder @ :20450-20479) via `FUN_180046320 → FUN_180046390` @ :19642/
     :55264-55337: each candidate entry's `$FILE_NAME` key is copied
     (`name length u8 at entry+0x50, name WCHARs at entry+0x52`, memcpy of
     `len << 1` bytes @ :55316) into a 600-byte buffer and compared by
     `FUN_1800306d0 → FUN_180030c90 → FUN_180030e70/FUN_180030ed0`
     (:39043-39158): **exact, case-SENSITIVE, equal-length** USHORT compare —
     no UpCase folding.
   - Hit: `*entry & 0xFFFFFFFFFFFF` — the low 48 bits of the INDEX_ENTRY's MFT
     reference = the $Extend record number (:19643-19644). Miss/damage:
     returns −1 (0xFFFFFFFFFFFFFFFF) (:19591, :19699).
6. **Record-number → sector offset** (:19489-19512): walk the $MFT run list;
   cumulative records per run = `run.length_clusters × unit / 2` and the
   in-run term = `(rec# − cumulative) × 2` (:19495, :19497) — **both hardcode
   sectors-per-record = 2** (the standard 1 KiB-record case); the run start is
   converted as `spc × run_start_LCN`. Net: the code assumes 1 KiB MFT records
   in the intra-run math regardless of the volume's real record size.
7. **$Extend not found or damaged** (returns −1): `FUN_180018740` skips the
   $UsnJrnl stages entirely (guard `0 < uVar6` @ :19489/19500), ctx+0x18 stays
   NULL, the `*(param_1+0x330) != 0` check at :759 fails, no $J read happens,
   both maps stay empty, and the consumers no-op. **No fallback path exists**
   (no $LogFile-based recovery, no alternate location, no error surfaced).

## 2. $UsnJrnl record location inside $Extend

`[SD] FUN_180018d80 @ :19668-19798` (param_2 = $Extend record's sector offset
from stage 1.6):

1. Reads 2 sectors (one MFT record) into a 0x2000 buffer (:19701-19705;
   0x2000 covers a 4 KiB-sector record).
2. Wraps it (`FUN_1800431d0(..., 0x400, ...)` @ :19708) and builds props with
   `FUN_180006db0(0, wrap, sector_size × ctx+0x10, ...)` @ :19709-19714 —
   **the record-size cap passed to the props builder is `sector × spc` (the
   cluster size), not the MFT record size** (quirk; harmless for $Extend's
   tiny attributes but a port-relevant delta).
3. Name gate: 8-byte compare of the props name against `"$Extend"` **including
   the NUL** (`*(char*)(name+i) != "$Extend"[i]` for i=0..7, :19728-19732) —
   byte-exact, case-sensitive ANSI; mismatch aborts.
4. Requires a resident `$INDEX_ROOT` (type 0x90) in the $Extend record
   (:19733): `FUN_1800430b0(wrap, 0x90, ...)` then `FUN_1800460e0` (@ :55158-
   55182) which itself requires the resident form (`FUN_180045400`:
   `attr+8 == 0` @ :54637-54641) and returns the INDEX_ROOT payload.
5. Requires the index-header flags byte at content+0x1C to be **≠ 1**
   (:19734-19735) — i.e. $Extend's index must NOT be flagged
   INDEX_LARGE_INDEX. If $Extend's directory index grew into an
   $INDEX_ALLOCATION (children), the lookup is skipped and the function fails:
   **there is no index-allocation fallback for the $Extend directory itself.**
6. Resident entry iteration: `FUN_180046060` (@ :55130-55153) yields
   `{entries offset from attr (FirstEntryOffset+0x10+content offset),
   total entry size}`; `FUN_180046230` (@ :55232-55259) iterates INDEX_ENTRYs
   (advance by `*(u16*)(entry+8)`; stop at total-size, INDEX_ENTRY_END
   (`entry+0xC & 2`), zero length, or the **0x1F5 (501) entries cap**,
   :55253-55254) building the name→MFT-ref map.
7. Lookup `L"$UsnJrnl"` (8 wide chars, `FUN_180019ee0` @ :19761) via
   `FUN_180046390` (:19762) — same exact case-sensitive wide compare as §1.5.
   Hit: record number = `*entry & 0xFFFFFFFFFFFF` (:19776); miss: −1
   (:19706, :19699-analog). Both index-block sizes here are 2-sector reads
   (0x2000 buffers); the INDEX_ROOT itself is never larger than the record.

## 3. The $J stream open

Boot-path: `[SD] FUN_1800190d0 @ :19805-19908` (called :19524 with the
$UsnJrnl record's sector offset). Lost-MFT/raw-scan path twin:
`FUN_180019a20 @ :20217-20324` (called from FUN_180010c00 @ :12589 with a
record offset found by the raw scan; byte-identical body, plus it sets
ctx+0x78 = base @ :20245 and takes the record offset as param_4).

1. Reads 2 sectors at the record offset into a 0x2000 buffer (:19839-19843 /
   :20253-20257); wraps and builds props (`FUN_180006db0(param_3, wrap,
   sector × unit, ...)` @ :19848-19854 — same cluster-size cap quirk as §2.2;
   param_1 = the record's sector offset is stored at props+0x40 via
   FUN_180006db0 :5373/:5423).
2. Name gate: `strcmp(props_name, "$UsnJrnl") == 0` (:19868-19869 /
   :20282-20283) — plain ANSI strcmp, case-sensitive. Mismatch → fail (no $J).
3. **$DATA iteration**: `FUN_1800430b0(wrap, 0x80, index, ...)` in a loop of at
   most **10** attributes (index 0..9, `while (uVar9 < 10)` @ :19872-19888 /
   :20286-20302). For each $DATA attribute:
   - must be **non-resident** (`FUN_180045400(attr) == 0`, i.e. `attr+8 != 0`
     resident-flag clear — @ :19875-19876/:20289-20290; resident $DATA is
     skipped — a resident $J is never opened);
   - `FUN_1800452b0(attr, &len)` (@ :54554-54581) returns the attribute name
     and its length; the "$J" test (:19878-19880/:20293-20294):
     `name != NULL && len < 3 && name[0] == '$'(0x24) && name[1] == 'J'(0x4A)`.
     **Identification is purely by this 2-character name check**; "$Max" (4
     chars) and "$MaxId" (6 chars) fail `len < 3` and the char test and are
     skipped — nothing else distinguishes $J, and no unnamed-stream fallback
     exists (unnamed $DATA: `FUN_1800452b0` yields length 0/name NULL →
     `*psVar6 == 0x24` on a null pointer would fault, so in practice the
     name-length guard `psVar6 != NULL` and `len < 3` carry the filter);
   - on match: `FUN_180044e60(attr, &out2, &out3, runmap, 1)` (:19883 /
     :20297; body @ :54364-54395): sanity `FUN_1800454a0(attr, attr_len)`
     (≥0x10, fits, non-resident runlist plausible), then decodes the
     attribute's runlist (`FUN_180043b40/FUN_180043b00` → `FUN_180040b80`)
     into the run map.
   - after the loop: `FUN_180040b10` finalize → `FUN_1800068d0` (@ :4968-5012)
     materializes the run map into a `CNoneResidentNTFSDataRunList` (0x48-byte
     object, one {LCN,length} pair per run) → `FUN_180003250` installs it into
     the $UsnJrnl props (:19890-19891/:20304-20305) → ctx+0x18 = props
     (:19895/:20309).
4. Sparse/mirroring: **no $J mirroring logic exists**; the reader simply
   iterates the decoded runs (sparse runs skipped at read time, §4). The
   stream's allocated/real size fields are not consulted to bound reading —
   the run lengths themselves are the extent source. Success = ctx+0x18 set
   (return 1); failure releases the props and returns 0 (:19901-19907).

## 4. $J read + USN_RECORD framing

Reader `[SD] FUN_1800193c0 @ :19913-19988`, called at :760 (controller open,
only if ctx+0x18 != 0 @ :759) and at :12593 (the raw-scan USN context):

1. Gets the run-list object from the props via **virtual slot +0x78**
   (:19933-19934); NULL → return 0 (journal absent).
2. Allocates a **0xA00064-byte** buffer (10 MiB + 0x64) (:19938-19939); chunk
   size = `0xA00000 / sector_size` **sectors** (:19940-19941) — i.e. up to
   10 MiB of data per device read, offsets/lengths in sectors.
3. Iterates ALL runs of the $J stream via the open-addressed pair table
   (first `FUN_1800340b0` :19937, advance :19969-19981):
   - **sparse runs (LCN == −1) are skipped** (:19944);
   - run extent = `run.length × ctx+0x10` sectors (spc), offsets
     `intra + spc × LCN + ctx+0x78` (:19945-19959);
   - each chunk: memset, device read, then `FUN_180019570(ctx, buf,
     sector_size × chunk_sectors)` (:19952-19962) — the parse gets the chunk's
     BYTE count. A read failure aborts the whole journal read (:19960).
   No journal-size cap, no VCN bound, no wrap-around detection: the entire
   $J stream is read linearly; the NTFS circular-journal wrap (old records
   overwritten at the allocation tail) is NOT detected — the tail is parsed
   as-is, and stale/garbage tails are only rejected by the framing checks below.
4. **Framing/parse `FUN_180019570 @ :19993-20051`:**
   - Leftover carry: if ctx+0x60 != 0, the staging buffer (ctx+0x58, 1 MiB)
     holds a partial record; `uVar2 = *(u32*)staging` = its declared length;
     `need = length − have`; if `0 < need && length < 0x100000`: append `need`
     bytes from the new chunk, parse the completed record
     (`FUN_1800196d0(ctx, staging)`), clear the carry, skip `need` bytes
     (:20008-20018).
   - Loop from offset 0 to the chunk byte count (:20021-20035):
     - `*(u32*)(p+0)` = RecordLength; **`> 0x200` → break** (stop the whole
       chunk; :20023) — records longer than 512 bytes (V2 names > 226 chars)
       are dropped as garbage;
     - `== 0` → skip 4 bytes of padding (:20024-20027) — zero-padding at the
       end of the journal allocation is stepped over, not treated as end;
     - else parse one record (`FUN_1800196d0`), advance by RecordLength
       (:20029-20030); the consumed cursor `iVar6` only advances when the
       record ends within the chunk (:20031-20033).
   - Tail carry: unconsumed bytes (from a straddling record or the >0x200
     break) are stashed as the new leftover, capped at `< 0x100000` — larger
     tails are dropped (:20036-20047). Note: a record that stopped the loop by
     being >0x200 is stashed too, and the merge path parses it WITHOUT the
     0x200 filter (:20008-20018) — the filter applies only to in-chunk framing.
5. **Field map actually read** (all in `FUN_1800196d0 @ :20056-20127`;
   **[CORRECTION]** to the task's KNOWN CITATION: the reference reads the V2
   layout — FileNameLength is a **u16 @ +0x38** and the name is at **+0x3C**;
   the +0x40/+0x44/+0x48 offsets in the task text are not what the code does):

| USN record offset | width | field | use |
|---|---|---|---|
| +0x00 | u32 | RecordLength | framing/advance (:20023, :20029-20030) |
| +0x08 | u64 | FileReferenceNumber | entry+0x00; map keys (:20080, :20099-20107) |
| +0x10 | u64 | ParentFileReferenceNumber | entry+0x08; the correction value (:20081, :20179) |
| +0x20 | u64 | TimeStamp (FILETIME) | entry+0x18; placeholder timestamps (:20083, :12605) |
| +0x28 | u32 | Reason | delete filter bit 0x200 (:20082, :20098) |
| +0x34 | u32 | FileAttributes | entry+0x20; directory test bit 0x10 (:20079, :20104) |
| +0x38 | u16 | FileNameLength | converter input `>> 1` = WCHAR count (:20088, :20093) |
| +0x3C | WCHAR[] | FileName | name source (:20077, conversion below) |

   **Never read**: MajorVersion (+0x04), MinorVersion (+0x06), Usn (+0x18),
   SourceInfo (+0x2C), SecurityId (+0x30), FileNameOffset (+0x3A). There is
   **no V2/V3 version handling** — the parser is V2-only by construction; a
   V3 journal (u32 FileNameLength at +0x38, name at +0x40) would be misread
   (see UNRESOLVED).
6. Name conversion (:20084-20096): `FUN_180006610` first —
   `WideCharToMultiByte(0xFDE9, 0, ...)` = **UTF-8** (two-pass, :4860-4878);
   on failure `FUN_1800066f0` — ANSI code page with
   `WC_NO_BEST_FIT_CHARS` and a `'_'` default char (:4883-4906). The same
   converter pair is used by the props builder for $FILE_NAME
   (`FUN_180006db0` :5333-5336), which is what makes the consumer's byte-exact
   name compare coherent. Converted length stored at entry+0x30 (u16, :20097).

## 5. The parse loop — filters, maps, what is "interesting"

Per record (`FUN_1800196d0 @ :20056-20127`), after the entry object is built:

1. **Interesting gate** (:20098): keep the record iff
   `ctx+0x80 != 0 (all-records mode)` **OR** `Reason & 0x200`
   (USN_REASON_FILE_DELETE). Uninteresting records: the entry and name are
   freed and nothing is inserted (:20123-20126). In the default boot-path
   context (+0x80 = 0) only DELETION records are kept; the raw-scan context
   sets +0x80 = 1 before reading (§7), keeping everything.
2. **Map A insert** (:20099-20103): key = `FileReferenceNumber &
   0xFFFFFFFFFFFF` (**MFT record number only — the sequence number is
   dropped**), value = the entry. `FUN_18001a170` (@ :20595-20607) pre-creates
   the node (16-byte {key,value} copy) and `FUN_18001a1c0` (@ :20613+)
   inserts with **duplicate-key rejection** — the pre-created node is freed
   and the existing node kept (the twin directory-map insert
   `FUN_1800144c0 @ :15857-15927` shows the exact duplicate path:
   `free(param_5)` + return existing @ :15916-15924). Net effect: **the
   FIRST USN record seen for a record number wins** (stream order = journal
   order = chronological) — first-wins, NOT latest-wins; record-number reuse
   after deletion silently keeps the stale entry.
3. **Directory map insert** (:20104-20110): if `FileAttributes & 0x10`
   (FILE_ATTRIBUTE_DIRECTORY — attributes stored at entry+0x20, read back at
   :20104), insert into map B with the **rotated key**
   `(FileReferenceNumber << 0x10) | (FileReferenceNumber >> 0x30)` = 
   `(record_number << 16) | sequence` (:20107), value = the entry
   (`FUN_1800151c0` lookup / `FUN_1800144c0` insert). So the directory map is
   keyed by record number AND sequence. Directories are inserted in ADDITION
   to map A/vector — but only if the record passed the interesting gate.
4. **Vector push** (:20111-20121): every kept entry is appended to the
   ctx+0x40 vector (the teardown frees exactly these, :20196-20205).
5. Batching/ordering: strictly sequential over the $J runs in run-list order,
   10 MiB chunks, one record at a time, with the 1 MiB staging carry for
   records straddling chunk boundaries (§4.4). No parallelism, no early exit.

## 6. The consumer / backfill

Primary consumer `[SD] FUN_1800198a0 @ :20132-20185`, invoked from two sites
with `(usn_ctx, props, &parent_ref_slot)`:

- `FUN_180016440 @ :17781` — inside the chunked-MFT scan driver's tree
  builder (host `FUN_180016750 @ :17843+`, call chain :18024 → :17781);
- `FUN_180017390 @ :18478` — the per-record props→tree processor (host
  `FUN_180017cf0 @ :18875+`, call at :18985).

Behavior, line-exact:

1. Gates (:20146-20148): `props` virtual **slot +0x10** (name getter) must
   return non-NULL; virtual **slot +0x68** must return flags with **bit 0
   set** (the props status getter gating the correction — the deleted/lost
   marker per the props build, FUN_180006db0 sets the deleted marker byte
   props+0x3d at :5374-5380; exact bit identity at slot +0x68 not separately
   verified — see UNRESOLVED); and map A must be non-empty
   (`*(param_1+0x30) != 0`).
2. **Map A lookup by the target's own record number** — **[CORRECTION]** of
   REF-NTFS §7 ("timestamp-ordered map", "floor search"): map A is keyed by
   MFT record number, and the walk at :20153-20163 is a `lower_bound` over
   that key (MSVC tree walk: `node.key < props+0x58 → right`, else candidate,
   left). The guard at :20165-20167 rejects when the candidate key is
   strictly greater than the target — so the lookup requires an **EXACT
   record-number match** (`props+0x58` = the record's MFT record number,
   stored by the props builder from `FUN_180042ff0` @ :5432; verified again
   in the USN placeholder synthesis at :12612). No timestamp participates in
   the lookup.
3. **Name match** (:20168-20177): byte-exact ANSI/UTF-8 `strcmp`-loop between
   the entry name (entry+0x28, from the USN record's UTF-16 name via the
   §4.6 converter) and the props name (slot +0x10, from $FILE_NAME via the
   same converter) — **case-sensitive, exact**. Mismatch → nothing happens.
4. **The correction** (:20178-20181): `uVar5 = *(u64*)(entry+8) &
   0xFFFFFFFFFFFF` — the USN record's **ParentFileReferenceNumber, sequence
   stripped** (the parent MFT record number). If it differs from
   `*param_3`, it is written there. **[CORRECTION]** of the task's framing:
   "corrected" means exactly one thing — **the parent record-number slot is
   replaced**; no timestamp adoption, no name change, no sequence transfer.
5. Where the slot points differs by caller:
   - `FUN_180016440` (:17780-17785): param_3 = `&tree_node+0x28` — the tree
     node's parent-reference field; the corrected value is then used by the
     tree-add `FUN_180016f10(param_1, props[0xb] /*record*/, *puVar1
     /*corrected parent*/, props, ...)` (:17785). Precondition block at
     :17727-17736: record number > 14 (skips metafiles), and the node is a
     directory (`props+0x23 & 0x10`) or `FUN_1800161f0` (parent-presence
     check) failed — i.e. orphaned/lost records; the USN record then
     **re-parents the lost node under its last-known USN parent**.
   - `FUN_180017390` (:18465-18484): the props builder's parent output
     (initialized −1 at :18465, filled by FUN_180006db0's param_4 from
     $FILE_NAME at :5279-5282) is corrected at :18478-18480 before the first
     use; the corrected value installs into the tree node only while the
     node's slot is still −1 (:18482-18484).
   In both, a failed lookup/match leaves the slot untouched — the USN chain
   only ever ADDS a parent, never clears one.
6. **Second consumer path — directory skeleton synthesis** `[SD]
   FUN_180010c00 @ :12547-12690` (host `FUN_18000a040`, call at :7781 — the
   raw-scan/lost-MFT line): for each volume object in the map at param_1+0x140
   (:12576-12583), builds a FRESH USN context, opens $UsnJrnl by record offset
   (`FUN_180019a20`, :12588-12591), and on success (the aliased stack locals
   at :12592: the ctx+0x18 props-slot check and the ctx+0x80 mode flag = 1 —
   the all-records enabler, §0) reads the whole $J (`FUN_1800193c0` :12593).
   It then walks the **directory map** (ctx+0x68) and for every entry with a
   name (:12596-12597) whose record number is **> 14** (:12621) synthesizes a
   props object (:12598-12620): all three timestamps = the USN TimeStamp
   (:12603-12605), directory flag props+0x23 = 0x10 (:12610), deleted marker
   props+0x3d = 1 (:12611), record number props+0x58 = entry ref & 0xFFFFFFFFFFFF
   (:12612), sequence props+0x68 = ref >> 0x30 (:12615), parent sequence
   props+0x6a = the u16 at entry+0x0E (:12602/:12616), name via props vtable
   slot +8 (:12620) — and a tree node {props@+0x30, record@+0x50, parent
   record = entry parent-ref & 0xFFFFFFFFFFFF @+0x48, type 2 @+0x6c}
   (:12622-12636), pushed into the volume object's collection. Observable
   outcome: **a directory skeleton is reconstructed from the journal** for
   volumes whose MFT is damaged, giving orphaned files a parent path instead
   of "File Path Lost". The context is torn down after the walk
   (FUN_180018630, :12664).
7. Latest-wins rules: none — see §5.2 (map A first-wins) and §6.2 (exact
   record-number match). Multiple USN records for one file (create/rename/
   delete chains) collapse to the FIRST kept record's parent.

## 7. Integration into the scan flow

- **Builder**: the complete-search controller open `FUN_1800019e0 @ :589-781`
  builds the journal map at open time (:757-758), right after the boot
  bootstrap (:647) and the volume-props setup; the $J read runs immediately
  after (:759-761) if the open succeeded — i.e. the map is built BEFORE any
  MFT scanning, once per volume, at controller open (complete/deep line;
  `CNTFSSearchController` vftable @ :5929/:6295). `FUN_180018740` has exactly
  one caller (:757); the quick searcher (`CNTFSQuickSearch`, :339-396/:17431)
  never calls it, never builds the journal map, and its consumers therefore
  see an empty map. **[CORRECTION]** to the task's phrasing: the map is not
  "quick vs complete" conditional — it is complete-only (plus the separate
  raw-scan context of §6.6, built on demand per damaged-volume object).
- **Consumers**: FUN_180016440 (via the chunked-MFT scan driver
  FUN_180016750, the complete scan's record loop) and FUN_180017390 (via
  FUN_180017cf0's record processor) — both correct parents during tree
  building, i.e. during the scan, after the map was built at open.
- **Memory shape**: no explicit bound on map A/map B/vector size — memory
  grows with kept USN records (deletion records on the boot path: worst case
  one entry + one name allocation per deleted-record USN entry, plus one 0x38
  entry + 48-byte tree node per distinct record number). Fixed buffers: 1 MiB
  staging, 0xA00064 chunk, 0x2000/0x8000 record/index buffers. Caps that do
  exist: 10 $DATA attributes per $UsnJrnl record (§3), 501 entries per index
  page (§1/§2), 512-byte record filter (§4), 1 MiB carry cap.
- **$J absent** (the common case: no journal, journal disabled, or $Extend
  damaged): ctx+0x18 stays NULL → the :759 guard skips the read → empty maps
  → consumers no-op. The scan proceeds identically minus the backfill; no
  error, no retry, no $LogFile fallback anywhere in the chain.
- **Observable difference made**: (a) lost/orphaned records whose name
  matches the journal get a real parent (path reconstruction) instead of the
  "File Path Lost" bucket (§6.5, DRWUI-side marker per REF-NTFS §8); (b) on
  damaged-MFT volumes the directory skeleton is rebuilt wholesale from the
  journal (§6.6); (c) name and timestamps are NEVER backfilled from the
  journal — only the parent reference.

## 8. UNRESOLVED ledger (never invent)

1. **Props vtable slot +0x68 bit 0** — gates the correction in FUN_1800198a0
   (:20147); by position and usage it is a status getter whose bit 0 aligns
   with the deleted marker (props+0x3d, FUN_180006db0 :5374-5380), but the
   slot's exact getter was not decoded.
2. **Map #1 (ctx+0x20)** — allocated, cleared, and freed like the other two
   maps, but no insert site exists in the corpus; purpose unknown.
3. **ctx+0x00 (param_5 of FUN_180018740)** — stored, never read in the chain.
4. **V3 journals** — no version field is read; a USN_RECORD_V3 stream would
   be misframed (u32 FileNameLength at +0x38, name at +0x40 vs the u16/+0x3C
   reads). Whether any V3 journal actually survives the >0x200 filter long
   enough to matter is undetermined.
5. **The 20-sector $MFT head read + record-5 assumption** — FUN_180018740's
   intra-run math and the $Root pointer (`buffer+0x1400` /
   `buffer+sector×5`, :19477-19484, :19495-19497) hardcode 1 KiB MFT records;
   behavior on 4 KiB-record volumes is unverified (likely mis-locates $Root).
6. **FUN_18000a040 / FUN_180017cf0 call topology** — the exact scan phase
   (raw-scan vs deep) of the FUN_180010c00 and FUN_180017390 hosts is
   inferred from context (hosts of the raw-scan USN context and the record
   processor respectively), not from a decoded dispatch table; REF-NTFS §11
   gap 4 stands.
7. **FUN_1800161f0 / FUN_180016f10 internals** — cited as the parent-presence
   check and the tree-add from their call shapes; bodies not re-verified.
8. **Slot+0x70 virtual call** at :17777 (`(props->vt[+0x70])(props, 1)`) —
   identity unknown (AddRef-like marker in the lost-record path).
9. **Journal wrap-around garbage tolerance** — no wrap detection exists;
   whether the >0x200/zero-length framing alone is sufficient for real
   circular journals (torn tail records) is unverified behaviorally.
10. **FUN_18001a1c0's tail** (:20674-20700) — the insert/rebalance tail was
    skimmed; duplicate-rejection cited from the twin FUN_1800144c0.

## Cross-references

REF-NTFS.md §7 (superseded by this sheet where marked [CORRECTION]), §4
($FILE_NAME/props field map), §6 (deleted detection), §8 ("File Path Lost"
bucket, DRWUI markers), §11 (quick vs complete). REF-PARAMETERS.md (buffer
table). ntfs-engine--deep-dive.md §"Quick vs Complete" and :108/:174 (strcmp
sites 9070/19761/19868/20282 — the doc's shallow coverage matches; nothing
beyond what this sheet documents).
