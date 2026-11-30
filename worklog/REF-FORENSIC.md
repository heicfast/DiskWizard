# REF-FORENSIC — Filesystem abstraction & partition/deep-scan heuristics from Sleuth Kit + TestDisk

Phase-0 study, agent C. Purpose: extract the forensic *model* (layering, trait shapes, deleted-file
semantics, NTFS record handling, partition scanning heuristics, carving validator patterns) that
DiskWizard's pure-Rust NTFS recovery engine should mirror. All paths below are relative to the
shallow clones at `/home/z/my-project/refs/sleuthkit` (TSK) and `/home/z/my-project/refs/testdisk`
(TestDisk/PhotoRec). Everything is read-only analysis; no source was modified.

---

## 0. Repo stats

### The Sleuth Kit (sleuthkit/sleuthkit, C/C++)

LOC estimates (all files, `find <dir> -name '*.c' | xargs wc -l | tail -1` style):

| Language | LOC (approx) | Notes |
| --- | --- | --- |
| C (`.c`) | 221,884 | includes `tsk/` core library, `tools/`, `rejistry++` |
| C++ (`.cpp`) | 55,413 | APFS, logical fs, fatfs_dent, C++ wrappers, rejistry++ |
| Headers (`.h`) | 49,563 | |
| Java (bindings) | 84,241 | `bindings/java` — not relevant to us |
| Python | 1,884 | tests |

Roughly 120k of the C/C++ LOC is the `tsk/` library itself (fs, vs, img, pool, hashdb, auto).

**License:** mixed, per `licenses/README.md`: the core `tsk/` library originates from TCT and is
mostly **IBM Public License 1.0 / Common Public License 1.0**; parts (e.g. `srch_strings`,
`fiwalk`) are GPL; licenses per-file listed in the `licenses/` directory (`GNUv2-COPYING`,
`IBM-LICENSE`, `cpl1.0.txt`, `mit.txt`, `bsd.txt`, `Apache-LICENSE-2.0.txt`). **For DiskWizard we
must not copy TSK code verbatim** (CPL/IBM are awkward); only mimic architecture. TestDisk is
GPLv2 (below), same conclusion.

**Architecture (one paragraph).** TSK is a strictly layered forensic library: an *image layer*
(`tsk/img/`: raw, split, E01, aff, ewf, …) that provides byte-range reads (`tsk_img_read`); a
*volume-system layer* (`tsk/vs/`: DOS, GPT, BSD, MAC, SUN) that parses partition tables into a
generic doubly-linked list of `TSK_VS_PART_INFO`; and a *filesystem layer* (`tsk/fs/`: NTFS, FAT,
EXT, UFS, HFS, ISO9660, APFS, YAFFS2, logical) that opens at a byte offset and exposes a uniform
`TSK_FS_INFO` vtable plus a *pool* layer (`tsk/pool/`, APFS containers) and a *auto/db* layer
(`tsk/auto/`) that walks images and populates SQLite case databases. Every layer is reached
through public `tsk_fs_dir_walk` / `tsk_fs_meta_walk` / `tsk_fs_block_walk` / `tsk_vs_part_walk`
functions that stream results to caller callbacks; the CLI tools in `tools/` (fls, icat, blkls,
mmls, istat, …) are thin wrappers over those generic walk APIs, each implemented as `_lib.c`
library code in `tsk/fs/`/`tsk/vs/` plus a small `tools/<x>/<x>.cpp` argument parser.

### TestDisk / PhotoRec (cgsecurity/testdisk, C)

| Language | LOC (approx) |
| --- | --- |
| C (`.c`, nearly all in `src/`) | 109,972 |
| Headers (`.h`) | 14,568 |
| C++ (`.cpp`) | 1,794 |

**License:** GPL v2 (`COPYING`, "GNU GENERAL PUBLIC LICENSE Version 2, June 1991").

**Architecture (one paragraph).** TestDisk is one monolithic interactive scanner built around a
disk abstraction `disk_t` (with a `pread` function pointer) and a *partition-architecture vtable*
`arch_fnct_t` (`src/common.h:383`) that dispatches per table format (i386/MBR, GPT, SUN, MAC,
Xbox, none). `src/godmode.c:search_part()` drives a deep scan that seeks progressively through
the disk, probing each candidate offset with per-filesystem `recover_*` validators; results are
stored as a `list_part_t` that can be written back as a new MBR/GPT. Filesystem-specific probe and
repair code lives in per-fs files (`ntfs.c`, `fat.c`, `ext2.c`, …); `src/parti386.c`/`partgpt.c`
own the on-disk table formats. PhotoRec (same tree, `src/file_*.c` + `photorec.c`/`phbcn.c`) is a
signature-based file carver: ~700 `file_*.c` units each register a byte signature plus a validator
into a global sorted list, and the scanning engine calls the validator whenever the signature
matches at a candidate offset.

---

## 1. Sleuth Kit fs abstraction (`tsk/fs/`)

### 1.1 Core structures

**`TSK_FS_INFO`** — per-open-filesystem state + the fs-module vtable.
`tsk/fs/tsk_fs.h:952-1057`. Common state every fs module fills in:

- geometry: `inum_count`, `root_inum`, `first_inum`, `last_inum` (`:961-964`), `block_count`,
  `first_block`, `last_block`, `last_block_act` (image-truncated last block), `block_size`,
  `dev_bsize` ("typically always 512") (`:967-972`).
