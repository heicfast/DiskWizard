> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/PORT-MATRIX-2.md`.
> Clean-room port extension queue — consumed by the port sessions; see PORT-MATRIX.md (this directory).
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# PORT-MATRIX extension 2 — the second post-T20 port session

> Session "Increase the port surface" (continuation of the Task-13/17 clean-room
> line; the T20 close-out closed P0/P1/P2 of the original matrix). This document
> extends the matrix with the untouched corpus surfaces the prior sessions
> deferred or never scheduled. Baselines: product 7228d75 (SMART line head),
> corpus DiskWizard_research @ 0a2f26a.
>
> Nothing in product code changes before this document is pushed. Every row is a
> clean-room re-implementation from understanding (ADR 0003); every behavior row
> cites the corpus artifact. New extraction sheets this session:
> REF-USN-JOURNAL.md (322 lines), REF-FAT.md (547), REF-EXFAT.md (94),
> REF-NTFS-MISC.md (228) — all code-pinned, all written this session.

## 8. P0/P1-class NTFS ports (quick-scan-reachable)

| # | Module | Reference behavior (cited) | Decision |
|---|---|---|---|
| 8.1 | **USN journal chain** | $Extend via $INDEX_ROOT name lookup (FUN_180018a80 @ :19568-19663, L"$Extend" @ :19641); $UsnJrnl via $Extend's 0x90 index (FUN_180018d80 @ :19668-19798, L"$UsnJrnl" @ :19761); the $J named $DATA (name len < 3, bytes 0x24 0x4A @ :19878-19880); $J read 10 MiB chunks, sparse runs skipped (:19944); framing u32 len @ +0, >0x200 stops chunk, ==0 skips 4 bytes (:20022-20030); USN_RECORD_V2: file ref u64 @+0x08, parent u64 @+0x10, ts u64 @+0x20, reason u32 @+0x28, attrs u32 @+0x34, name len u16 @+0x38, UTF-16 name @+0x3C; keep iff mode-flag OR reason&0x200 (@ :20098); backfill = name+timestamp-floor match correcting the MFT-ref slot (FUN_1800198a0 @ :20132-20185) (REF-USN-JOURNAL §1-6) | **PORT** as `ntfs/usn.rs` — locate chain ($Extend→$UsnJrnl→$J), stream walk with the reference framing rules, V2 record parse, delete-reason filter, name+ts backfill map for the scan's lost records |
| 8.2 | **General $ATTRIBUTE_LIST following** | entries {type@+0, len@+4, ref@+0x10 low-48} resolved through extension records; documented for the $MFT bootstrap (FUN_18001a540 @ :20769-20870) and for per-file $DATA (REF-NTFS §9: 0x20 detector FUN_1800419e0; the walk reads each referenced extension record and merges its attributes) | **PORT** as `ntfs/attribute_list.rs` — follow entries to extension records for $DATA runs, depth ≤4 + visited-set (the product's own ROADMAP item 2 scope; the corpus documents the mechanism, the product chose the bounds) |
| 8.3 | **Recycle-flow $I record parser** | corpus documents the pairing model only — $I/$R twins matched by index, the dedicated CRecycleBinRecoveryController flow (fat-exfat-engine-internals.md:39, DRWUI-exe--main-ui-architecture.md:101); the Vista+ $I binary layout is UNRESOLVED in the corpus (REF-NTFS-MISC §E) | **PORT** the $I layout as externally-specified (the standard Windows format: version u32@0x00, size u64@0x08, FILETIME u64@0x10, path-len u32@0x18, UTF-16 path @0x1C) with the corpus-documented pairing; layout provenance recorded in PARITY-DELTAS |
| 8.4 | **Corrupted-record family ('FILE0')** | recovered span ≥0x71 and <0x400, "FILE0" magic (0x454C4946+'0') at rec+0x58 or +0x60, payload fixed up and parsed, salvaged spans appended (FUN_18002a780 @ :34079-34248); BAAD byte test UNRESOLVED in the decompile (REF-NTFS-MISC §A) | **PORT** the 'FILE0' salvage classifier (fragment-classification surface for the corrupt-record class); BAAD stays UNRESOLVED |
| 8.5 | **Hex-datarun wire serializer** | nibble-encode walk (high nibble = offset-field width, low = length-field width, +1 header), NUL terminator; wire form hasRun:u32 + len:u32 + hex-text + u16 flags; DRWUI re-materializes with the identical walk (FUN_180003440 @ :2338-2394; FUN_1405f5150 @ DU:992809) (REF-NTFS-MISC §B) | **PORT** the runlist↔hex-text codec as the documented engine↔session wire form; the per-run text grammar (separators/sign) is UNRESOLVED beyond the nibble walk — the port encodes the standard NTFS datarun byte form as hex pairs |
| 8.6 | **RawConfig gates + carve-statistics map** | 34 shipped [Filter] toggles (32 on, STL/VPJ off); loader GetPrivateProfileSectionA("Filter") — enabled only when value is exactly '1', absent = off (RD :13121-13216); statistics map keyed by extension, incremented per validated carve (FUN_18000ed00 @ :11376-11525), cleared at searcher init (:9044-9051) (REF-NTFS-MISC §C/D) | **PORT** the gate table (shipped 34 rows) + the stats map as the signature layer's carve telemetry surface |
| 8.7 | **$ATTRIBUTE_LIST $MFT chain, $LogFile RSTR anchoring** | deep scan per REF-NTFS §7c/§11 — the raw-sector MFT walker | **DEFER (P3)** — unchanged ROADMAP item 1; the USN port above (8.1) is the first half of the §7 chain |

## 9. P1-class — the other filesystem engines (corpus-documented, product-absent)

> These are NEW engines behind the same Device trait the partition layer already
> exposes; NTFS-first discipline means they land as peer modules (`fat/`, `exfat/`)
> with their own boot/dentry/chain parsers and scan walks, not wired into any UI
> surface yet. Each is a coherent unit: parser + walk + tests + citations.

| # | Module | Reference behavior (cited) | Decision |
|---|---|---|---|
| 9.1 | **FAT DBR + type discrimination** | OEM probes _strnicmp +0x36 "FAT16   " / +0x52 "FAT32   " (D:38048/D:38062); BPB fields +0x0B/+0x0D(mask 0x800000008000808b)/+0x0E/+0x10∈{1,2}/+0x11/+0x13→+0x20/+0x16/+0x24/+0x2C; 0x55AA @ +0x1FE; half-open cluster windows [0xFF5,0xFFF4)/[0xFFF4,0xFFFFFF4) (D:6690-6755); flavor enum 0/1/2, unknown=0xE (REF-FAT §1-2) | **PORT** as `fat/boot.rs` |
| 9.2 | **FAT table + chain readers** | whole-table load, one device read; CFAT12Table (cluster*3>>1 packing), CFAT16Table, CFAT32Table; EOC 0x0FFFFFF8 family + 0x0FFFFFF0 + 0x07FFFFF8; bad 0xFFF7/0xFFFFFF7; red-black-tree visited-set cycle guard; runs batched while next==cluster+1 (REF-FAT §3) | **PORT** as `fat/table.rs` + `fat/chain.rs` |
| 9.3 | **FAT directory-entry + LFN** | 32-byte entry: name 8.3, attr +0x0B, cluster hi/lo +0x14/+0x1A, size +0x1C; LFN attr 0x0F slots, 0x40 last-entry flag, ~N alias validation; deleted 0xE5 kept (six sites D:11742/14634/14825/29978/30178/32155); the 64 KB <0x10000 clusters chain guard (REF-FAT §5-6) | **PORT** as `fat/dentry.rs` with the deleted-keeper + guard rules |
| 9.4 | **exFAT DBR + dentry state machine** | 0xAA55 @ +0x1FE + "EXFAT " OEM u64 @ +0x03, zero-fill +0x0B..+0x53; sector shift +0x6C ∈9-12, cluster shift +0x6D, FAT count +0x6E ∈{1,2}; dentry triple {0x85 File → 0xC0 Stream → 0xC1 Name}, InUse-bit pairing, deleted (0x05/0x40/0x41) pairs reconstructed; NoFatChain = stream bit 1 → contiguous run from first cluster + ceil(len/cluster); EOC 0xFFFFFFFF, bad 0xFFFFFFF7 (REF-EXFAT §1-10) | **PORT** as `exfat/` (boot + dentry + chain walk) |
| 9.5 | **ext4 superblock + inode/group walk** | magic 0xEF53 @ 0x438; group descriptors → inode tables; extents header/idx/leaf (CExt4DataRunList); errata #4: backup-SB positions UNVERIFIED; errata #6: journal gates only on jsb magic 0xC03B3998 + blocktype {3,4} (REF-INVENTORY §2.4) | **DEFER (P3)** — the ext4 surface is the largest; recorded with precise scope for a follow-up session |

## 10. UNRESOLVED additions (never invented)

11. BAAD (0x44414142) byte test — 0 grep hits corpus-wide (REF-NTFS-MISC §A).
12. Hex-datarun per-run separator/sign grammar — the string is constructed elsewhere; only the nibble walk + wire framing are pinned (REF-NTFS-MISC §B).
13. Vista+ $I binary layout — corpus documents pairing only; the port uses the standard Windows layout with the provenance recorded (REF-NTFS-MISC §E).
14. RawConfig disabled-toggle carve-loop branch — map membership is pinned, the consult branch is not (REF-NTFS-MISC §C).
15. FAT BFS/DFS recursion order, LFN checksum algorithm details, FAT12 bad-cluster canonicalization at the 12-bit boundary (REF-FAT open questions; errata #3 records the og RAW-follow behavior as the delta).
16. exFAT: flag bit 0x01, UTC-offset field validation, upcase-table content verification (REF-EXFAT open questions).

## 11. Ordering

8.1 USN → 8.2 $ATTRIBUTE_LIST → 8.3 recycle $I → 8.4 'FILE0' → 8.5 hex-datarun →
8.6 RawConfig/stats → 9.1→9.2→9.3 FAT → 9.4 exFAT → (9.5 ext4 deferred).
Every port: implementation + tests + integration + corpus citation in the commit.
