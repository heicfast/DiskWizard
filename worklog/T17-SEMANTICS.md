# T17-SEMANTICS — Scan-time semantics of the raw_signs.json signature engine (code-pinned)

> Agent C evidence dig, 2026-12-02. Corpus: `/home/z/my-project/repos/DiskWizard_research` (read-only).
> Primary decompile = `re-workspace/reversed/ghidra-searchdll/RAWSearchDLL_decompiled.c` (cited as **G:line**).
> Secondary = `re-workspace/reversed/ci-multitool/searchdll/RAWSearchDLL/retdec_decompiled.c` (cited as **R:line**).
> Docs cited by name. Companion sheet: `worklog/REF-SIGNATURES.md` (§9 UNRESOLVED ledger — this file resolves its items 1, 2, 3-partial, 5).
> Everything below marked [CODE] was read first-hand in the decompile this session. Where the corpus is silent: **UNRESOLVED**.

---

## 0. Executive summary of what changed vs REF-SIGNATURES.md

1. **The scan-time consumer IS found** (§1): `FUN_1800205b0` + the flat-array matcher `FUN_18001fd30`, the singleton `FUN_18001fae0`, and the pending-candidate loop `FUN_18000d670`. REF §9.2 RESOLVED.
2. **The confidence field is parsed NOWHERE** — FUN_18001e510 consumes only fields 0/1; the parsed record type has no room for it; no scan-time code reads it. The docs' "header+tail+confidence combination ranking" has no code basis. REF §9.1 RESOLVED (negatively). Overlap resolution = sort by sign length DESC + first-match-wins.
3. **min/max are KILOBYTES, not bytes** — every gate compares bytes against `value << 10`. REF §1.2's "size gate in bytes" is wrong.
4. **Tail-offset arithmetic pinned** (§1.3): a tail sign (offset O, length L) is placed at `[SIZE-(50-O), SIZE-(50-O)+L)` — **neither** of the two candidate readings `[SIZE-O-L, SIZE-O)` / `[SIZE-O, SIZE-O+L)`. Verified against 4 shipped entries.
5. **Dispatch order pinned** (§2): 4CC map **first**, u16 map second, full analyser list (raw_signs/CommonRaw) last. The doc's [INFERRED] "u16 first" order is contradicted by code.
6. **The complete u16 table reproduced from code** (§3): 32 distinct keys / 34 registrations — the doc's "39 keys, ranges 0xFFF2-0xFFFF" is wrong; actual MPEG-sync keys are FFE2-FFE7, FFF1-FFF7, FFFA-FFFD, FFFE(×2), FFFF; 0xFFF8/0xFFF9 do not exist; 0x3939 ("99") is in the code but missing from the doc.
7. All 8 grammar validators verified with several corrections to the docs (ZIP +0x1a field/range, status 0xd meaning, padding-extension direction, WPG 0x45 = type-ID not size, PDF version-digit window, ZIP LFH anchor bound).

---

## Q1. The scan-time consumer of the raw_signs.json maps

### 1.1 Where the loaded maps live (loader → singleton)

Loader `FUN_18001ea40` (G:23765, defined; loads `raw_signs.json` at G:23836) parses per-extension (REF §1.3 stands) and moves three maps into `*param_1` at its end [CODE]:

- G:24172 `FUN_180025710(param_1, local_3e8)` → object **+0x00 = min/max map**
- G:24175 `FUN_1800255c0(param_1+2, local_3d8)` → object **+0x10 = map A**
- G:24178 `FUN_1800255c0(param_1+4, local_3c8)` → object **+0x20 = map B**

Which of A/B is header/tail is fixed by the block flag of `FUN_18001f460` (G:24232): at G:24266-24269 `_Src = "tail"; if ((char)param_3 != '\0') _Src = "header";` — so the flag=1 call at G:24106 parses `"header"` into `local_320` (inserted into `local_3c8` at G:24110-24111) and the flag=0 call at G:24108 parses `"tail"` into `local_338` (inserted into `local_3d8` at G:24113-24116). Therefore [CODE]: **object+0x10 (local_3d8) = TAIL map; object+0x20 (local_3c8) = HEADER map.**