- `ftype`, `duname` ("Cluster" for NTFS), `fs_id[]`/`fs_id_used` (volume serial), `endian`.
- Orphan machinery: `list_inum_named` ("List of unallocated inodes that are pointed to by a file
  name -- Used to find orphan files", `:994-999`) and `orphan_dir` (`:1007`).

**The function-pointer table** (the exact shape an fs module must implement; `tsk/fs/tsk_fs.h:1009-1056`):

```c
uint8_t(*block_walk)      (TSK_FS_INFO*, TSK_DADDR_T start, TSK_DADDR_T end,
                           TSK_FS_BLOCK_WALK_FLAG_ENUM, TSK_FS_BLOCK_WALK_CB, void*);
TSK_FS_BLOCK_FLAG_ENUM(*block_getflags) (TSK_FS_INFO*, TSK_DADDR_T);
uint8_t(*inode_walk)      (TSK_FS_INFO*, TSK_INUM_T start, TSK_INUM_T end,
                           TSK_FS_META_FLAG_ENUM, TSK_FS_META_WALK_CB, void*);
uint8_t(*file_add_meta)   (TSK_FS_INFO*, TSK_FS_FILE*, TSK_INUM_T addr);
TSK_FS_ATTR_TYPE_ENUM(*get_default_attr_type)(const TSK_FS_FILE*);
uint8_t(*load_attrs)      (TSK_FS_FILE*);
uint8_t(*decrypt_block)   (TSK_FS_INFO*, TSK_DADDR_T, void*);
uint8_t(*istat)           (TSK_FS_INFO*, TSK_FS_ISTAT_FLAG_ENUM, FILE*, TSK_INUM_T, TSK_DADDR_T, int32_t);
TSK_RETVAL_ENUM(*dir_open_meta) (TSK_FS_INFO*, TSK_FS_DIR**, TSK_INUM_T, int recursion_depth);
uint8_t(*jopen)(TSK_FS_INFO*, TSK_INUM_T);
uint8_t(*jblk_walk)(...); uint8_t(*jentry_walk)(...);
uint8_t(*fsstat)(TSK_FS_INFO*, FILE*);
int  (*name_cmp)(TSK_FS_INFO*, const char*, const char*);
uint8_t(*fscheck)(TSK_FS_INFO*, FILE*);
void (*close)(TSK_FS_INFO*);
uint8_t(*fread_owner_sid)(TSK_FS_FILE*, char**);
void * impl;   // "pointer to specific implementation" (the NTFS_INFO subclass)
```

Note the deliberate split: the struct is public and embeds the subclass via `impl` (`:1056`) — the
C equivalent of `trait FileSystem { ... }` + a concrete `Ntfs` struct, i.e. composition rather
than inheritance.

**`TSK_FS_FILE`** — the union of name + metadata, tolerant of half-deleted files.
`tsk/fs/tsk_fs.h:695-702`:

```c
struct TSK_FS_FILE {
    int tag;
    TSK_FS_NAME *name;   // NULL if file was opened using metadata address
    TSK_FS_META *meta;   // NULL if name has invalid metadata address
    TSK_FS_INFO *fs_info;
};
```

The doc comment (`:690-694`) is the key recovery insight: *"When deleted files are being
processed, this structure may have the name defined but not metadata because it no longer
exists."* Rust model: `struct FileEntry { name: Option<Name>, meta: Option<Meta> }`, never a
guaranteed pair.

### 1.2 Deleted-file flagging

Two independent allocation states, name-level and metadata-level:

- `TSK_FS_NAME_FLAG_ALLOC = 0x01 / TSK_FS_NAME_FLAG_UNALLOC = 0x02`
  (`tsk_fs.h:562-565`) on `TSK_FS_NAME.flags` (`:617`); the `TSK_FS_NAME` struct
  (`:601-618`) also carries `meta_addr`, `meta_seq` ("NTFS only"), `par_addr`, `par_seq`.
- `TSK_FS_META_FLAG_ALLOC / _UNALLOC / _USED / _UNUSED / _COMP / _ORPHAN`
  (`tsk_fs.h:373-381`) on `TSK_FS_META.flags` (`:459`). `TSK_FS_META_FLAG_ORPHAN = 0x20` —
  "Return only metadata structures that have no file name pointing to the [inode]" — is the
  inode_walk-only filter that powers the virtual `$OrphanFiles` directory.
- Walk request flags mirror these: `TSK_FS_DIR_WALK_FLAG_ALLOC/UNALLOC/RECURSE/NOORPHAN`
  (`:656-662`), `TSK_FS_BLOCK_WALK_FLAG_*` (`:85`), so a tool like fls asks once for
  "allocated + unallocated" and filters at the callback.

### 1.3 How fls / icat / blkls map onto the table

All three are *pure callback consumers*; they contain zero NTFS-specific logic (except NTFS ADS
printing in fls):

- **fls**: `tsk/fs/fls_lib.c:209-264` `tsk_fs_fls()` → single call
  `tsk_fs_dir_walk(fs, inode, flags, print_dent_act, &data)` (`:254`, `:262`); the callback
  `print_dent_act` (`:113-204`) prints each entry, iterating NTFS attributes via
  `tsk_fs_file_attr_get_idx()` to print one line per `$DATA`/`$IDXROOT` stream (`:138-173`).
- **icat**: `tsk/fs/icat_lib.c:55-98` `tsk_fs_icat()` → `tsk_fs_file_open_meta(fs, NULL, inum)`
  then `tsk_fs_file_walk[_type](fs_file, flags, icat_action, NULL)`; `icat_action` (`:36-52`)
  just `fwrite`s each chunk to stdout. The walk callback contract is
  `TSK_FS_FILE_WALK_CB` (`tsk_fs.h:202-204`): `(fs_file, offset, block_addr, buf, len, flags, ptr)`
  returning `TSK_WALK_CONT/STOP/ERROR`.
- **blkls**: `tsk/fs/dls_lib.c:206-244` `tsk_fs_blkls()` → `tsk_fs_block_walk(fs, bstart,
  blast, block_flags, print_list|print_data, …)`; i.e. "unallocated blocks only" is a walk flag,
  not a special code path.
- **mmls** (vs layer, listed here for contrast): `tools/vstools/mmls.cpp:281-296`
  `tsk_vs_open(img, offset, vstype)` then `tsk_vs_part_walk(vs, 0, part_count-1, flags,
  part_act, NULL)`; recursion into extended partitions is done by re-opening nested VS at
  recorded offsets (`:298-321`).

**Design decision worth copying:** every tool = generic walk API + user callback with a
`TSK_WALK_RET_ENUM` (continue/stop/error) result. In Rust: `fn dir_walk(&self, root: Inum,
flags, f: &mut dyn FnMut(&FsFile, &Path) -> WalkResult)` — plus `impl Iterator` adapters later.
This keeps streaming, cancellable, and allocation-light.

### 1.4 The `fs_attr` model (resident vs non-resident extents)

`tsk/fs/tsk_fs.h`:

- **Run list** — `TSK_FS_ATTR_RUN` (`:164-171`): linked list of `{offset (in blocks, in-file),
  addr (start block in fs), len (blocks), crypto_id, flags}` with the invariant "The entries in
  the list must be stored in sequential order (based on offset in file)" (`:162`). Run flags:
  `TSK_FS_ATTR_RUN_FLAG_FILLER/SPARSE/ENCRYPTED` (`:150-153`) — FILLER marks holes where a run
  was lost/corrupt, exactly the "recovered-with-gaps" case we need.
- **Attribute** — `TSK_FS_ATTR` (`:284-323`): `{next, name, type (TSK_FS_ATTR_TYPE_ENUM, the
  NTFS $T attr-type values 0x10..0x100 are the canonical numbering, `:224-246`), id, size}` plus a
  union-like pair of substructs:
  - non-resident `nrd` (`:299-306`): `run/run_end` list + `skiplen`, `allocsize`
    ("Number of bytes that are allocated ... will be larger than size ... used to determine
    slack space"), `initsize` ("Number of bytes ... that have data (including FILLER) saved"),
    `compsize`.
  - resident `rd` (`:312-316`): `buf`, `buf_size`, `offset`.
  - plus per-attribute reader fn-pointers `r` (offset read) and `w` (walk) (`:319-322`) that let
    NTFS install decompression/encryption special readers (`ntfs_file_read_special`,
    `ntfs_attr_walk_special`, `ntfs.c:1289,1595`).
- Attribute flags `TSK_FS_ATTR_NONRES = 0x02` / `TSK_FS_ATTR_RES = 0x04` / `_COMP` / `_SPARSE` /
  `_RECOVERY` ("Data was determined in file recovery mode", `:179-188`).
- Sizes diagram in the doc comment (`:276-282`): `|skiplen|----allocsize----|`,
  `|skiplen|----size----|`, `|skiplen|----initsize----|` — the triad of *allocated* vs *real* vs
  *initialized* size that a recoverer must distinguish.
- Constructors in `tsk/fs/fs_attr.c`: `tsk_fs_attr_set_str()` (resident, `:216`) and
  `tsk_fs_attr_set_run()` (non-resident, `:275`); run allocation `tsk_fs_attr_run_alloc()`
  (`:46`).
- The attribute list head `TSK_FS_ATTRLIST` holds them per-file (`tsk_fs.h:327-337`);
  `tsk_fs_file_attr_get*` fetch by index/type/id.

### 1.5 Type auto-detection dispatch

`tsk/fs/fs_open.c:135-149`: a static `FS_OPENERS[]` table `{name, open fn, DETECT type}` is
tried **in order for every opener** in autodetect mode; if *two* openers succeed the open fails
with `TSK_ERR_FS_MULTTYPE` ("cannot autodetect the fs type and must give up", `:188-200`).
Fall-backs distinguish "unsupported known type" (`detectUnsupportedImageType`) from
"probably encrypted" (`detectVolumeEncryption`, `:244-270`). Worth copying: run *all* probes,
require uniqueness, and give a specific reason on failure.

---

## 2. Sleuth Kit NTFS implementation (`tsk/fs/ntfs.c`, `ntfs_dent.cpp`, `tsk_ntfs.h`)

### 2.1 `ntfs_open` boot-sector validation steps (`ntfs.c:5246-5577`)

In order (each failure → `goto on_error` → `ntfs_close`):

1. `img_info->sector_size != 0` sanity (`:5265`).
2. Read boot sector: `len = roundup(sizeof(ntfs_sb), img_info->sector_size)` (`:5298`) — i.e.
   always read at least one full sector.
3. Magic: `tsk_fs_guessu16(fs, ntfs->fs->magic, NTFS_FS_MAGIC)` ("OEMName" must be "NTFS    ");
   on mismatch, tries `process_kape_boot_format()` (KAPE triage images with 512-byte skip)
   before failing (`:5315-5324`).
4. `ssize_b = tsk_getu16(... ssize)`; reject if `0` or `% 512` (`:5332-5343`).
5. `csize` (sectors per cluster) must be a power of two in `1..128`
   (`0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80`, `:5345-5361`); `csize_b = csize * ssize_b`.
6. `block_count = vol_size_s / csize` (note comment: field is 64-bit but "old Windows versions
   used only 32-bits", `:5365-5370`); reject 0.
7. `last_block` vs image-truncated `last_block_act` computed from `img_info->size` (`:5380-5388`).
8. MFT record size `mft_rsize_b`: if `mft_rsize_c > 0` it is clusters, else it is
   `-log2(size)` (`:5390-5397`); reject 0 or not multiple of 512. Same log2 handling for
   `idx_rsize_b` (`:5409-5428`).
9. `root_mft_addr = mft_clust * csize_b`; reject if `mft_clust > last_block` (`:5430-5440`).
10. **Set the vtable pointers** *before* any further internal reads (`:5442-5463`):
    `inode_walk=ntfs_inode_walk`, `block_walk=ntfs_block_walk`,
    `block_getflags=ntfs_block_getflags`, `file_add_meta=ntfs_inode_lookup`,
    `dir_open_meta=ntfs_dir_open_meta`, `load_attrs=ntfs_load_attrs`, `fsstat`, `istat`, `close`,
    `name_cmp=ntfs_name_cmp`, `fread_owner_sid`, journal fns. Lesson for Rust: make the object
    usable as soon as boot validation passes, since loading $MFT itself goes through the public
    API.
11. Bootstrap $MFT: open `$MFT` (inode `NTFS_MFT_MFT`) via `tsk_fs_file_open_meta`, cache its
    `$DATA` attribute as `ntfs->mft_data` (`:5484-5508`); compute
    `inum_count = mft_data->size / mft_rsize_b + 1` ("adding 1 ... to account for Orphans
    directory", `:5510-5512`).
12. Volume serial → `fs_id` (8 bytes, `:5517-5520`); `ntfs_load_ver()` (`:5523`, version from
    $Volume); `ntfs_load_bmap()` (`:5532`); optionally `ntfs_load_secure()` ($Secure/SID data,
    `:5543`).

TSK calls the cluster bitmap `$Bitmap` (MFT entry `NTFS_MFT_BMAP`, `ntfs.c:3275`); the internal
cache field is `NTFS_INFO.bmap` — there is no `$MMAP`, that naming does not exist in TSK.

### 2.2 MFT record reading + fixup application — `ntfs_dinode_lookup`

`ntfs.c:144-468` ("Read an MFT entry and save it in raw form ... NOTE: This will remove the
update sequence integrity checks"). This is the single function that does record location, read,
and fixup:

- If `ntfs->mft_data` is not yet cached, it "cheats" and computes
  `mftaddr_b = root_mft_addr + mftnum * mft_rsize_b` (only allowed for low entry numbers,
  `a_mftnum > NTFS_LAST_DEFAULT_INO` rejected, `:194-210`).
- Otherwise it walks the cached `$MFT $DATA` runlist to find which run contains byte offset
  `mftnum * mft_rsize_b`, with overflow checks on `len * csize_b` (`:230-290`), and handles the
  **record-crosses-run-boundary case** (512-byte clusters): if `run_len < offset + mft_rsize_b`
  it reads in two parts from `data_run->next->addr` (`:255-277`, `:304-334`).
- **Fixup (update sequence) application** `:370-465`: locate `ntfs_upd` at `mft->upd_off`;
  `sig_seq = upd_val`; bounds-check `upd_cnt` against `mft_rsize_b`
  (`(upd_cnt-1)*NTFS_UPDATE_SEQ_STRIDE > mft_rsize_b` fails, `:380-389`; plus wrap check
  `upd_cnt == 0 || upd_cnt > mft_rsize_b/2+1`, `:393-403`); then for each 512-byte stride
  `i*NTFS_UPDATE_SEQ_STRIDE - 2`: verify the trailing 2 bytes equal `sig_seq`, else return
  `TSK_COR` with "Incorrect update sequence value in MFT entry ... This is typically because of
  a corrupted entry" (`:437-451`); then overwrite those 2 bytes with the saved replacement pair
  (`*old_val++ = *new_val++; *old_val = *new_val;` `:463-464`).
- The pre-fixup magic check (`FILE`/`BAAD`/`ZERO`) is deliberately `#if 0`'d out
  (`:354-369`) — "even Windows XP doesn't care if entries have an invalid entry, so this is no
  longer checked. The update sequence check should find corrupt entries". **Copy this
  decision**: rely on the USN fixup as the corruption test, not on the `FILE` signature.
- There is **no separate `ntfs_dinode_load`**; the loader pair is `ntfs_dinode_lookup` (raw
  record + fixup) and `ntfs_dinode_copy` (record → `TSK_FS_META`, below). In older TSK versions
  the loader was named `ntfs_dinode_load`; this clone does not contain that name.

### 2.3 Attribute iteration — `ntfs_proc_attrseq` / `ntfs_proc_attrlist` / `ntfs_attrname_lookup`

- `ntfs_proc_attrseq` (`ntfs.c:1845+`): walks the attribute sequence inside one MFT record from
  `mft->attr_off`, decoding each `ntfs_attr` header (type, len, non-resident flag, name,
  content VCN, id), building `TSK_FS_ATTR` entries via `tsk_fs_attr_set_str`/`set_run`,
  and handling `NTFS_ATYPE_ATTRLIST` by queueing `ntfs_proc_attrlist` (`:2581`), which
  recursively loads attributes stored in other MFT records. Special cases in-tree:
  compressed attribute handling (`ntfs_uncompress_*`, `:859-1289`), sparse runs.
- `ntfs_dinode_copy` (`ntfs.c:2887-3001`) maps the record onto `TSK_FS_META`: `link`, `seq`
  (`:2929-2931`), `NTFS_MFT_DIR` flag → DIR/REG type (`:2934-2937`), and flags:
  `flags = (mft->flags & NTFS_MFT_INUSE) ? TSK_FS_META_FLAG_ALLOC : TSK_FS_META_FLAG_UNALLOC`
  (`:2964-2968`) — the MFT-record in-use bit is *the* deleted-file marker.
- `ntfs_attrname_lookup` (`ntfs.c:3204`) / `ntfs_load_attrdef` (`:3140`): resolve type numbers to
  names using `$AttrDef` (falling back to "?" — unknown types are not an error).

### 2.4 Runlist decoding — `ntfs_make_data_run` (`ntfs.c:597-858`)

Classic variable-size header decoding:

- Loop `while (runlist_offset < runlist_size && NTFS_RUNL_LENSZ(run) != 0)` (`:624`) — a zero
  length-size byte terminates the runlist.
- Length field: `LENSZ` bytes little-endian (`:660-669`); reject `LENSZ > 8` or larger than the
  remaining runlist (`:651-659`); reject `len > fs->block_count` ("Run length is larger than
  file system", `:671-680`); `data_run->offset = file_offset; file_offset += len` (in-file VCN
  continuity, `:682-683`).
- Address field: `OFFSZ` bytes, sign-extended to 64 bits via `if ((int8_t) run->buf[idx-1] < 0)
  … 0xff << (i*8)` (`:702-718`), i.e. the delta is *relative to the previous run* (`prev_addr`).
- Sparse special cases: NT4 offset `-1` == hole → sparse flag ("The NT 4.0 version of NTFS uses
  an offset of -1 to represent a hole", `:726-729`).

### 2.5 $Bitmap and cluster allocation

`ntfs_load_bmap` (`ntfs.c:3257+`): reads MFT entry `NTFS_MFT_BMAP` ($Bitmap), finds its
`$DATA` attribute (loop rejecting `attr_len == 0 || attr_type == 0xffffffff`,
`:3287-3303`), sanity-checks `attr_len` fits in the record (`:3312-3318`), and reads the bitmap
runs into a cache (`bmap`/`bmap_buf` + `bmap_run` per-run cache). `is_clustalloc()`
(`ntfs.c:477+`) answers per-cluster allocated/unallocated and is what `ntfs_block_getflags`
(`:4034`) uses for `blkls`-style walks.

### 2.6 $MFTMirr

- The boot sector field `mftm_clust` is parsed (`tsk/fs/tsk_ntfs.h:77` — `uint8_t
  mftm_clust[8]; /* location of MFT mirror */`) and only *printed* in `ntfs_fsstat`
  (`ntfs.c:4493`) and verbose `ntfs_open` (`:5570`). **TSK's NTFS reader never uses $MFTMirr to
  repair or cross-check $MFT** — it is informational only. (TestDisk does the real MFT/MFTMirr
  repair; see §4.)
- Mirror-aware recovery is instead TestDisk's `repair_MFT` (`src/ntfs_fix.c:53`), which compares
  `max(cluster_size, 4 * mft_record_size)` bytes of $MFT vs $MFTMirr and uses an IO-redirect
  trick to decide which one yields a valid file listing (§4.4).

### 2.7 Deleted-record handling summary

- MFT-level: `NTFS_MFT_INUSE` bit off → `TSK_FS_META_FLAG_UNALLOC` (§2.3).
- Name-level: in `ntfs_proc_idxentry` (`tsk/fs/ntfs_dent.cpp:388+`), an index entry is flagged
  deleted when `a_is_del == 1` (index was reached via a deleted path), or
  `tsk_getu16(a_idxe->strlen) == 0`, or the entry's end extends past the allocated index block:
  `((uintptr_t)a_idxe + tsk_getu16(..., a_idxe->idxlen)) > endaddr_alloc` →
  `fs_name->flags = TSK_FS_NAME_FLAG_UNALLOC` (`ntfs_dent.cpp:583-598`).
- Deleted directories get synthetic "." / ".." entries flagged
  `TSK_FS_NAME_FLAG_UNALLOC` with the sequence-number adjustment:
  *"If the folder was deleted, the MFT entry sequence will have been incremented. File name
  entries are not incremented on delete, so make it one less to be consistent."*
  (`ntfs_dent.cpp:919-925`) — important subtlety when matching names to MFT records.
- `ntfs_dir_open_meta` (`ntfs_dent.cpp:774+`) reads `$INDEX_ROOT` and, if present, copies the
  whole `$INDEX_ALLOCATION` (bounded by `allocsize`, capped at 128 MiB sanity check,
  `:1040-1044`) into one buffer and iterates `ntfs_idxrec` headers per cluster (`:1102+`),
  applying `ntfs_fix_idxrec` (per-record USN fixup, `:673`).

---

## 3. Sleuth Kit partition layer (`tsk/vs/`)

### 3.1 Structures and vtable

`tsk/vs/tsk_vs.h`:

- `TSK_VS_INFO` (`:65-80`): `{tag, img_info, vstype, is_backup /* "1 if the partition table
  found was a backup" */, offset, block_size, endian, part_list, part_count, close}`. Note how
  small the vs vtable is — partition modules only need `close`; enumeration is a *list*, not a
  walk of callbacks (unlike fs), because partition tables are tiny.
- `TSK_VS_PART_INFO` (`:103-116`): `{prev, next, vs, start, len, desc, table_num, slot_num,
  addr, flags}` with `TSK_VS_PART_FLAG_ALLOC/UNALLOC/META/ALL` (`:93-98`) — META covers the
  table sectors themselves, so mmls can show "Safety Table", "GPT Header", "Partition Table"
  rows; unallocated gaps are synthesized by `tsk_vs_part_unused()`.
- Public APIs: `tsk_vs_open(img, offset, type)` (`:129`), `tsk_vs_part_walk(vs, start, last,
  flags, action, ptr)` (`:140`), `tsk_vs_part_get()` (`:138`).

### 3.2 GPT parsing (`tsk/vs/gpt.c`)

- `gpt_load_table(TSK_VS_INFO*, GPT_LOCATION_ENUM)` (`:25-317`): for the **primary** table it
  reads LBA 0 first and requires the "DOS safety partition": MBR magic `0x55AA` and
  `ptable[0].ptype == GPT_DOS_TYPE` (`:56-96`) — i.e. GPT is only accepted behind a protective
  MBR; then it reads the GPT header at LBA 1, checks `GPT_HEAD_SIG` (`:98-132`), registers META
  partitions for header and table, validates entry size `>= sizeof(gpt_entry)` (`:164-172`),
  `tab_start_lba > max_addr` rejection (`:174-184`), caps `tab_num_ent` at 8192 (`:186-187`),
  and iterates entries skipping `start_lba == 0`, bounds-checking the first two against
  `max_addr` (`:249-264`), converting UTF-16 names.
- **Backup GPT**: `tsk_vs_gpt_open` (`:319-418`): if the primary load fails it retries
  **other sector sizes** (`while (vs->block_size <= 8192) … *= 2`, `:362-375`) — the classic
  4Kn/512e confusion fix — then falls back to the **secondary table** at the last sector
  (`gpt_load_table(SECONDARY_TABLE)` computes `((img_size - offset) / block_size) - 1`,
  `:44-47`), again with the sector-size ladder, setting `vs->is_backup = 1` (`:381-383`).

### 3.3 DOS/MBR parsing (`tsk/vs/dos.c`)

- `dos_load_ext_table` (`:656+`): reads an EBR sector, requires `magic == DOS_MAGIC`
  (`:712`), adds a META partition for the table itself, and for each of the 4 entries computes
  `sect_ext_base + part_start` chaining; **loop detection**: "If we already have a partition with
  this starting address then return an error. This will prevent any more partitions from being
  added but will leave any existing partitions alone." (`:764-784`) — a must-copy guard against
  malicious cyclic EBR chains.
- `tsk_vs_dos_open` (`:1102+`) with a `test` flag so auto-detection can probe without owning
  errors.

### 3.4 mmls enumeration and vs auto-detection

- mmls is a thin `tsk_vs_part_walk` consumer (`tools/vstools/mmls.cpp:291-296`) with flag
  filtering (default `TSK_VS_PART_FLAG_ALL`, `:256-258`) and optional nested-VS recursion for
  extended partitions (`:298-321`).
- `tsk/vs/mm_open.c` `tsk_vs_open()` (`:35+`) autodetect order: DOS (probe mode), BSD, GPT,
  then disambiguation: *"In this case, BSD takes priority because BSD partitions start off
  with the DOS magic value"*, and a DOS-primary + GPT-backup conflict resolves in favor of DOS
  ("Ignoring secondary GPT Partition"), while a DOS table that is exactly the GPT "safety table"
  causes the DOS result to be dropped in favor of GPT. This precedence matrix is directly
  relevant when DiskWizard sees both a damaged MBR and a valid GPT.

---

## 4. TestDisk deep-scan heuristics (`src/`)

### 4.1 The scan driver — `search_part` (`src/godmode.c:535-993`)

- Buffers: two 16-sector reads (`buffer_disk0` at candidate start for boot-sector probing,
  `buffer_disk` for extra sectors) (`:561-562`).
- **Hint queue**: all previously-known partition starts are seeded via `hint_insert` (`:566-
  570`), plus `search_add_hints` (`:387`) for partition-table-derived guesses; on each hit,
  future hints are added at the *end of the found partition*, the end + 1 head, and aligned
  variants (`:893-903`). RAID superblock positions are also seeded as `try_offset_raid`
  (`:866-881`).
- **Location ladder** — `src/next.c:112-227` `search_location_init`/`search_location_update`:
  a set of `{offset, inc}` series replaces the naive "read every sector": for i386 it scans
  C/H/S head 0/1/2 sector 1 per cylinder (classic partition-start positions) *plus* the modern
  1 MiB grid `offset 0, inc 2048*512`; for other archs it is `inc = location_boundary`
  (GPT-friendly). `search_location_update` returns the minimum next offset among all series
  (`:215-227`). This is the single most citable deep-scan trick: **a handful of arithmetic
  progressions covers every plausible partition start at a fraction of the reads**.
- **Per-candidate probe sequence** (`test_nbr` chain, `godmode.c:669-841`): RAID superblock →
  FAT backup boot sector (sector 7 of a head) → exFAT backup (sector 13) → **NTFS backup boot
  sector** (last sector of a head / 2047 of each MiB) → HFS backup → ext2 backup superblock
  (group 3 position, three block sizes) → then full `search_type_2/1/0` (superblocks at +1 KiB,
  +0.5 KiB, offset 0) → `search_type_8/16/64/128/2048` (probes at +4 KiB, +8 KiB, +32 KiB,
  +63.5 KiB, +1 MiB for UFS/ZFS/MD etc.).
- **Candidate validation before insertion** (`godmode.c:861-938`): the found partition is only
  accepted when `disk_car->arch->is_part_known(partition) != 0 && partition->part_size > 1 &&
  partition->part_offset >= min_location` and `pos_fin <= search_location_max` (end inside
  disk); out-of-range candidates go to `list_part_bad`. After acceptance the scan **skips to the
  end of the partition** (`search_location = part_offset + part_size - sector_size`,
  `:904-909`).
- Read errors clamp `search_location` to disk end (`:842-852`).

### 4.2 Signature probing functions (`src/analyse.c`)

The probe chain is "offset class → try every fs validator":

- `search_type_0` (`analyse.c:143-236`): boot-sector-at-offset-0 formats. Each check is a
  signature test + `recover_*` call, e.g. `le16(ntfs_header->marker)==0xAA55 && recover_NTFS(...)`
  (`:196-198`), likewise FAT (`:184`), exFAT (`:187`), ReFS (`:211`), APFS (`:174`), NetWare
  ("Nw_PaRtItIoN"), XFS, FATX, LUKS, MD 1.1 (with `part_offset -= sb1->super_offset*512`
  rewinding, `:215-219`).
- `search_type_1` (`:238-277`): structures at +512 B (BSD disklabel, BeFS, cramfs, LVM2, Sun
  VTOC). `search_type_2` (`:279-309`): +1 KiB (ext2/3/4 `EXT2_SUPER_MAGIC`, HFS, HFS+,
  f2fs). `search_type_8` (`:311-332`, +4 KiB, MD 1.2), `search_type_16` (`:334-359`, +8 KiB,
  UFS/ZFS), `search_type_64` (`:361`), `search_type_128` (`:383`), `search_type_2048`
  (`:422`).
- **Backup-boot-sector probing**: `search_NTFS_backup` (`analyse.c:70-84`) reads the sector at
  the candidate offset and, if `0xAA55` + `recover_NTFS(..., backup=1)` succeeds, *the partition
  start is the backup boot sector location* and `recover_NTFS` rewinds `part_offset` by
  `sb_offset` (below). Same pattern for `search_FAT_backup` (`:129`), `search_exFAT_backup`
  (`:112`), `search_HFS_backup` (`:86`).

### 4.3 NTFS validation and backup-boot recovery — `test_NTFS` / `recover_NTFS` (`src/ntfs.c`)

`test_NTFS` (`ntfs.c:144-220`) rejects unless all of:

```c
if(le16(ntfs_header->marker)!=0xAA55 ||
    le16(ntfs_header->reserved)>0 ||
    ntfs_header->fats>0 ||
    ntfs_header->dir_entries[0]!=0 || ntfs_header->dir_entries[1]!=0 ||
    ntfs_header->sectors[0]!=0 || ntfs_header->sectors[1]!=0 ||
    le16(ntfs_header->fat_length)!=0 || le32(ntfs_header->total_sect)!=0 ||
    memcmp(ntfs_header->system_id,"NTFS",4)!=0 ||
    le64(ntfs_header->sectors_nbr)==0)
  return 1;
```

i.e. boot-sector marker + "all FAT-era fields must be zero" + `system_id == "NTFS"` + non-zero
sector count, then `sectors_per_cluster ∈ {1,2,4,8,16,32,64,128}`. Mismatches vs. disk geometry
(heads, sectors/track, bytes/sector) are **warnings, not errors** (`:162-186`). If a candidate
partition size is already known, `boot_sector_size > partition->part_size` is fatal
(`:188-205`).

`recover_NTFS` (`ntfs.c:94-143`):

```c
part_size = (uint64_t)(le64(ntfs_header->sectors_nbr)+1) * ntfs_sector_size(ntfs_header);
...
if(backup>0) {
  if(partition->part_offset + disk_car->sector_size < part_size) return 1; // can't rewind
  partition->sb_offset = part_size - disk_car->sector_size;   // where the backup boot sector lives
  partition->part_offset -= partition->sb_offset;              // rewind to real start
}
```

and `sb_offset == 0` keeps the label "NTFS found using backup sector, blocksize=%u" branch at
`:137-140`. The "partition size = (sectors_nbr+1) * bytes_per_sector" formula is the anchor for
everything downstream.

### 4.4 `search_NTFS_from_backup` — post-pass (`godmode.c:489-531`)

After the main scan, for every NTFS partition found via its *backup* boot sector
(`sb_offset != 0`), it walks **backwards up to 32 sectors** from the backup location trying
`recover_NTFS(backup=0)` at each rewind (`i=32..1`, `part_offset - i*sector_size`, `:501-511`) to
find the *real* boot sector / partition start; valid hits are inserted as normal partitions.
Citable trick: "found backup → hunt the real start in a small window behind it".

### 4.5 MFT vs $MFTMirr repair — `repair_MFT` (`src/ntfs_fix.c:53-…`)

- Computes `mft_pos` / `mftmirr_pos` from `mft_lcn` / `mftmirr_lcn` (`:80-81`), record size
  (`clusters_per_mft_record > 0` clusters else `1 << -clusters_per_mft_record`, `:82-85`),
  and compares `mftmirr_size_bytes = max(cluster_size, 4 * mft_record_size)` bytes of $MFT vs
  $MFTMirr (`:97-133`).
- If they differ, it decides which copy is good **functionally**: *"Use the internal IO
  redirector built-in TestDisk to redirect read access to the MFT to the MFT backup instead (or
  vice-versa) when listing the NTFS files. If TestDisk can get a file listing, it also knows
  which MFT to use."* (`:159-164`) — `io_redir_add_redir()` swaps the mirror in, `dir_partition_
  ntfs_init()` + `get_dir()` try to produce a directory listing, and whichever variant yields
  the better listing wins (`:165-210`).
- Related but separate: `src/ntfs_fix.c` boot-sector repair (`repair_O_NM` region) and
  `ntfs_adv.c` (advanced NTFS undelete listing, `find_partition` loop at `:586-609` for
  locating the partition that actually contains the MFT). `src/ntfs_udl.c` is the NTFS
  undelete (deleted-file listing) module.

### 4.6 Partition-table rebuild rules

- The user-facing writer is `src/tpartwr.c` `interface_write` (`:40+`) → `disk_car->arch->
  write_part(disk, list_part, ro, verbose)`.
- The **partition-architecture vtable** `arch_fnct_t` (`src/common.h:383-406`) is the trait to
  mirror: `{part_name, read_part, write_part, init_part_order, get_geometry_from_mbr,
  check_part, write_MBR_code, set_prev_status, set_next_status, test_structure, get_part_type,
  set_part_type, init_structure, erase_list_part, get_partition_typename, is_part_known}` —
  MBR (`parti386.c:364-366`), GPT (`partgpt.c`), SUN/MAC/Xbox/none implement it. A *write
  pass* is: order partitions (`init_part_order`), validate structure (`test_structure`), then
  serialize.
- MBR specifics (`parti386.c`): `get_geometry_from_i386mbr` (`:448`) reconstructs CHS geometry
  from the max CHS values seen in the table entries (with a heuristic accepting 32 or
  63 sectors/track with 16/255 heads, `:475-477`); extended partitions are written via
  `write_all_log_i386` (`:159+`) building the EBR chain.

---

## 5. PhotoRec carving signature model (deferred phase; patterns to cite)

PhotoRec lives in the same `src/` tree (`file_*.c` + `filegen.h/filegen.c` + `photorec.c`).

### 5.1 How signatures are declared

- **In code**: each format is a `file_*.c` defining a `file_hint_t` (`filegen.h:51-59`) =
  `{extension, description, max_filesize, recover, enable_by_default,
  register_header_check}` and registering byte signatures with
  `register_header_check(offset, value, length, header_check_fn, file_stat)`
  (`filegen.c:192+`). Limits: `PHOTOREC_MAX_SIG_OFFSET 65535`, `PHOTOREC_MAX_SIG_SIZE 4095`
  (`filegen.h:40-41`).
- **User file `photorec.sig`**: parsed by `src/file_sig.c` (`PHOTOREC_SIG` etc., `:122-124`;
  parse loop `parse_signature_file` `:675+`, per-line `extension offset hex-signature` with
  `#` comments; each line becomes a `signature_t {extension, sig, sig_size, offset}`
  (`:126-134`) and is registered through the same `register_header_check` with the generic
  `header_check_sig` (`:237-256`), which is just `memcmp(&buffer[sig->offset], sig->sig,
  sig->sig_size)`.
- The dispatch structure `file_check_list_t` (`filegen.h:140-145`) indexes by first byte
  (`file_checks[256]`) then by offset — a cheap two-level trie worth copying.

### 5.2 Three concrete validators

- **JPG** (`src/file_jpg.c`): registers only 3 bytes `{0xff,0xd8,0xff}` at offset 0
  (`:2773-2777`); `header_check_jpg` (`:882-940`) then *walks the marker stream*: iterates
  `0xff <marker>` segments computing each segment length from the two length bytes, collecting
  the EXIF date from APP1, validating DHT payloads (`jpg_check_dht`), and **only accepting the
  candidate if it reaches a SOI-terminated chain ending at an SOS (0xda) marker** — checking
  the requirement at three different buffer horizons (blocksize and 512) to survive small read
  windows. `max_filesize` 50 MiB (`:86-93`); full recovery uses a `data_check_jpg` continuation
  validator scanning for EOI.
- **PNG** (`src/file_png.c`): registers 8-byte signatures for PNG/MNG/JNG (`:88-97`);
  `header_check_png` (`:323+`) additionally requires bytes 12-15 to be letters and to read
  `"IHDR"` (`memcmp(&buffer[8+4], "IHDR", 4)`), rejects invalid `png_ihdr` structs via
  `png_check_ihdr`, sets `min_filesize=16`, installs `data_check_png` (a chunk-length walker
  that keeps `calculated_file_size` correct) and `file_check_png` (final size fixup); it also
  suppresses PNG found *inside* another known file (SolidWorks doc) via
  `header_ignored_adv` — i.e. a nested-carve suppression rule.
- **PDF** (`src/file_pdf.c`): registers `"%PDF-1"` at offset 0 (`:539-545`);
  `header_check_pdf` requires `isprint(buffer[6])` (the version digit), then computes a file
  size by scanning for `startxref`/trailer structure (`read_pdf_file`) and **rejects if the
  computed size exceeds `PHOTOREC_MAX_FILE_SIZE`**; if a size can be determined it installs
  `data_check_size` + `file_check_pdf_and_size` (size-terminated carving), else falls back to
  `file_check_pdf` (scan for `%%EOF`); detects Adobe Illustrator variant via
  `td_memmem(buffer, …, "<</Illustrator ", 15)` and renames the extension to `.ai`.

**Pattern to cite for our deferred carver:** signature match is only the *entry ticket*; a
validator must (a) parse enough structure to bound the file (length fields, marker walk, or
trailer scan), (b) enforce a `max_filesize`, (c) optionally supply a streaming continuation check
(`data_check`) and a final check (`file_check`), and (d) prefer suppressing signatures that can
appear inside other formats. The `header_check` contract itself is
`int (*)(buffer, buffer_size, safe_header_only, current_recovery, new_recovery)` returning
1=claim (`filegen.h:114-117`) — a claimed candidate initializes `file_recovery_new`
(`filegen.h:83-106`), which carries `min_filesize`, `calculated_file_size`, `offset_ok/error`
(the incremental good/bad cursor used when data is damaged) and the function pointers.

---

## 6. Cluster/sector-size assumptions and geometry

### Sleuth Kit

- `TSK_FS_INFO.dev_bsize` — "Size of device block (typically always 512)" (`tsk_fs.h:972`);
  the image layer exposes `img_info->sector_size` and every `*_open` rejects
  `sector_size == 0` (e.g. `ntfs.c:5265`, `gpt.c:326`).
- NTFS-specific: sector size must be a non-zero multiple of 512; cluster size is
  `csize (1..128, power of two) * ssize_b`; MFT record size is 512-aligned (`ntfs.c:5332-5428`);
  update-sequence stride is fixed at 512 (`NTFS_UPDATE_SEQ_STRIDE`, fixup loop `ntfs.c:420-423`).
- GPT module **does not trust the reported sector size**: retries 512→8192 when the primary
  header fails (`gpt.c:362-375`) — 4Kn disks handled by retry ladder, not by heuristics from
  the header.
- `TSK_FS_INFO.block_pre_size/block_post_size` exist for RAW CD images with per-sector padding
  (`tsk_fs.h:974-979`) — an acknowledgment that "LBA * 512" is not always the byte address.

### TestDisk / PhotoRec

- `DEFAULT_SECTOR_SIZE` is assumed 512 everywhere in probe code (e.g. `search_NTFS_backup`
  reads exactly `DEFAULT_SECTOR_SIZE`, `analyse.c:72`; backup boot sector assumed at
  `part_size - sector_size`).
- `src/geometry.c` is the CHS-geometry module: `set_cylinders_from_size_up` (`:43-48`),
  `change_sector_size` allowing `{1, 256, 512, 1024, 1536, 2048, 4096, 8192}` (`:50-72`), and
  `change_geometry_cli` parsing `C,H,S,N` overrides, then calling `autoset_unit()` which
  realigns the "location boundary". Deep-scan uses CHS *only* to enumerate plausible partition
  starts (head/sector positions via `offset2CHS_inline`, `godmode.c:590`); the actual probe is
  LBA-byte-based. MBR geometry is reconstructed from table entries
  (`get_geometry_from_i386mbr`, `parti386.c:448-477`).
- The 1 MiB / 2048-sector alignment convention is hard-coded in both the i386 ladder
  (`search_location%(2048*512)==0`, `godmode.c:657`) and the ext2 backup-superblock offsets.

---

## 7. Design decisions worth copying into Rust (summary)

1. **Layering**: `ImageReader` (bytes) → `VolumeSystem` (byte ranges) → `FileSystem` (opened at
   an offset, not a device). TSK's `tsk_fs_open_vol(part_info)` / `tsk_fs_open_img(img, offset)`
   pair (`tsk_fs.h:1061-1072`) means an fs never knows what a partition is. Mirror as separate
   crates/modules with the fs taking `&dyn ImageReader` + `offset`.
2. **The vtable-as-trait**: TSK's `TSK_FS_INFO` function-pointer block (§1.1) maps directly to
   `trait FileSystem` with `inode_walk`, `block_walk`, `file_add_meta`, `dir_open_meta`,
   `load_attrs`, `get_default_attr_type`, `close` (Drop in Rust), plus optional journal/SID
   methods via default impls. TestDisk's `arch_fnct_t` (§4.6) is the same idea at the partition
   layer.
3. **Callback streaming with a tri-state return** (`TSK_WALK_CONT/STOP/ERROR`) for every walk;
   in Rust prefer `Iterator` or `FnMut(...) -> ControlFlow` so cancellation is free.
4. **Name/meta duality**: separate allocation states for directory entries and MFT records, a
   `Option<name> × Option<meta>` file handle, and an orphan-file concept
   (`list_inum_named` + virtual `$OrphanFiles`) — recovery engines must enumerate deleted names
   *and* unlinked MFT records independently, then join.
5. **Validation discipline**: every parse function validates bounds before reading (TSK's
   fixup bounds checks §2.2; runlist `LENSZ/OFFSZ > 8` checks §2.4; TestDisk's `test_NTFS`
   zeroed-FAT-fields rule §4.3). This is the correct posture for a recovery tool reading
   hostile/corrupt data, and it is what makes the C code Frama-C-annotatable (TestDisk) and
   fuzzable in Rust.
