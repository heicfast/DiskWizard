# TREE-REFERENCE — NTFS directory-tree reconstruction reference study (Phase-0, Agent E)

Date: 2026-11-30. Scope: how four reference tools reconstruct the original
directory tree from MFT records — `$FILE_NAME` parent usage, orphan handling,
cycle handling, deleted parents with live children, live+deleted coexistence,
path materialization, incremental linking — distilled into the concrete rule
set DiskWizard's tree reconstruction (session prompt Phase 4) must implement.

Method: primary sources fetched fresh this session from GitHub
(`raw.githubusercontent.com` / `codeload.github.com`, master/main branches)
into a scratch dir outside this repo; every claim below cites the GitHub
blob URL plus function/line where verified this session. Session-5 findings
(`worklog/REF-NTFS-DEEP.md` §3.1/§5, `worklog/REF-FORENSIC.md` §1/§2) were
re-verified against the live sources and carried forward. "Unverified" is
marked explicitly. Sectorforge items are carried from session 5
(`worklog/REF-UX-STREAMING.md` §4.2/§5.2) and were **not** re-fetched this
session (GitHub API rate limit); they keep their session-5 file:line cites.

Sources (all fetched/verified 2026-11-30 unless noted):

- **NR** ntfs-recover — https://github.com/mjgil-rust/ntfs-recover
  (`src/rebuilder.rs`, `src/types.rs`, `src/parser/filename.rs`,
  `src/scanner.rs`, `src/main.rs`, `src/extractor.rs`, branch `main`)
- **TSK** Sleuth Kit — https://github.com/sleuthkit/sleuthkit
  (`tsk/fs/fs_dir.cpp`, `tsk/fs/ntfs_dent.cpp`, `tsk/fs/fls_lib.cpp`,
  `tsk/fs/fs_name.cpp`, `tsk/fs/tsk_fs.h`, `man/fls.1`, branch `master`)
- **MR** mft-rescue — https://github.com/hasithahaththella/mft-rescue
  (`recovery/ntfs_recover.py`, branch `main`)
- **HR** halim-recovery — https://github.com/htoklu/halim-recovery
  (`src/HalimRecovery.Core/FileSystems/Ntfs/NtfsScanner.cs`,
  `src/HalimRecovery.Core/Recovery/PathSafety.cs`,
  `src/HalimRecovery.Core/Recovery/RecoveryEngine.cs`, branch `master`)
- **SF** sectorforge (session 5, not re-fetched) —
  https://github.com/terraseraph/sectorforge

---

## 1. Per-reference findings

### 1.1 ntfs-recover (Rust — closest cousin)

$FILE_NAME parent usage:

- Parent reference split exactly as DiskWizard already does: record number =
  low 48 bits, parent sequence = high 16 bits
  (`src/parser/filename.rs` `parse_filename_attr`; NR struct fields
  `parent_reference/parent_record_number/parent_sequence`).
- Namespace constants NS_POSIX=0/WIN32=1/DOS=2/WIN32_DOS=3
  (`src/parser/filename.rs:4-7`). Name choice when several `$FILE_NAME`
  attributes exist is the "dominated" rule in
  `src/rebuilder.rs:189-200` (`parse_record_to_entry`): the first non-DOS
  name replaces a DOS-only one; any Win32 name replaces a non-Win32 one;
  otherwise the first stays. So DOS-only is the last resort, Win32 wins;
  no explicit POSIX-vs-Win32 ranking.
- **Parent sequence numbers are parsed but never compared** against the
  parent record's actual sequence anywhere in the repo (verified by search;
  also recorded session 5, REF-NTFS-DEEP §3.1). Dedup *does* use each
  record's own sequence: per MFT number, sort in-use first, then highest
  sequence (`src/rebuilder.rs:64-75`).

Orphan handling:

- `build_path_cached` (`src/rebuilder.rs:309-357`): parent record not in
  `tree.entries` → the **child's** path becomes
  `__ORPHANED__/<missing-parent-record-number>/<child name>` (line 326:
  `None => return format!("__ORPHANED__/{}", mft_num)` returned as the
  parent path, child name appended by the caller). There is no orphan pool
  and no re-attachment: `rebuild_tree` runs once over the complete record
  set; orphans are identified **after** path resolution by scanning every
  entry's resolved path for the substrings `__ORPHANED__` / `__CYCLE__`
  (`identify_orphans`, `src/rebuilder.rs:360-375`). Nothing is dropped —
  orphans are ordinary entries whose path string starts with the synthetic
  prefix; at extraction they become literal `__ORPHANED__/…` directories
  (`src/extractor.rs:131-135`, `output_path = full_path` unless `flatten`).
- Deleted *directories* are never dropped even when the user passed
  `include_deleted=false`: the prune loop
  (`src/rebuilder.rs:117-134`) removes only `is_deleted && !is_directory`
  entries, **after** path resolution, "so they still helped resolve paths
  for others" (comment at :117-118). The doc comment
  (`src/rebuilder.rs:15-20`) states the policy verbatim: all records
  including deleted ones are parsed because deleted directory records are
  still needed to rebuild paths.