The loader is invoked exactly once through `std::_Execute_once` (once-flag `DAT_1801183a8`) with the initializer at `LAB_180022b90` (G:24585-24586; the initializer's call to FUN_18001ea40 is visible only in retdec: R:34462, address 0x180022bbe inside `function_180022b90`). The initializer move-assigns the three maps into the globals.

**Singleton accessor `FUN_18001fae0`** (G:24533) returns at G:24610-24612 [CODE]:
- slot 0 = `&DAT_180118380` = **min/max map** (ctor `FUN_180021380`, G:24568 — same map type as loader local_3e8)
- slot 1 = `&DAT_180118358` = **TAIL map** (ctor `FUN_180021460`, G:24558)
- slot 2 = `&DAT_180118328` = **HEADER map** (ctor `FUN_180021460`, G:24603)

### 1.2 The consumers (all call sites of FUN_18001fae0: G:24803, G:25126, G:25172, G:27241)

1. **`FUN_18001fd30`** (G:24621) — flat HEADER-record matcher. Once-init (once-flag `DAT_180118340`, G:24672) runs `FUN_1800232b0` (G:27228) which walks the **HEADER map** (`DAT_180118328`, read as slot 2 at G:27242) and appends each node's sign records into the global flat array `DAT_180118390..DAT_180118398` via `FUN_180022cf0` (G:27020; vector splice with stride 0x48), then **sorts** it with `FUN_180023080` (G:27156, the MSVC introsort; insertion-sort leaf `FUN_180024770` G:28321).
   - **Record layout [CODE]**: `{std::string ext @+0x00, std::string sign @+0x20, u64 offset @+0x40}`, stride 0x48 (72 = 32+32+8 — **no room for a confidence field**).
   - **Match [CODE]** (G:24719-24763): for each record: compare address = `*(record+0x40) + base` (G:24727) where `base = *param_1` (G:24719 — the caller's buffer pointer); sign length = `*(record+0x30)` (G:24722); length < 0x11 (17) → single call `FUN_18001dc70(base+offset, sign, len)` (G:24729; FUN_18001dc70 at G:23151 = AVX2 vpcmpeqb 32-byte compare masked to the first `len` bytes); length ≥ 17 → unrolled AVX2/byte loop (G:24735-24763). **First match in sorted order wins** (return at G:24731); no match → returns the empty static record `&DAT_1801182a0` (G:24770).
   - **Sort order [CODE]** (`FUN_180024770`, G:28391-28397; retdec R:36061 `v20/v23/v22/v10`): primary key = sign **length, DESCENDING**; tie-break = the `+0x40` field (offset), **ascending**. Consequence: the longest matching sign wins; among equal lengths the smaller offset wins.
2. **`FUN_180020090`** (G:24778) — min/max lookup. Iterates the min/max map (`local_50[0]` = slot 0, G:24809 via `FUN_180021ba0`) then RB-searches by the extension string and returns a pointer to the 16-byte value `{min, max}` (`return puVar12 + 8`, G:24888; throws `_Xout_of_range("invalid map<K, T> key")` G:24893 if absent). The pair layout is `{min@+0, max@+8}` — derived from the loader's stack pair `local_358 = min` (G:24098), `local_350 = max` (G:24093-24096), inserted as a 16-byte value at G:24099-24100.
3. **`FUN_1800205b0`** (G:25020) — **the main scan-time matcher**, a method of `RawFormat_xjq::CommonRawAnalyser::CommonRawFileInfo` (0x128-byte object; factory `FUN_1800204a0` G:24972 zeroes exactly the `+0x110/+0x118/+0x120` fields this function uses, G:24981-24983; class name from the vftable install at G:24980). Candidate state [CODE]: `+0x08` start (set by the scan loop at G:9548), `+0x10` size, `+0x18` type-ID, `+0x110` matched header record `{ext, sign, offset}`, `+0x118` pointer to `{min,max}`, `+0x120` pointer to the per-extension TAIL record list.
   - One-time init (guarded by `*(this+0x110) == 0`, G:25063): (i) HEADER match via `FUN_18001fd30` with `{buffer, 0x32}` (G:25064-25066); the matched record is copied to `this+0x110` (G:25067-25091); (ii) min/max looked up by the record's ext string via `FUN_180020090` → copied to `this+0x118` (G:25099-25121); (iii) TAIL records looked up on `DAT_180118358` (slot 1) by `FUN_180021ba0` (count probe, G:25127-25154) + `FUN_180020f00` (a strict `map::at`, G:25477-25550, guarded by the count check `*plVar15 != plVar15[1]` G:25157) → `this+0x120` (G:25158-25159); 0 if the ext has no tail signs (G:25163).
   - Size determination (see §1.3/1.4 below).
4. **`FUN_180020330`** (G:24920) — the CommonRaw probe/report method (vtable-dispatched; no direct callers in either decompile). Reads `*(this+0x10)` (old size) and sets it from `*(param_2+0x1f8)`; if the old value was 0 it re-runs `FUN_18001fd30({param_2, 0x32})` (G:24938-24940) and on a hit with `record.sign_len != 0` (G:24941) sets type-ID **0xa8** at result+0x18 (G:24943), the label/extension via `FUN_180017550(result, 9, ext)` (G:24957), and increments the per-format statistic via `FUN_18000ed00(FUN_180001350()+0x60, wide(ext))` (G:24962). Returns 1 on hit, 0 otherwise.
5. **`FUN_180020df0`** (G:25426) — get-extension method (copies the ext string of the record at `+0x110`); `FUN_180020bd0` (G:25341) — a `"debug_raw"` trace filter (reads config name "debug_raw" at G:25383-25395; no-ops when absent).

### 1.3 (a) header sign window + (b) tail sign window — exact arithmetic

**(a) HEADER** [CODE]: compare at `candidate_buffer + record.offset`, offset = decimal field 0, measured **from the candidate start** (FUN_18001fd30 G:24727). The `{base, 0x32(50)}` pair is passed by both callers (G:25064, G:24938) but FUN_18001fd30 only dereferences field 0 (G:24719) — the 50 is not consumed inside it (see §1.7).

**(b) TAIL** [CODE] — `FUN_1800205b0` tail branch, G:25185-25315:
- Precondition: `this+0x120 != 0` (the ext HAS tail signs) and the first 8 bytes at the current buffer are not zero (G:25186).
- Window: `lVar19` = max sign length among this ext's tail records (G:25204-25224); **scan window = (param_4 + 1 < *(param_5+8)) ? (max_sign_len + unit) : unit** (G:25226-25230, retdec R:31963 `v84 = (cond ? 0 : v66) + a3` — Ghidra and retdec agree once retdec's `+v74` outside the ternary is read correctly).
- Cursor: `param_2` = the current scan-block data pointer; loop index `i` = 0..window-1 (byte granularity; compare at `param_2 + i` — retdec R:32135+ `v85++`, R:32157 `function_18001dc70(v85, v91, v54)`), inner loop over the tail records with the guard `record_len + i < window` (G:25257).
- **On match [CODE]** (G:25266-25267; retdec R:31910 `v48 = (a4 - *v47) * v1 - v46 + (v12 + 50)`):

```
SIZE = (current_end - candidate_start) * unit - record.offset + (i + 50)
```

  where `current_end - candidate_start` is in units (× `unit` = bytes), `i` = byte offset of the match inside the current block, `record.offset` = the JSON tail offset O, and 50 = the same 0x32 constant as above.

- **Reading**: the sign's FIRST byte lands exactly `(50 - O)` bytes before the computed end-of-file — i.e. the sign occupies **`[SIZE - (50-O), SIZE - (50-O) + L)`**. This is **neither** `[SIZE-O-L, SIZE-O)` **nor** `[SIZE-O, SIZE-O+L)`. Verified against shipped entries [CODE + data]:
  - `apk` tail `28,504b050600000000` (O=28, L=8): 50-28 = 22 → the sign must sit at EOF-22; a ZIP EOCD is exactly 22 bytes with an empty comment, and "PK\x05\x06\0\0\0\0" is its first 8 bytes. FIT.
  - `dotx` tail `28,504b0506000000` (O=28, L=7): same EOCD-22 anchor. FIT.
  - `uasset` tail `46,c1832a9e` (O=46, L=4): 50-46 = 4 → the last 4 bytes of the file = `C1 83 2A 9E` (the uasset package tag). FIT.
  - `lrprev` tail `46,ffd7ffd9` (O=46, L=4): the last 4 bytes (double JPEG EOI). FIT.
  - `hxt` tail `36,0d0a3c2f48656c70` (O=36, L=8): 50-36 = 14 → "\r\n</Help" at EOF-14, leaving exactly "TOC>\r\n" (6 bytes) to EOF. FIT.
  - `resw` tail `0,6520696e20757365722773204f6e654472` (O=0, L=16): 50-0 = 50 → the sign sits 50 bytes before EOF (NOT at EOF — the file has ~34 more bytes after it). Both candidate readings in the task put this 16-byte sign at EOF (O=0 → [SIZE-16, SIZE) or [SIZE, SIZE+16)); the code's anchor is EOF-50.

### 1.4 (c) the size gate — exact comparisons [CODE]

All min/max values are compared after `<< 10` — **the JSON min/max are KILOBYTES** (REF §1.2's "bytes" reading is wrong; e.g. `max: 51200` = 50 MiB):

- **Tail-match path** (G:25269-25272): `if (SIZE < (ulonglong)(**((longlong**)(this+0x118)) << 10)) SIZE = 0;` — i.e. `SIZE < min*1024` → SIZE = 0 (reject); store at `this+0x10`; return 1.
- **No-tail path** (G:25174-25184, entered when `this+0x120 == 0`): if the current block's trailing-zero count (`*(int*)(ctx+0x14)`, see below) > 8: `SIZE = (end - start + 1) * unit`; same `SIZE < min<<10 → 0` gate; return 1. Otherwise falls through to the common tail below.
- **Common tail** (G:25318-25334, also reached when tail signs exist but the current block starts with 8 zero bytes, G:25186-25202): `max = *(this->minmax + 8)`; `eff_max = (max == 0) ? 0x1f400000 : max << 10` (0x1f400000 = 512000 KiB = **500 MiB** default cap); `if ((end - start + 1) * unit < eff_max) return 2;` else `this->size = max << 10` then `if (max != 0) value = 0; this->size = value` (both decompilers show this — net effect: **size 0**) and `return 1`.
- **Return codes**: 1 = "handled" (candidate stays; recorded only when size != 0 — the recorder checks `plVar1[2]` (size) != 0 in `FUN_18000d670` G:10117-10119), 2 = not-final/reject (see G:25194, G:25238, G:25327). The exact intent of the `size = max<<10; if (max != 0) size = 0` sequence is odd in both decompilers — the code shape is as transcribed; **intent UNRESOLVED** (the port must replicate the transcribed behavior).
- ctx (param_5) layout from the scan loop [CODE] (G:9528-9532): `+0x00` end-limit value, `+0x08` device/scan limit, `+0x10` 4-or-0 flag (4 when the first u32 at the block is zero, G:9498-9501), `+0x14` int = count of trailing zero bytes at the end of the current sector (scanned backward from `block + sector_size - 4` over up to 7 dwords, G:9504-9510).

### 1.5 (d) the confidence field — parsed where, applied how

**UNRESOLVED as a mechanism — because it does not exist.** [CODE]:
- The sign splitter `FUN_18001e510` (G:23522) strips the JSON quotes (G:23589-23598), splits on the separator `DAT_18006b014` via `FUN_180021570` (G:23613-23614), requires ≥ 2 fields (G:23615), parses field 0 as a decimal offset through the digit table `DAT_18006ae70` (G:23633-23648), hex-decodes field 1 through `FUN_18001d930` (G:23675) — **field 2 (confidence) is never read**.
- The parsed record type is 0x48 bytes = string + string + u64 exactly (flat array G:24722-24727; tail list nodes G:25256-25260) — no storage for a confidence.
- No scan-time code path (`FUN_18001fd30`, `FUN_1800205b0`, `FUN_180020090`, `FUN_180020f00`) reads any float/double or ranks anything by confidence.
- Overlapping candidates are resolved by the **sort** (sign length DESC, offset ASC, §1.2) + first-match-wins.
- Consequence for the port: the third CSV field is data decoration; the docs' ranking claims (`rawsearch-carving--deep-dive.md` §3 "Header+tail+size-gate confidence combination ranks overlapping candidates", `config-data-reference.md` "Confidence values ... combined header+tail scoring") are **doc-level errata** with no code basis.

### 1.6 (e) header + tail conjunction [CODE]

- The HEADER match gates candidate creation: `FUN_180020330` only reports a candidate when the flat record's sign length != 0 (G:24941). So a header hit is always present.
- The TAIL block is required **only when the entry has one**: `this+0x120 == 0` (no tail signs in the JSON for that ext) → the header hit alone suffices, with the size from the span/min-gate paths (§1.4). `this+0x120 != 0` → the tail sign must be found in a subsequent block (the pending-candidate mechanism, §2.3) before a nonzero size is produced; until then the candidate stays pending, and it is rejected (return 2) only on the max-span conditions.

### 1.7 Open details (UNRESOLVED)

- **The `{base, 0x32}` 50 constant**: passed by both callers of FUN_18001fd30 (G:25064, G:24938) but not dereferenced inside it; it reappears as the `+50` in the tail SIZE formula (G:25267). Its origin (a 50-byte footer authoring window in whatever tool generated raw_signs.json) is not documented anywhere in the corpus — the numeric fact is pinned, the rationale is UNRESOLVED.
- **The exact vtable slot** of `FUN_1800205b0` is not recoverable from the C decompiles (vtable data is not dumped); its identification as the FileInfo "continue-scan" method rests on the exact 5-arg call shape at `FUN_18000d670` G:10114 `(this, buffer, *(u32*)(controller+0xf0), position, ctx)` and its exclusive use of the CommonRawFileInfo +0x110/+0x118/+0x120 fields. Marked INFERRED-from-shape.
- `DAT_18006b014` separator byte content is not in the C dump; the "," reading follows from the 3-field grammar (REF §9.3, unchanged).

---

## Q2. Dispatch order among the three identification layers — CODE-PINNED

`FUN_18000cf60` (G:9730) is the per-candidate dispatch, called from the scan loop `FUN_18000c820` (G:9385) at G:9533 with `(controller, buffer, CommonRawFileInfo, position, ctx)`. Structure [CODE]:

1. **Layer 1 — the u32 4CC map, consulted FIRST** (G:9842-9886): `uVar2 = *param_2` (the first 4 bytes of the candidate buffer, G:9843) → registry singleton (`FUN_180006a80`, G:4317, returns `&DAT_1801181a0`) → RB-search on the map at **singleton+0x10** comparing uint keys (G:9851 `*(uint*)(node+4)`). On a key hit the node's analyser is consulted — vtable+0x40 = "get paired/inner analyser" (G:9867); if the pair exists the INNER analyser's vtable+0x0 runs first (G:9877-9878), else the OUTER's vtable+0x10 (G:9869).
   - The map at singleton+0x10 is built by `FUN_180002a50` (G:1436 — the 4CC builder: first keys 0xe0ffd8ff/0xe1ffd8ff/0xdbffd8ff JPEG at G:1458/1488/1518, uint compares G:1464) via `FUN_180006b30` (G:4386, G:4405) — the FILTERED projection (built when the host calls the analyser-list export; the unfiltered twin sits at singleton+0x40, built at singleton init `FUN_180006730` G:4216-4248 with filter = NULL).
2. **Layer 2 — the u16 magic-key map, consulted SECOND** (G:9891-9892): `FUN_18000d3e0` (G:9932) reads `uVar2 = *param_2` as **ushort** (G:9958) → the map at **singleton+0x20** (G:9959; built by `FUN_180004320` G:2517 via `FUN_180006b30` G:4406) → two RB descents = lower_bound/upper_bound (G:9964-9978 and G:9982-9993, ushort compares G:9965/9984) → for EVERY analyser in the equal range: pair check vtable+0x40, inner-first analyse (vtable+0x0, 7 args, G:10020-10023) then the outer legacy (vtable+0x10, G:10026). On success the type-ID defaults to the analyser's numeric ID when the result's +0x18 is still 0 (G:10005-10008 `local_40 = *(int*)(param_3+0x18); if (0) local_40 = (int)plVar10[1];`) and the hit is recorded (G:10009-10016).
3. **Layer 3 — the full analyser LIST, consulted LAST** (G:9894-9921): walks the list at the singleton root (`*puVar4` from `FUN_180006a80`, G:9896-9897; the list built by `FUN_180004fb0` G:2919, which appends `RawFormat_xjq::CommonRawAnalyser` (type-ID 0xa8, G:3036) as THE raw_signs.json analyser) — same pair-check + analyse pattern; a hit is recorded only when the result's size `*(param_3+0x10) != 0` (G:9905/9915).
4. **Config gate**: `config/config.ini` `[User] only_common` (section = `DAT_180066bcc` = "User", confirmed via retdec R:13659 `"User"`) read once into `DAT_180118204` (G:9766-9841). When only_common != 0, layers 1 and 2 are SKIPPED and only the list walk runs (G:9842 `if (DAT_180118204 == 0) { layer1; layer2; }`).

**Conclusion [CODE]: the order is u32-4CC map → u16 map → analyser list (raw_signs.json/CommonRaw).** This REVERSES the [INFERRED] order in `raw-dual-registry--u16-magic-keys.md` §1 ("tries the u16 magic-key first ... then falls through to the 4CC table and signature DB") — that sentence must be treated as an erratum. Supporting chain: exports `EUCreateRAWSearcher*` (G:72130/72157) → controller ctor `FUN_18000bba0` (G:8859) → scan loop `FUN_18000c820` (G:9385, vtable-dispatched) → dispatch `FUN_18000cf60` (G:9533) → pending-candidate continuation `FUN_18000d670` (G:10068, called at G:9537).

### 2.3 The pending-candidate model [CODE]

`FUN_18000d670` (G:10068) walks the controller's pending list (at controller+0xf8, G:10085) at every scan step and calls each pending FileInfo's vtable+0x20 method with the CURRENT block buffer (G:10114 `(this, buffer, *(u32*)(controller+0xf0), position, ctx)` — the `FUN_1800205b0` override). On return 1 with size != 0 the hit is recorded (`FUN_18000d920`, G:10123, G:9906/9916) and the candidate removed; the recorder `FUN_18000d920` (G:10158) takes the type-ID from the result's +0x18, defaulting to the analyser's ID at +8 (G:10167-10170), and inserts into the results collection keyed by position (via `FUN_18000e980`/`FUN_18000e9d0` on sink+0x10038, G:10174-10175).

---

## Q3. The COMPLETE u16 magic-key table (first two bytes, little-endian)

Reproduced from the CODE — every registration block in `FUN_180004320` (G:2517-2913; each block = [construct analyser] → [`local_60[0] = key`] → `FUN_18000ac20` find-or-create (G:7916) + `FUN_18000ac70` append (G:7933)). Keys as registered (the u16 value = LE read of the on-disk first two bytes). **32 distinct keys, 34 registrations** [CODE]:

| Key (u16) | Bytes on disk | Analyser chain [CODE] | Numeric ID | Doc claim (raw-dual-registry §2) vs code |
|---|---|---|---|---|
| 0x0000 | 00 00 | BruteForce::MovAnalyzer (G:2880-2889 region; construct at G:2735-2741, key at G:2746) | 0x2A | doc: "default/fallback chain head" [INFERRED-partial] — code: the QuickTime MOV analyser under a zero-led magic |
| 0x0100 | 00 01 | RawSpeed::CMDBAnalyser + FileMDBAnalyser pair (G:2810-2831) | 0x27 | doc: "structure-code entry" [INFERRED-partial] — code: the MS-Access pair ("Standard Jet DB" starts 00 01) |
| 0x2125 | 25 21 "%!" | 1) BruteForce::PdfAnalyzer (factory FUN_180035e00, G:2529-2537) 2) BruteForce::CEPSAnalyser (G:2548-2557) | — / 0x1B | doc: "PostScript/EPS magic" — code: a PDF-then-EPS chain under "%!"; real PDFs ("%P" = 0x5025) ride the 4CC table |
| 0x213C | 3C 21 "<!" | RawSpeed::HTMLAnalyser (FUN_180012180, G:2862-2870) | — | doc: "HTML DOCTYPE/XML family" ✓ |
| 0x3939 | 39 39 "99" | BruteForce::CDXFAnalyser (G:2754-2762) | 0x19 | **NOT in the doc's table at all** |
| 0x4449 | 49 44 "ID" | BruteForce::MP3Analyzer (FUN_1800304f0, G:2560-2567) | — | doc: "AIFF/IANA-family ID-led" [INFERRED-partial] — code: the MP3 analyser |
| 0x483C | 3C 48 "<H" | RawSpeed::HTMLAnalyser (G:2853-2861) | — | doc ✓ |
| 0x4C46 | 46 4C "FL" | Brance::FLVAnalyser + FileFLVAnalyser pair (G:2830-2842) | 0x5A | doc ✓ (FLV) |
| 0x4D42 | 42 4D "BM" | FileBMPAnalyser (G:2889-2900) | 0x0B | doc ✓ (BMP) |
| 0x4D4D | 4D 4D "MM" | RawSpeed::New3DSAnalyser (FUN_1800126c0, G:2880-2888) | — | **doc WRONG**: "TIFF big-endian" — code: New3DSAnalyser (TIFF "MM\0\*" rides the 4CC key 0x2a004d4d in layer 1) |
| 0x534D | 4D 53 "MS" | FileMNYAnalyser (G:2901-2912) | 0x28 | doc ✓ (MS Money) |
| 0x683C | 3C 68 "<h" | RawSpeed::HTMLAnalyser (G:2844-2852) | — | doc ✓ |
| 0x8B1F | 1F 8B | RawSpeed::GZAnalyzer + FileGZAnalyser pair (G:2777-2796) | 0x1F | doc ✓ (gzip) |
| 0xFFE2 | E2 FF | BruteForce::MP3Analyzer (G:2663-2671) | — | MPEG Layer I/II sync |
| 0xFFE3 | E3 FF | BruteForce::MP3Analyzer (G:2672-2680) | — | 〃 |
| 0xFFE4 | E4 FF | BruteForce::MP3Analyzer (G:2681-2689) | — | 〃 |
| 0xFFE5 | E5 FF | BruteForce::MP3Analyzer (G:2690-2698) | — | 〃 |
| 0xFFE6 | E6 FF | BruteForce::MP3Analyzer (G:2699-2707) | — | 〃 |
| 0xFFE7 | E7 FF | BruteForce::MP3Analyzer (G:2708-2716) | — | 〃 (the doc's "0xFFE2-0xFFE7 (6 codes)" ✓ exactly) |
| 0xFFF1 | F1 FF | BruteForce::CADTSAnalyser (G:2750-2758) | 0x2D | doc ✓ (AAC ADTS) |
| 0xFFF2 | F2 FF | BruteForce::MP3Analyzer (G:2568-2576) | — | MPEG audio sync |
| 0xFFF3 | F3 FF | BruteForce::MP3Analyzer (G:2577-2585) | — | 〃 |
| 0xFFF4 | F4 FF | BruteForce::MP3Analyzer (G:2586-2594) | — | 〃 |
| 0xFFF5 | F5 FF | BruteForce::MP3Analyzer (G:2595-2603) | — | 〃 |
| 0xFFF6 | F6 FF | BruteForce::MP3Analyzer (G:2604-2612) | — | 〃 |
| 0xFFF7 | F7 FF | BruteForce::MP3Analyzer (G:2613-2621) | — | 〃 — **the range ENDS at FFF7** |
| 0xFFFA | FA FF | BruteForce::MP3Analyzer (G:2622-2630) | — | 〃 |
| 0xFFFB | FB FF | BruteForce::MP3Analyzer (G:2631-2639) | — | 〃 |
| 0xFFFC | FC FF | BruteForce::MP3Analyzer (G:2640-2648) | — | 〃 |
| 0xFFFD | FD FF | BruteForce::MP3Analyzer (G:2649-2657) | — | 〃 |
| 0xFFFE | FE FF | 1) BruteForce::MP3Analyzer (G:2658-2666) 2) RawSpeed::HTMLAnalyser (G:2871-2879) | — | two-member chain (UTF-16BE BOM led HTML/XML) |
| 0xFFFF | FF FF | BruteForce::MP3Analyzer (G:2667-2675) | — | 〃 |
| 0xF9FF (63999) | FF F9 | BruteForce::CADTSAnalyser (G:2759-2767) | 0x2D | doc ✓ (MPEG-2 audio extension sync) |

**Corrections to the doc's table** [CODE]: the doc's "0xFFF2..0xFFFF (12 MPEG audio syncs)" is wrong — 0xFFF8 and 0xFFF9 are NOT registered; the F-block above 0xFFF1 is FFF2-FFF7 + FFFA-FFFD + FFFE(×2) + FFFF. The doc's "39 entries" is not reproducible; the code has 32 keys / 34 registrations. Keys the doc itself marked [INFERRED-partial]: 0x4449 ("ID"), 0x0100, 0x0000 — the code attributions are now given above. Class names for FUN_180012180 (RawSpeed::HTMLAnalyser), FUN_1800126c0 (RawSpeed::New3DSAnalyser), FUN_1800304f0 (BruteForce::MP3Analyzer), FUN_180035e00 (BruteForce::PdfAnalyzer) verified from their vftable installs.

---

## Q4. The 8 grammar validators — exact per-format details

### 4.1 ZIP — `FUN_1800176b0` probe (G:18294), `FUN_1800176e0` walk (G:18307), `FUN_180045690` dispatcher (G:52720), `FUN_180045750` LFH (G:52758), `FUN_180046120` CD (G:53155), `FUN_180017c40` name-sniff (G:18540)

- **Probe `FUN_1800176b0`** [CODE]: `if ((0x13 < *(ushort*)(buf+8)) && (*(ushort*)(buf+8) != 0x62)) return 0;` — version_needed (u16 @+8) must be ≤ 0x13 (19) or == 0x62 (98). On accept: type-ID **0x48** at result+0x18 (G:18300), return 1. *(The doc's "version_needed ≤ 10" belongs to the walk's LFH anchor, below.)*
- **Walk anchors** (G:18383-18392, repeated at G:18424-18431): u32@0 ∈ {0x02014b50 PK\x01\x02 (CD, preferred), 0x04034b50 PK\x03\x04 (LFH), 0x06054b50 PK\x05\x06 (EOCD)}; for the LFH additionally: `if ((10 < *(ushort*)(buf+8)) || (0x102 < (ushort)(*(short*)(buf+0x1a) - 1U))) reject` — i.e. **LFH anchor requires version_needed(u16@+8) ≤ 10 AND (x-1) ≤ 0x102 where x = the u16 field at +0x1a (the file-name length) ⇒ x ∈ [1, 0x103]**. Anything else rejects (structure cleared, G:18390).
- **Per-entry parse** [CODE]:
  - CD entry (`FUN_180046120`, G:53164-53165): next = `comment_len(u16@+0x20) + extra_len(u16@+0x1e) + name_len(u16@+0x1c) + 0x2e` (46 = CD header size); the name at +0x2e; reject if `(name_len - 1) > 0x103` (G:53167); name-driven type refinement: "word/_rels/document.xml.rels" → **0x49**, "xl/_rels/workbook.xml.rels" → **0x4A**, "ppt/_rels/presentation.xml.rels" → **0x4B** (G:53176-53191), names ≥ 5 starting "word" (0x64726f77) → 0x49 (G:53188-53191).
  - LFH (`FUN_180045750`, G:52816-52822): next = `comp_size(u32@+0x12, with 0xFFFFFFFF → 0) + extra_len(u16@+0x1c) + name_len(u16@+0x1a) + 0x1e` (30 = LFH size); flags u16@+6 exported (G:52821); reject if `(name_len-1) > 0x103` (G:52822); the name at +0x1e; "mimetype" → ODF sniff of the following bytes: `application/vnd.oasis.opendocument.presentation` (47 cmp) → **0x93**, `.spreadsheet` (46) → **0x94**, `.text` (39) → **0x95** (G:52843-52858); "meta.xml"/"docProps/core.xml" set an OOXML flag (G:52860-52885); "word/_rels/document.xml.rels"/"word/theme/theme1.xml" → 0x49; "xl/drawings/drawing1.xml" → 0x4A (G:52886-52904).
  - EOCD (`FUN_180045690`, G:52746): next = `*(u16@+0x14) + 0x16` (22 + comment_len).
  - **Carve size = sum of parsed entries** ✓ (the walk accumulates the returned offsets into `local_f4`, G:18450).