Cycle handling:

- Cycle = a repeat inside one chain walk: `if !visited.insert(mft_num)`
  returns `__CYCLE__/<mft_num>` (`src/rebuilder.rs:320-322`); the visiting
  child then builds `__CYCLE__/<num>/<name>/…`. The break point is
  deterministic (the first record encountered twice in this walk), but the
  `visited` set is per top-level walk, while the `cache` is shared across
  walks — so a cycle member first reached via a non-cyclic sibling caches a
  partial path, and later walks get the stale cache entry (documented
  session 5, REF-NTFS-DEEP §5.1; re-confirmed by reading
  `resolve_paths`/`build_path_cached` this session). Self-parented records
  keep just their own name (`src/rebuilder.rs:338-341`).

Deleted parents with live children:

- Represented naturally: the parent stays in `tree.entries` with
  `is_deleted=true`, children (live or deleted) hang off it by
  `parent_record_number`. The `children` map is built for every entry
  regardless of delete state (`src/rebuilder.rs:104-109`). Deleted status is
  per node; it is never propagated to children (a deleted dir with live
  children yields live children with a deleted parent — exactly the
  real-world chkdsk case).

Live+deleted merged tree:

- One tree, one flag per entry (`FileEntry.is_deleted` from MFT flags
  bit 0, `filename_namespace` kept too, `src/types.rs` `FileEntry`).
  `include_deleted` is an *output filter* applied after path resolution,
  not a separate tree. `DirectoryTree` =
  `{entries: HashMap<u64, FileEntry>, children: HashMap<u64, Vec<u64>>,
  root_record: 5, orphaned: Vec<u64>}` (`src/types.rs`, `DirectoryTree`).

Path building:

- Eager-at-list-time with a memo: `resolve_paths`
  (`src/rebuilder.rs:284-306`) walks every entry once with
  `build_path_cached`, caching the full path string per record in a
  `HashMap<u64, String>`. Root 5 pre-seeded as `""` (:291). `list` /
  `extract` re-run `rebuild_tree` over the whole loaded scan every
  invocation (`src/main.rs:197, 248`).

Indexes / incremental linking:

- The `.rntfs` index (format "RNTFS004", `src/scanner.rs:21-45`) stores
  **raw records** (fixup applied) plus geometry, in length-prefixed bincode
  batches; the header carries `last_scanned_offset` for resume. It stores
  **no parent links and no paths** — the tree is re-derived from raw bytes
  on every `list`/`extract`. There is **no mid-scan linking**: `scan`
  (phase 1) and `rebuild_tree` (phase 2) are strictly separate full passes.

### 1.2 Sleuth Kit (fls + NTFS)

$FILE_NAME parent usage:

- TSK's primary name source is the **$I30 directory index**, not the MFT
  records' own `$FILE_NAME` list: `ntfs_dir_open_meta`
  (`tsk/fs/ntfs_dent.cpp:762+`) reads $INDEX_ROOT/$INDEX_ALLOCATION and
  iterates entries. Each index entry's `$FILE_NAME` stream must have
  `par_ref == dir addr` or the entry is skipped
  (`ntfs_proc_idxentry`, `tsk/fs/ntfs_dent.cpp:458-465`) — a built-in
  cross-check that the name really belongs in this directory.
- Namespace handling (`ntfs_proc_idxentry`, `tsk/fs/ntfs_dent.cpp:502-560`):
  a `DOS` entry is not emitted as its own row; if the previously seen
  (stashed) `WIN32`/`POSIX` entry has the same `file_ref`, the DOS 8.3
  string is attached to it as its short name
  (`ntfs_dent_copy_short_only`); a `WINDOS` entry is added immediately;
  `WIN32`/`POSIX` entries are stashed for one lookahead. So the **display
  name is Win32/POSIX; DOS is a short-name annotation**. Comment
  (:505-511) notes a real gap: deleted Win32 name with a live DOS twin can
  lose information.
- Parent sequence: `fs_name->meta_seq` is taken from the index entry's
  `seq_num` (`tsk/fs/ntfs_dent.cpp:257`), and a **parent map keyed by
  par_inode→par_seq** (see below) makes sequence numbers load-bearing.

Orphan handling — the `$OrphanFiles` virtual directory:

- TSK's orphan is **name-based**, not parent-based: an orphan is an
  *unallocated metadata structure that no file name points to*
  (`tsk/fs/tsk_fs.h:380`, `TSK_FS_META_FLAG_ORPHAN`:
  "Return only metadata structures that have no file name pointing to the
  (inode)"). Two-pass algorithm in `tsk_fs_dir_find_orphans`
  (`tsk/fs/fs_dir.cpp:1358-1480`):
  1. `tsk_fs_dir_load_inum_named` (:1149-1180) does a dir walk with
     `UNALLOC|RECURSE|NOORPHAN` to collect every inode some *unallocated
     name* points at (`fs->list_inum_named`; during the walk the collect is
     incremental — `tsk_fs_dir_walk_recursive` adds each unalloc-named
     inode to `dinfo->list_inum_named` as it streams,
     `tsk/fs/fs_dir.cpp:750-762`, and flushes it to the shared list when
     the walk reaches the `$OrphanFiles` entry, :764-775).
  2. `tsk_fs_meta_walk(UNALLOC|USED, find_orphan_meta_walk_cb)`
     (:1411-1413) emits every unnamed unallocated record.
- Naming: the synthetic root is a single entry `$OrphanFiles` of type
  `TSK_FS_NAME_TYPE_VIRT_DIR`, flagged ALLOC, with a fake meta of type
  `TSK_FS_META_TYPE_VIRT_DIR` (`tsk_fs_dir_make_orphan_dir_name`
  :1054-1065, `tsk_fs_dir_make_orphan_dir_meta` :1073-1109). Its inode
  number is `TSK_FS_ORPHANDIR_INUM(fs) = fs->last_inum`
  (`tsk/fs/tsk_fs.h:531-535`; ntfs_open pre-adds 1 to `inum_count` "to
  account for Orphans directory" — session 5, REF-FORENSIC §2.1).
  A nameless orphan gets the synthetic name `OrphanFile-<inum>`
  (`tsk/fs/fs_dir.cpp:1283-1285`); one with a residual `$FILE_NAME`-derived
  name2 keeps it (:1276-1281).
- Re-attachment: none — orphan contents are final. But root/subdir
  dedup exists: if an orphan *directory* is found, its contents are marked
  reachable (`load_orphan_dir_walk_cb` recursion, :1307-1322, with an
  explicit loop guard "Detected loop with address …" :1226-1232), and the
  root-level orphan list is then deduped against entries reachable through
  orphan subdirectories (:1435-1451). The orphan directory is computed
  once, cached in `fs->orphan_dir` under a lock (:1460-1470).
- Orphans are never dropped; they are suppressed on request via
  `TSK_FS_DIR_WALK_FLAG_NOORPHAN` (`tsk/fs/tsk_fs.h:666`,
  "Do not return (or recurse into) the special Orphan directory").

Cycle handling:

- The walk keeps a `stack_seen` of directory inodes on the current path
  and refuses to recurse into one already on the stack
  (`tsk/fs/fs_dir.cpp:798-800` "Make sure we do not get into an infinite
  loop"). Bounded additionally by `MAX_DEPTH` and the fixed-size path
  buffer `DIR_STRSZ` (:815-841: exceeding depth or length stops that
  branch with an error, but the walk continues). `macro_recursion_depth`
  guards fs-internal reentrant dir_walk loops.

Deleted parents with live children:

- Deleted state is tracked independently at **name level**
  (`TSK_FS_NAME_FLAG_ALLOC/UNALLOC`) and **metadata level**
  (`TSK_FS_META_FLAG_ALLOC/UNALLOC`) — session 5 REF-FORENSIC §1.2,
  re-confirmed in `tsk/fs/tsk_fs.h` this session. A deleted directory
  whose children are still named in its index is listed with the children
  flagged deleted *by reachability*: `ntfs_dir_open_meta` passes
  `a_is_del=1` into `ntfs_proc_idxentry` when the directory's own MFT
  record is unallocated (`tsk/fs/ntfs_dent.cpp:981-982`), and every
  child entry is then flagged `TSK_FS_NAME_FLAG_UNALLOC` even if the
  child's own MFT record is still in use (fs_dir.cpp:784-792 recursion
  condition). Synthetic `.`/`..` entries are created for every non-root
  directory (NTFS has none in its index; `tsk/fs/ntfs_dent.cpp:884-948`),
  and for a deleted directory the `.` entry is flagged UNALLOC with
  `meta_seq = seq - 1` — "If the folder was deleted, the MFT entry
  sequence will have been incremented. File name entries are not
  incremented on delete, so make it one less to be consistent." (:910-916).
- **The strongest deleted-parent mechanism in any reference**: the NTFS
  parent map (`tsk/fs/ntfs_dent.cpp:104-208`, misleadingly stored as
  `NTFS_INFO.orphan_map`). `ntfs_parent_act` (an inode_walk callback,
  :215-235) indexes every record's every `$FILE_NAME` as
  `map[par_inode][par_seq] → [(child addr, child seq, name hash)]`. After
  listing a directory's index, `ntfs_dir_open_meta` checks this map for
  children whose `$FILE_NAME` says they live in this directory but that
  the index did not show — **and for a deleted directory it searches
  `seq - 1`**, because "NTFS Updates the sequence when a directory is
  deleted and not when it is allocated… use its previous sequence number
  to find the files that were in it when it was allocated"
  (:1287-1301). Recovered children keep their own meta's alloc flag and
  their name is taken from the matching `$FILE_NAME` (`n2->par_inode ==
  a_addr`, :1354-1364). This reconstructs the contents of a deleted
  directory even when its own $INDEX blocks are gone.

Live+deleted coexistence (fls conventions):

- `man/fls.1` (https://github.com/sleuthkit/sleuthkit/blob/master/man/fls.1):
  `-d` "Display deleted entries only"; `-u` "Display undeleted entries
  only"; default shows **both** live and deleted in one listing.
  `-r` recurses, but "This will **not follow deleted directories**,
  because it can't" (:58-60) — i.e. recursion requires an allocated name
  and (name unalloc → meta unalloc) per `fs_dir.cpp:784-792`.
  `-p` prints the full path; **by default fls prints only a `+` per
  directory depth** (`fls_lib.cpp` `printit`, and man: "By default it
  denotes the directory depth on recursive runs with a '+' sign").
- Deleted markers in output: `*` before the inode in short format
  (`tsk/fs/fs_name.cpp:448-450`); `(deleted)` / `(deleted-realloc)`
  in long format — "realloc" meaning the *name* is unallocated but the
  inode is allocated again (:662-667). Root defaults to inode 5 on NTFS
  (man line 29).
- Walk-flag model: one tree, view flags `TSK_FS_DIR_WALK_FLAG_ALLOC |
  UNALLOC | RECURSE | NOORPHAN` (`tsk/fs/tsk_fs.h:662-667`) — deleted-only
  is a *query*, not a second tree.

Path building:

- Lazy and O(depth)-cost: `tsk_fs_dir_walk_recursive` maintains one shared
  `DIR_STRSZ` buffer `dinfo->dirs` plus a `didx[]` stack of component
  offsets; recursing appends `/name`, returning truncates to the saved
  offset (`tsk/fs/fs_dir.cpp:843-850`). No per-entry path strings are
  materialized until a callback prints. Display can then print either the
  accumulated buffer (`-p`) or just depth (`+`).

Incremental linking:

- Nothing links parents/children *during* a bulk MFT pass — TSK is lazy/on
  demand: `ntfs_dir_open_meta` is called per directory when a walk reaches
  it, results cached per fs (`fs->orphan_dir`, dir caches). The closest
  incremental pattern is the streaming `list_inum_named` collection during
  a walk (above), flushed at the `$OrphanFiles` boundary (:764-775).

### 1.3 mft-rescue (Python)

$FILE_NAME parent usage:

- `_pick_name` (`recovery/ntfs_recover.py:306-317`): keeps **all**
  `$FILE_NAME` attributes per record and picks at path-build time with the
  explicit priority **Win32+DOS (3) > Win32 (1) > POSIX (0) > DOS (2)**,
  first-seen within a namespace (`setdefault`). Names are sanitized
  (`[<>:"/\\|?*\x00-\x1f]` → `_`) **before** path assembly, so an orphan
  path is filesystem-safe immediately (line 340).
- Parent sequence: decoded but, as in NR, never compared.

Orphan handling:

- `_build_paths` (`recovery/ntfs_recover.py:320-351`): a real
  `__orphans__/` synthetic root with **reason tags**: cycle →
  `__orphans__/cycle_<n>`; parent record missing →
  `__orphans__/missing_<n>`; record with no name →
  `__orphans__/noname_<n>`; parent 0 or self-parented →
  `__orphans__/<name>`. Root 5 → `""`. Orphans are never dropped. No
  orphan pool/re-attach — resolution runs once over the full record map.

Cycle handling:

- Same visited-set-per-walk scheme as NR (`seen` set, fresh per top-level
  `resolve` call, :327-329); break point = first repeated record in that
  walk; no memo poisoning risk beyond NR's (memo `paths` is also shared
  across walks, same weakness class).

Deleted parents with live children:

- The record map keeps a record's **first-seen generation unless a later
  in-use record for the same number arrives** — scan loop
  `recovery/ntfs_recover.py:452-457`:
  `if rec.rec_num not in records or rec.in_use: records[rec.rec_num] = rec`.
  Deleted records (dirs included) are kept implicitly, so deleted parents
  resolve paths for live children. There is no deleted/live output filter
  at all — deleted files are recovered by default, always.

Live+deleted merged tree / path building / incremental:

- One map, memoized full-path strings (`paths: dict[int, str]`) built in a
  post-scan pass; no live/deleted distinction is exposed to the user; no
  mid-scan linking (single scan pass, then `_build_paths` over the map).

### 1.4 halim-recovery (C#/WPF) — "halim-recovery" resolution

Resolved: **halim-recovery = htoklu/halim-recovery**,
https://github.com/htoklu/halim-recovery (default branch `master`; MIT,
"Copyright (c) 2026 Halim Toklu"). Already studied session 5
(`worklog/REF-UX-STREAMING.md` §0.1). Not private/unpublished — it exists;
the confusion in the assignment was the missing owner prefix.

$FILE_NAME parent usage:

- Two-pass scan (`NtfsScanner.cs`):
  **Pass 1** streams the whole MFT and records for every valid base record
  with a name — live *and* deleted, no InUse filter — a single
  `names[record] = (Name, ParentRecordNumber)` pair
  (`src/HalimRecovery.Core/FileSystems/Ntfs/NtfsScanner.cs:46-77`); the
  deleted-file candidate list is the separate, much narrower filter
  `!InUse && !IsDirectory && BaseRecordNumber == 0 && HasData` (:75-77).
  **Pass 2** builds each result's `OriginalPath = BuildPath(parent, names)`
  (:93-102) plus a $Bitmap overwrite fraction (:117,
  `MeasureOverwrittenFraction` :179-194).
  (Which `$FILE_NAME` attribute `MftRecord.Parse` feeds into
  `rec.FileName` was **not verified** this session — unverified detail.)
- Root: `RootRecordNumber = 5` (:16).

Orphan handling:

- `BuildPath` (:196-209): walks the parent chain toward 5 with a **64-hop
  guard** (`guard++ < 64`, :201); a record whose name is missing yields
  `\?<partial>\<chain>` — a literal `?` segment marks the break (:203);
  self-reference breaks the loop (:205); `current > 0` also terminates at
  record 0. Orphans are therefore a **flat-list path prefix**, not a tree
  node: the UI is a flat grid (session 5, REF-UX-STREAMING §4.1). At
  recovery, `preserveStructure` passes `OriginalPath` through
  `PathSafety.SanitizeRelativePath` (`RecoveryEngine.cs:91-100`), and
  since `?` is an invalid filename character the `?` segment becomes `_`
  (`PathSafety.cs:20` — invalid chars → `_`, reserved-name and traversal
  handling :17-35) — orphaned files land in a literal `_` directory.

Cycle handling:

- Self-parent: explicit break (:205). Mutual parents: **no detection** —
  the pair burns the 64-hop budget and emits a garbled repeated path
  (traced from :196-209; NR/MR/TSK all do better). Weakness to avoid.

Deleted parents with live children / live+deleted:

- halim's quick scan is **deleted-only by design**: pass 1 collects
  deleted files, but the `names` map spans live+deleted records precisely
  so deleted files' paths resolve through (possibly deleted) live-tree
  parents. There is no merged browsable tree and no live entries in the
  result set.

Path building / incremental:

- The (name,parent) map is pure lazy materialization: paths are strings
  rebuilt per result on demand. No mid-scan linking (two full passes).

### 1.5 sectorforge (session-5 carry-over, not re-fetched)

- **Sequence-aware parenthood** — the only reference that validates the
  parent-reference sequence: "Deleting a record bumps its sequence number,
  so a deleted parent may be exactly one ahead; anything else means the
  parent record has been reused for something else" —
  `p.seq == pseq || (!p.in_use && p.seq == pseq.wrapping_add(1))`
  (`crates/sf-core/src/ntfs/mod.rs:126-137`). Broken chains become
  `Ancestry::Orphaned`, serialized with `path: null`, grouped in the UI as
  "Orphaned files (N)"; at extract they land in `_orphaned/` with the node
  id appended so two orphaned `Documents` folders don't merge
  (`crates/sf-core/src/ntfs/extract.rs:14, 199-207`).
- Scale model for the UI: `FileStore` keeps "no per-file object and no
  per-file path string; each file keeps its name plus an index into a
  shared list of folder paths", with a pseudo-folder `ORPHANS =
  ":orphans:"` (`gui/src/lib/filestore.ts:73-179`, `:4`) — same lazy-path
  discipline as TSK's shared buffer.

---

## 2. Comparison matrix

| Question | ntfs-recover | Sleuth Kit fls/NTFS | mft-rescue | halim-recovery |
|---|---|---|---|---|
| Root record | 5 (cache-seeded "") | 5 (`root_inum`, man fls) | 5 | 5 |
| Preferred $FILE_NAME namespace | non-DOS beats DOS; Win32 beats non-Win32; else first | Win32/POSIX emitted; DOS attached as short name; WINDOS immediate | Win32+DOS > Win32 > POSIX > DOS | single (name,parent) per record (pick unverified) |
| Parent seq (high 16 bits) | parsed, never compared | load-bearing: index `seq_num`; parent map keyed par_seq; deleted dir searched at seq−1 | parsed, never compared | not used |
| Orphan definition | parent record missing from store | unalloc meta with no name pointing at it | parent record missing; also noname | parent chain breaks (64-hop guard) |
| Synthetic root | `__ORPHANED__/<n>` path prefix | `$OrphanFiles` VIRT_DIR at `last_inum`; `OrphanFile-<n>` names | `__orphans__/` + reason tags (cycle/missing/noname) | `\?` path prefix → `_` dir at recovery |
| Orphans dropped? | no | no (NOORPHAN only hides) | no | no |
| Cycle break | visited set per walk; `__CYCLE__/<n>`; self-parent keeps name | stack_seen per walk + MAX_DEPTH + DIR_STRSZ; no path tag (branch errors) | visited per walk; `__orphans__/cycle_<n>` | 64-hop guard; self-ref break; mutual cycles garble |
| Deleted dir with live children | kept; live children hang off deleted parent | kept; children flagged deleted-by-reachability; parent-map fallback rebuilds contents at seq−1 | kept (first-seen unless later in-use) | names map spans live+deleted for path resolution |
| Live+deleted output | one tree; `include_deleted` prunes deleted *files* after path resolution | one walk; `-d`/`-u` view flags; `*`, `(deleted)`, `(deleted-realloc)` | one tree; deleted always included | deleted-only result set |
| Path materialization | eager at list time, memo `HashMap<u64,String>` | lazy: shared `DIR_STRSZ` buffer + didx stack; `+` depth vs `-p` full | eager post-scan memo | lazy per-result rebuild |
| Mid-scan linking | none (full-pass rebuild) | none (on-demand per-dir, cached); streaming `list_inum_named` collect is the closest | none (scan then build) | none (two passes) |
| Index stores parent links? | no — raw records only (`.rntfs` RNTFS004) | n/a (no bulk index) | n/a | n/a |

---

## 3. RULE SET for DiskWizard's tree reconstruction

Each rule is attributed; rules with no direct precedent in the references
are marked **[session-plan rule, no reference precedent found]**. Current
DiskWizard state at time of writing: `crates/diskwizard-core/src/scan/mod.rs`
`build_paths`/`resolve_path` (visited set + memo + MAX_DEPTH,
`Lost Files/` synthetic root) and
`crates/diskwizard-core/src/ntfs/filename.rs` `namespace_rank`
(Win32 > POSIX > Win32+DOS > DOS — a third, different ordering; see R2).

**R1 — Root and parent reference.** Root is MFT record 5; every node's
parent is the low 48 bits of its preferred `$FILE_NAME` parent reference.
[All four: NR `rebuilder.rs:329-333`; TSK root_inum=5; MR `_build_paths`
:330-332; HR `RootRecordNumber = 5` :16.] Parent 0 ($MFT system record)
is a terminator/orphan trigger, never a parent. [MR :341 treats parent 0 as
orphan; NR's record 0 would otherwise self-resolve through a non-file
entry — MR's rule adopted.]

**R2 — Namespace preference for parent + name.** Keep every `$FILE_NAME`;
pick with the ordered priority **Win32+DOS (3) > Win32 (1) > POSIX (0) >
DOS (2)**, first-seen within a namespace, and use that same attribute for
both name and parent (the pair must come from one attribute — NR and MR
both derive parent from the chosen attribute). Cite: MR
`recovery/ntfs_recover.py:306-317` (this exact order); NR
`src/rebuilder.rs:189-200` (same intent, weaker ordering). Keep the DOS
twin as a `short_name` annotation rather than a second node. Cite: TSK
`tsk/fs/ntfs_dent.cpp:502-560`. DiskWizard's current
`namespace_rank` (Win32 > POSIX > Win32+DOS > DOS) ranks a pure Win32
name above a Win32+DOS alias — harmless in practice (a record rarely has
both) but it contradicts both references' ordering; align to R2.
[MR order adopted as the rule.]

**R3 — Parent sequence validation (high 16 bits).** The link
child→parent is accepted when `parent.seq == child_parent_seq`, or when
the parent record is deleted and `parent.seq == child_parent_seq + 1`
(deletion bumps the record's sequence; the children's stored reference
still names the pre-deletion generation). Cite: SF
`crates/sf-core/src/ntfs/mod.rs:126-137` (exact rule, session-5 cite);
TSK `tsk/fs/ntfs_dent.cpp:1287-1301` (deleted dir → search children at
`seq - 1`, the inverse formulation of the same fact) and
`tsk/fs/fs_dir.cpp:1287-1292` (orphan naming uses `meta_seq - 1` because
"unalloc MFT entries have their sequence number incremented when they are
unallocated"). NR/MR/HR all skip this check (verified by search, REF-NTFS-DEEP
§3.1 + this session) — treat as a known reference weakness, not a
precedent to copy. Sequence mismatch with no +1 deleted-parent fallback →
the child is an orphan (its parent record was reused for something else).

**R4 — Deleted parents with live children.** Deleted directories are
always parsed and kept as tree nodes, regardless of any "deleted-only"
output filter; deletion is a per-node flag and is never inherited by
children. Cite: NR doc comment + prune loop `src/rebuilder.rs:15-20,
117-134` (deleted *directories* survive `include_deleted=false`;
deleted *files* pruned only after path resolution); MR scan dedup
`recovery/ntfs_recover.py:452-457` (deleted records kept for path
resolution). The UI shows the folder marked deleted containing its live
children — this is the common post-chkdsk state. Additional recovery
avenue (implement when the index-based path is also wanted): a
parent→children reverse index keyed by (parent record, parent sequence)
rebuilds a deleted directory's contents from the children's own
`$FILE_NAME` parent references, searching a deleted parent at `seq - 1`.
Cite: TSK parent map `tsk/fs/ntfs_dent.cpp:104-208, 1270-1365`. Note TSK
additionally flags children of a deleted directory as name-unalloc by
*reachability* (`a_is_del=1` propagation, `ntfs_dent.cpp:981-982`) and
fls `-r` refuses to recurse into deleted directories (man fls :58-60 +
`tsk/fs/fs_dir.cpp:784-792`) — **do not copy**: DiskWizard's session
prompt (Phase 4, "deleted parents with live children") explicitly requires
children to keep their own deleted/live status; NR's per-node model is
the right precedent.

**R5 — Orphan definition and pool.** During/after linking, an orphan is a
record whose parent (by R3) is absent from the record store — deleted
beyond MFT availability, damaged, or not yet parsed mid-scan. Mid-scan,
"parent not yet parsed" orphans are **provisional**: they sit in an orphan
pool keyed by parent record number and are re-attached automatically the
moment a matching parent record arrives (also re-checking R3). At end of
scan, remaining pool members graduate to the synthetic root.
[Session-plan rule; no reference does pool+re-attach — NR/TSK/MR/HR all
resolve after a complete pass. Grounded in: TSK's streaming
`list_inum_named` collection with deferred use at the `$OrphanFiles`
boundary (`tsk/fs/fs_dir.cpp:750-775`) — collect while streaming, resolve
later; MR's mid-scan conflict rule (`in_use` displaces earlier record,
`ntfs_recover.py:452-457`) is the mid-stream update rule for the pool.]

**R6 — Synthetic-root naming.** Exactly one synthetic root, a virtual
directory (not a real record number; use a sentinel id above the MFT
record space), named **"Orphaned Files"** in the UI, `$OrphanFiles`-style
VIRT_DIR semantics. Cite: TSK `tsk/fs/fs_dir.cpp:1054-1109` (name
"$OrphanFiles", VIRT_DIR type, flagged allocated) + `tsk/fs/tsk_fs.h:531-535`
(virtual inode = `last_inum`, i.e. beyond the last real record). Children:
keep the record's own name when present (TSK :1276-1281); nameless records
get `OrphanFile-<record-number>` (TSK :1283-1285). Group by reason tag in
metadata (missing parent / cycle / no name), MR-style
(`__orphans__/missing_<n>`, `cycle_<n>`, `noname_<n>`,
`recovery/ntfs_recover.py:328-342`) — surfaced as sub-folders or a
filterable attribute, not baked into display names. Collision rule: when
two unrelated orphans would land in same-named folders, append the record
number so they never merge on the output filesystem. Cite: SF
`crates/sf-core/src/ntfs/extract.rs:199-207` (`_orphaned/` + id, session-5
cite). Names are sanitized before any path assembly. Cite: MR
`ntfs_recover.py:340` + `_sanitize_name`; HR `PathSafety.cs:15-35`
(invalid chars, reserved DOS names, traversal, `..` stripping) and NR
`src/extractor.rs` (sanitize-at-extract). Orphans are never dropped by any
reference — nor by DiskWizard.

**R7 — Deterministic cycle break.** Detect cycles during chain walks with
a visited set; also detect self-parent (parent == self). Break
deterministically at the **smallest record number on the cycle** (not
"wherever the walk happened to repeat") so the same cycle always breaks at
the same node regardless of entry order; every member of the cycle is
flagged `cycle` and attached to the synthetic root. Cite for the
mechanism (visited-set repeat detection): NR `src/rebuilder.rs:320-322`
(`__CYCLE__/<n>`), MR `recovery/ntfs_recover.py:327-329`; self-parent:
NR `:338-341`, MR :341, HR `NtfsScanner.cs:205`. Deterministic
smallest-record break + whole-cycle flagging: **[session-plan rule, no
reference precedent found]** — it fixes the NR/MR memo-poisoning weakness
(a cycle member cached via a non-cyclic sibling path keeps a partial path;
REF-NTFS-DEEP §5.1) and HR's garbled mutual-cycle output (traced,
`NtfsScanner.cs:196-209`). Enforce a chain-depth bound as a second guard
(HR's 64-hop guard, `NtfsScanner.cs:201`; TSK `MAX_DEPTH` +
`DIR_STRSZ`, `tsk/fs/fs_dir.cpp:815-849`).

**R8 — Live+deleted coexistence.** One tree, one `deleted` flag per node
(from the MFT in-use bit). "Deleted only" / "live only" are **view
filters** evaluated at query time, never a second tree — the fls model:
`-d`/`-u` flags over the same walk (`man/fls.1:34-35, 73-74`). Deleted
*files* may be excluded from output after path resolution; deleted
*directories* never are (NR `rebuilder.rs:117-134`). Deleted entries carry
an explicit marker in any flat listing, plus a distinct state for
"name-deleted but record reused" (TSK's `*` and `(deleted-realloc)`,
`tsk/fs/fs_name.cpp:448-450, 662-667`; the realloc case maps to R3's
sequence-mismatch orphan when the reuse broke the chain).

**R9 — Lazy path materialization.** Store per node: record number,
parent record number (+ parent seq), chosen name, short name, flags —
**no eager full-path strings**. Paths are assembled on demand by walking
the parent chain (bounded by the visited set), with a small bounded LRU
memo for hot folders. Cite: TSK's shared `DIR_STRSZ` buffer + `didx[]`
stack (`tsk/fs/fs_dir.cpp:843-850`) and fls's `+`-depth default vs `-p`
(man `man/fls.1:55-57`) — paths materialized only when printed; HR's
(name,parent)-map rebuild-per-result (`NtfsScanner.cs:196-209`); SF
FileStore "no per-file path string… index into a shared list of folder
paths" (`gui/src/lib/filestore.ts:73-179`, session-5 cite).
**Anti-precedent:** NR's eager `HashMap<u64, String>` full-path memo over
every record (`src/rebuilder.rs:284-306`) is the memory-hostile pattern
at millions of nodes (its own doc acknowledges scale targets of 4+ TB
volumes, `README`/REF-NTFS-DEEP §0.1) — do not copy at DiskWizard's scale.

**R10 — Incremental mid-scan linking.** As records stream in, link each to
its parent immediately when the parent is already known; otherwise place
it in the orphan pool (R5) awaiting the parent. The tree is consistent at
every instant: a partial scan yields a partial but correct tree (every
visible chain is a true chain); provisional orphans are visibly marked
"awaiting parent" until end-of-scan graduation. Keep a reverse
(parent-record, parent-seq) index as records arrive so a late-arriving
parent re-attaches its whole waiting subtree in one operation, and a
late-arriving *better* generation of an existing record number displaces
it per the dedup rule R11 (re-links children). Mid-scan consistency also
requires the DB writer to insert nodes with `parent_id NULL` (orphan pool)
and back-fill on re-attach — matching the session DB schema ("nodes —
parent id (nullable for orphan roots)", session prompt Phase 1).
**[Session-plan rule, no reference precedent found — no reference links
mid-scan; all build after a full pass. Closest patterns: TSK's streaming
`list_inum_named` collect-then-resolve (fs_dir.cpp:750-775); MR's
mid-stream generation displacement (ntfs_recover.py:452-457); NR's
resumable raw-record index proving that a late consumer can rebuild the
same tree from a partial store (scanner.rs:21-45, rebuild_tree is
idempotent over whatever records exist).]**

**R11 — Record dedup (multiple records, one MFT number).** When the scan
yields several records/versions for one MFT number (brute-force scan or
MFT reuse), keep one: prefer in-use; then highest sequence; else
first-seen. Cite: NR `src/rebuilder.rs:64-75` (in-use, then highest
sequence); MR `recovery/ntfs_recover.py:452-457` (first-seen unless a
later in-use record arrives — first-seen bias when all are deleted).
Extension records (non-zero base record) park aside and merge their
$DATA runs into the base. Cite: NR `src/rebuilder.rs:31-35, 77-86`.

**R12 — Display order inside the root (optional UI rule).** When listing
root-level entries, prioritize likely-user-content folders (Users/home/
Documents and Settings/ProgramData first; Windows and the synthetic
orphan root later; pagefile/hiberfil last). Cite: TSK
`tsk/fs/fs_dir.cpp` `prioritizeDirNames` (verified in master, ~:567-625).
Adopt as the default root ordering; user sorts override.

**R13 — Deleted-directory dot entries (forensic parity, optional).** If
DiskWizard ever emits synthetic `.`/`..` (it currently does not), a
deleted directory's `.` must be flagged deleted with the record's
`seq - 1` so name-sequence and meta-sequence stay consistent. Cite: TSK
`tsk/fs/ntfs_dent.cpp:884-948` (:910-916 for the seq−1 rule). No current
DiskWizard requirement; recorded for the implementation session.

---

## 4. What no reference does (explicit gaps)

1. **Mid-scan parent/child linking and orphan re-attachment** — all four
   references resolve trees after a complete pass (R10 is session-plan).
2. **Deterministic whole-cycle flagging** — NR/MR break at
   walk-dependent points and can cache partial paths for cycle members;
   HR garbles mutual cycles; TSK prevents loops but does not label the
   cycle (R7's smallest-record rule is session-plan).
3. **Parent-sequence validation in the Rust/Python recovery tools** —
   only TSK (parent map, seq−1 search) and sectorforge (seq or
   seq+1-if-deleted) enforce it; NR/MR parse and ignore it (R3 adopts the
   sectorforge/TSK behavior).
4. **A browsable merged live+deleted tree** — TSK's fls lists both but
   will not recurse into deleted directories; NR builds one but its CLI
   only extracts; halim is deleted-only flat; mft-rescue has no deleted/live
   distinction at all. DiskWizard's "browse the disk as it was, deleted
   folders included, live children inside deleted parents" (session
   prompt Phase 4) is stronger than any single reference: NR's per-node
   keep-deleted-dirs policy + TSK's view-flag filter model + the session
   prompt's no-inheritance rule combine into R4/R8.

## 5. Sheet status

All NR/TSK/MR/HR citations above were re-verified against fresh fetches of
the cited files on 2026-11-30 (raw.githubusercontent.com / codeload tarball,
branches `main`/`master` as noted). Sectorforge citations are carried from
session 5 (`worklog/REF-UX-STREAMING.md`) and not re-fetched. One HR detail
(`MftRecord.Parse`'s `$FILE_NAME` attribute choice) is marked unverified.