- **End handling** [CODE] (G:18454-18504): type = the accumulated type-ID (starts 0x48); `if (*(char*)(this+0x19) != 0 && *(char*)(this+0x18) == 0) type = 0xd` — i.e. **status 0xd = the first LFH name is "content/riffData.cdr" (Corel) and NOT one of the OOXML-ish names** (the flags are set by `FUN_180017c40` G:18555-18581: OOXML-ish = "[Content_Types].xml"/"docProps/app.xml"/"word/theme/theme1.xml"/"_rels/.rels"/"docProps"/"word/"/"xl/worksheets/"/"xl/drawings"/"xl/workbook"/"ppt/"/strstr("doc"); CDR = "content/riffData.cdr"). *(The doc's "0xd = indexless zip" is an interpretation; the code condition is the CDR/OOXML-flag pair.)*
- **Trailing-sector extension** [CODE] (G:18458-18501): align the end DOWN to the sector boundary (`end - end % sector_size`, G:18458); then, starting only if the u32 at `sector-4` of the aligned block is non-zero and the aligned position ≤ the limit (G:18490-18491): advance sector-by-sector while `uVar15 < 0x500001` (5,242,881 bytes ≈ 5 MB cap); **break when the read fails, OR the 4 dwords at `[sector-0x10, sector)` are ALL zero, OR past the limit** (G:18497-18500). *(The doc's "stop when a sector's last 16 bytes are non-zero" is inverted: the loop CONTINUES over non-zero-tailed sectors and stops on the all-zero one.)*
- **Status contract**: result+0x18 = the type-ID (0x48 generic / 0x49/0x4A/0x4B OOXML / 0x93-0x95 ODF / 0xd Corel), result+0x10 = the end/size (G:18462-18463, G:18503-18504).

### 4.2 PST — `FUN_180041eb0` (G:50000) — doc VERIFIED exactly [CODE]

```
uVar1 = 0x100000;                                   // 1 MiB floor
if (*(char*)(buf+0x0A) == 0x0E) { size = *(u32*)(buf+0xA8); }   // ANSI PST
else if (*(char*)(buf+0x0A) == 0x17) { uVar1 = *(u32*)(buf+0xB8); }  // Unicode PST
size -> result+0x10; type-ID 0x38 -> result+0x18; return 1 (always accept)
```
(G:50005-50016.) All other values of the byte at +0x0A → accept with the 0x100000 floor. Widths: u32 at +0xA8 / +0xB8 ✓; the format byte is at +0x0A ✓.

### 4.3 RAR4 — `FUN_180012bb0` validator (G:14717), `FUN_180012d00` walk (G:14780) [CODE]

- Validator: `if (*(short*)(buf+4) == 0x71A && *(char*)(buf+6) == 0) → type-ID 0x3A` (G:14730-14731). The `*(u32*)buf == 0x21726152` check is NOT inside the validator — the locals `local_18 = 0x21726152; local_14 = 0x71a; local_11 = 0` (G:14727-14729) mirror the signature but the first-4-bytes match happens via the 4CC registry key 0x21726152 in dispatch layer 1 (REF §3.2). The doc's "u32 at 0 == 0x21726152 AND..." conflates the two layers.
- `RARRawFileInfo` ctor `FUN_180012c20` (G:14743): 0x128-byte alloc; fields (byte offsets — the REF's `[+0x1B]` etc. are Ghidra qword indices, here converted): `u64@+0xD8 = 7`, `u64@+0xE0 = 0`, `u64@+0x110 = 7`, `u64@+0x118 = 0x40000000`, `u16@+0x120 = 0x101`, `u32@+0x18 = 0x3A` (G:14752-14757).
- Walk `FUN_180012d00` (G:14780): `char local_148[272]` filename buffer (G:14797; memset 0x104=260 bytes at G:14807) — the 272-byte buffer ✓; span arithmetic `(pos - *(this+8)) * unit` (G:14802) — same units model as FUN_1800205b0; entry-type switch on `*(byte*)(x+9) - 0x72` for RAR block types 0x73-0x7B (G:14838-14860).

### 4.4 MKV/WebM EBML — `FUN_180016c70` (G:17759) [CODE]

- **Vint decode** (G:17798-17814): `uVar5 = 0x80; iVar10 = 1; while ((*(byte*)(buf+4) & uVar5) == 0) { iVar10++; uVar5 >>= 1; if (8 < iVar10) reject; }` — leading-zero-bit count from mask 0x80 downward, **max 8 bytes**; then `uVar5 = *(byte*)(buf+4) & (uVar5 - 1)` (marker-bit strip) and `for lVar9 in 1..iVar10-1: uVar5 = uVar5 << 8 | *(byte*)(buf+4+lVar9)` (payload shift) ✓ as documented.
- **Element bounds** (G:17815-17816): `uVar16 = iVar10 + uVar5 + 4;` (= size-vint length + size value + 4 ID bytes) `if (0x200 < uVar16) reject` — exact operands: **4 + size_len + size_value ≤ 0x200 (512)**.
- **DocType discrimination** [CODE]: `local_58 = 0x6d626577` = ASCII "webm" (G:17796); the "webm" u32 is searched at EVERY byte offset of the first element's payload: `for (uVar11 = iVar10+4; uVar11 <= iVar10+uVar5; uVar11++) if (*(int*)(buf+uVar11) == 0x6d626577) found` (G:17844-17849). `local_50 = 0x67805318` (G:17794) is **the little-endian u32 read of the Matroska Segment element ID 0x18538067 (bytes 18 53 80 67)**: the u32 at `buf + uVar16` (immediately after the EBML header element) must equal it, else reject (G:17852-17853).
- **Outcome** (G:17854-17897): "webm" found → type-ID **0x8A**, label **L"WEBM"** (G:17855-17874), statistic via `FUN_18000ed00(stats+0x60, L"WEBM")` (G:17878); else type-ID **0x60** (G:17884). Size: big-endian reassembly of the u32 at `Segment+4` (G:17888-17892) + 0xC + uVar16, minus 5 for the WebM case (G:17892-17896) → result+0x10.

### 4.5 HEIC/HEIF — validator at ~G:21278 [CODE]

- The brand is read **big-endian**: `for pbVar4 in ?..buf+0xC: uVar7 = uVar7<<8 | *pbVar4` (G:21240-21246); the box type `uVar9 == 0x66747970` ("ftyp") gates (G:21247).
- Brand `0x6d696631` ("mif1") → type-ID **0x7D**, label **L"HEIF"** (G:21248-21273, `FUN_18000f8f0(..., L"HEIF")` at G:21267). Brand `0x68656963` ("heic") → type-ID **0x7C**, label **L"HEIC"** (G:21274-21282, `FUN_18000f4b0(..., L"HEIC")` at G:21279). Both increment the statistic (`FUN_18000ed00`, G:21272/21281). Returns 1.
- Box layout in code terms: the ftyp check reads a size/type at 0/+4 and the major brand from +8..+0xC (big-endian) — consistent with "size u32@0, 'ftyp'@+4, major brand@+8" ✓.
- `HEICRawFileInfo` ctor `FUN_18001b8f0` (G:21309): 0x128 alloc; `byte@+0x110 = 0`, `u64@+0x118 = 0` (G:21314-21315 `puVar1[0x23] = 0; *(undefined1*)(puVar1+0x22) = 0`), `u32@+0x120 = 0`, `byte@+0x124 = 0`, `u32@+0x18 = 0x7C` (G:21316-21318).

### 4.6 PDF — BruteForce::PdfAnalyzer analyse, anchor at G:41230-41233 [CODE]

```
if ((*param_2 == 0x46445025) && ((char)param_2[1] == '-'))   // u32@0 == "%PDF" AND byte@+4 == '-'
    *(u32*)(result+0x18) = 0x32;                             // type-ID 0x32
else if (strncmp(buf, "%!PS-Ado", 8) == 0
         && strstr(buf2, " EPSF-") == NULL
         && strstr(buf2, "Adobe Illustrato") != NULL)
    *(u32*)(result+0x18) = 5;                                 // Adobe Illustrator
```
(G:41226-41237; the `%!PS-Ado` / ` EPSF-` / `Adobe Illustrato` literals at G:41220-41234.) **The accept window is exactly "%PDF-" — a single byte at +4 == 0x2D; there is no version-digit parse at this site.** The doc's "%PDF-x.y version parse" describes a deeper walk not present in this function — **UNRESOLVED** whether a digit check exists elsewhere (the corpus docs do not cite one; the only code evidence is the `-` byte).

### 4.7 JPEG — marker walk at G:39653 region (inside the JPEG analyser walk) [CODE]

- Walk state: the cursor `pbVar25` starts inside the block; per step: `if (*pbVar25 != 0xff) break;` (G:39653); marker = `pbVar25[1]`; reject the marker if `(byte)(marker + 0x40) > 0x3e` (G:39655 — accepts markers 0x00-0xFE, rejects 0xFF).
- **SOF check** (G:39656-39666): `if ((marker == 0xc0) && (pbVar25[4] == 8) && (*(longlong*)(this+0x118) == 0))` — marker byte == 0xC0 AND **the precision byte at +4 == 8** AND not yet seen → then `height = u16BE@+5..6`, `width = u16BE@+7..8`; if height > 400: `pixels = height * width` stored at this+0x118, and `this+0xd8 += (pixels + ((pixels>>31)&7)) >> 3` (byte estimate), `this+0x154 = 0` (G:39657-39663).
- Segment length = `u16BE@(cursor+2..3)` (G:39668-39669, skipped only for marker 0xD8 SOI per `(char)uVar15 != -0x28` at G:39667); the Exif branch: marker == 0xE1 AND `*(u32*)(cursor+4) == 0x66697845` ("Exif") → `FUN_180034560` sub-parse (G:39670-39674); advance = `length + 2` (G:39675-39676); loop ends on non-FF/invalid marker or past the block end; on break the walk offset at this+0x130 is reset to 0 (G:39678).

### 4.8 WPG — re-validation `FUN_180014030` (G:15666) + FileInfo ctor `FUN_180014090` (G:15692) [CODE]

- `FUN_180014030`: `if (*param_2 == 0x677077) → *(u32*)(param_3+0x18) = 0x45;` (G:15676-15679) — the magic u32 at 0 is re-validated, and **0x45 is the WPG TYPE-ID written to result+0x18** (the same slot as every other validator), *not a size* — the census doc's "→ size 0x45" is a misreading of the destination field.
- `WPGRawFileInfo` ctor `FUN_180014090` (G:15692-15707): 0x120-byte alloc; `u64@+0xE0 = 0`, `u64@+0xD8 = 0xE`, `u64@+0x110 = 0x14`, `u64@+0x118 = 100000000`, `u32@+0x18 = 0x45` (G:15697-15702). The 0x677077 constant also appears in the registry builder at G:2189 (the 4CC registration of RawSpeed::WpgAnalyser, G:2183).

---

## Q5. How results surface in scan output

- **Per-format type-IDs** (all written to `result+0x18` — the CRawFileInfo type-ID slot) [CODE]: 0xa8 generic raw_signs match (G:24943); 0x48 ZIP / 0x49 DOCX / 0x4A XLSX / 0x4B PPTX (G:18367, G:53180-53191, G:52891-52903); 0x93/0x94/0x95 ODP/ODS/ODT (G:52845-52855); 0xd Corel-CDR-in-ZIP (G:18456); 0x38 PST (G:50008); 0x3A RAR4 (G:14731, G:14757); 0x60 MKV / 0x8A WebM (G:17884/17855); 0x7D HEIF / 0x7C HEIC (G:21249/21277); 0x32 PDF / 5 AI (G:41231/41236); 0x45 WPG (G:15678); 0x3E SWF (G:3069, the list-builder's first entry FileSWFAnalyser); 0x0B BMP / 0x1B EPS / 0x19 DXF / 0x1F GZ / 0x27 MDB / 0x28 MNY / 0x2A MOV / 0x2D ADTS / 0x5A FLV (Q3 table). When the result's +0x18 is still 0 at record time, it defaults to the analyser's numeric ID at analyser+8 (`FUN_18000d3e0` G:10005-10008; `FUN_18000d920` G:10167-10170).
- **Labels**: L"WEBM" (G:17866/17874), L"HEIF" (G:21267), L"HEIC" (G:21279) — built via `FUN_18000f8f0` (wide string assign) / `FUN_18000f4b0`; the generic raw_signs path sets the label from the matched record's extension string via `FUN_180017550(result, 9, ext)` (G:24957).
- **GetRawUserInfoMap / carve statistics**: the export returns `FUN_180001350()+0x90` (REF §3.1, G:72209-72219); every detection path additionally calls `FUN_18000ed00(FUN_180001350()+0x60, wide_key)` — an insert-or-increment into a per-scan statistics map — with the wide LABEL (L"WEBM" G:17878, L"HEIF" G:21272) or the widened matched EXTENSION (G:24962, via `FUN_18001dad0`). So the counted keys are the format labels and the raw_signs extension names. The map is cleared at searcher init (`FUN_18000beb0` G:9044-9051) and read one-way post-scan by DRWUI (REF §7.2).
- **The results collection**: hits are recorded via `FUN_18000d920` (G:10158) / directly in `FUN_18000d3e0` (G:10009-10016), keyed by position, into the sink's collection at sink+0x10038 (`FUN_18000e980`/`FUN_18000e9d0`).

---

## 6. What is now PINNED vs UNRESOLVED (for the port's PARITY-DELTAS)

**PINNED (all [CODE], citations above):**
1. The three-map singleton (min/max, TAIL, HEADER) and the exact global slots (DAT_180118380/358/328).
2. The flat HEADER record model `{ext, sign, offset}` (0x48 stride), its sort (sign-length DESC, offset ASC), first-match-wins, compare at `base + offset`.
3. The tail matcher: window = `max_sign_len + unit` (when end+1 < limit), byte-granular scan of the current block, `SIZE = span_bytes - O + i + 50` → sign at `[SIZE-(50-O), SIZE-(50-O)+L)`.
4. min/max are KB (`<<10` at every gate); the min gate (SIZE < min<<10 → 0), the max gate (`< max<<10` else 500 MiB default → return 2), return codes 1/2, record-only-when-size-nonzero.
5. Confidence: parsed nowhere, stored nowhere, applied nowhere — decorative third CSV field.
6. Dispatch order: 4CC map → u16 map → analyser list; the `[User] only_common` config bypass; the pending-candidate continuation call shape.
7. The complete u16 table (32 keys, code-verified attributions incl. 4 doc corrections).
8. All 8 validators with exact offsets/widths/operators (ZIP, PST, RAR4, MKV, HEIC, PDF, JPEG, WPG) and their type-IDs/labels.

**UNRESOLVED (corpus/decompile does not document — record in PARITY-DELTAS):**
1. The intent of the `size = max<<10; if (max != 0) size = 0;` sequence (G:25196-25201 and parallels) — code shape transcribed, rationale not documented.
2. The origin/semantics of the constant 50 (0x32) in `{base, 50}` and `SIZE + (i + 50)` — numeric fact pinned, rationale silent.
3. The exact vtable slot numbers of FUN_1800205b0 / FUN_180020330 / FUN_180020df0 (vtable data not in the C dump; identification by call shape and field usage).
4. A PDF version-DIGIT parse (beyond the `%PDF-` + byte@+4 == '-' anchor) — not found at the cited site or in the docs' citations.
5. `DAT_18006b014` (",") and `DAT_18006ae70` (digit table) byte contents (not in the C dump; grammar-inferred, REF §9.3).
6. Which singleton slots (+0x10/+0x20 filtered vs +0x40/+0x50 unfiltered maps) are populated in a production run when the host never calls the analyser-list export (`FUN_180006b20`) — the dispatch reads +0x10/+0x20/+0x00, which `FUN_180006b30` builds on demand; the corpus does not document the host's export-call order. (If the filtered projections are never built, layers 1-2 are empty and only the list walk would run — the production behavior depends on the host, outside this DLL.)
