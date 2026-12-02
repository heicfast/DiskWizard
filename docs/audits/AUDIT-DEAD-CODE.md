> HISTORICAL — archived by the wiring-stable-release session (2026-12-02) from `worklog/AUDIT-DEAD-CODE.md`.
> Point-in-time dead/duplicate-code audit (tree f2df3d5); its removals are already applied (e.g. ui/src-tauri gone, core SessionStore dropped).
> Content below is the point-in-time record, unmodified; file:line citations pin the tree of that day.

# AUDIT-DEAD-CODE — dead & duplicate code audit (Agent C)

- **Scope:** every crate (`diskwizard-core`, `diskwizard-ipc`, `diskwizard-testkit`, `src-tauri`/diskwizard-app, `ui/src-tauri`/recovery-wizard-ui), fuzz targets, tests, scripts, workflows, root configs, docs references.
- **HEAD:** `f2df3d5` (branch `main`, clean tree; parent `49d18b4` = T15 UI connector→IPC bridge).
- **Method:** every "unused" claim below is backed by an rg search over all `*.rs` (or `*.ts/tsx` for the UI) with tests included, and the match list shown/counted; "duplicate" claims quote both sides with file:line and a similarity note; "dead branch" claims state the condition and why it can/cannot hold. Commands were run from repo root; `rg` = ripgrep over tracked sources. `cargo tree` / `cargo check` run with `source ~/.cargo/env`. Windows-only code (`cfg(windows)`) was verified by reference search only (Linux sandbox — honest limitation; Windows CI run IDs are the runtime proof, per the session-7 sandbox note).
- **Date:** 2026-12-01. Research + writing only — no product code changed.

## Summary table

| # | Candidate | Location | Evidence type | Risk if removed |
|---|-----------|----------|---------------|-----------------|
| A1 | 5 MFT record constants | `ntfs/mod.rs:26-30` | rg: zero refs (BITMAP_RECORD excluded, it is used) | none |
| A2 | `sequence_of()` | `ntfs/mod.rs:39` | rg: zero refs | none |
| A3 | `make_reference()` | `ntfs/mod.rs:43` | rg: test-only (mft.rs:197) | none (test tweak) |
| A12 | `Attribute::name_is()` | `ntfs/attribute.rs:64` | rg: zero refs | none |
| A18 | `CORRUPT_MAGIC`, `ATTR_ATTRIBUTE_LIST`, `ATTR_VOLUME_NAME/INFORMATION`, `ATTR_INDEX_ROOT/ALLOCATION` | `record.rs:14`, `attribute.rs:9-15` | rg: zero refs | none |
| B1 | `b.checked_add(0)` | `recover/mod.rs:157-159` | arithmetic invariant (u64 + 0 never overflows) | none |
| B8 | `scan_failed(message)` dead param + `let _ = message;` | `ipc/state.rs:888-902` | quoted code | none (or wire into FailureInfo) |
| D1 | `diskwizard-core` dep of src-tauri | `src-tauri/Cargo.toml` | rg: zero refs in src-tauri/src | none |
| D2 | `Win32_System_Threading` + `Win32_Security` features (core) | `core/Cargo.toml` | rg: zero refs | low — verify on Windows CI |
| D3 | `Win32_System_Ioctl` + `Win32_Foundation` features (ipc) | `ipc/Cargo.toml` | rg: zero refs | low — verify on Windows CI |
| A14 | `SessionStore` (+ core's `rusqlite`, `uuid`, `serde_json`, `Error::Session`) | `session/mod.rs` | rg: own tests + seeded_image.rs only; ipc uses JSON `.rsf` instead | **[MAJOR] decision** |
| A6/A7 | `runlist::physical_offset` + `total_clusters` | `runlist.rs:104-136` | rg: module-internal + tests only | decision (deep-scan primitive?) |
| A5 | `classify::sniff` | `classify/mod.rs:27` | rg: own tests only; ROADMAP documents it | decision (carving placeholder) |
| A13 | `parse_attr_list` + `AttrListEntry` | `mft.rs:24-66` | rg: own tests only; ROADMAP item 4 | decision (documented next step) |
| A20 | `_overlapped_shape_note` + `OVERLAPPED` import | `device/raw.rs:282-285,32` | `#[allow(dead_code)]` + ROADMAP item 5 cites it | decision (design note) |
| C12 | `ui/src/connector/tauri/not-implemented.ts` | whole file | rg: zero imports anywhere in ui | none (UI tree) |
| E1 | root `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `tsconfig.node.json` | repo root | `./package.json` and `src/` do not exist at root | none (verify no external tooling) |
| E5 | `AGENTS.md` | root | 7/7 checked references stale | rewrite decision |
| E6 | `ui/.github/workflows/*` (4 files) | `ui/.github/` | nested `.github` never executes for this repo | decision |
| E7 | `scripts/dev/gen-*.sh` (4 scripts) | `scripts/dev/` | would overwrite evolved files with stale snapshots | archive decision |
| E9 | `ui/src-tauri` old shell (+ its 3 commands) | `ui/src-tauri/` | reachability evidence below | **[MAJOR] decision** |
| E10 | ~~`branches: ain]` push filters~~ REFUTED (display artifact; bytes are `[main]`, verified by od on working tree + committed blobs) | `.github/workflows/*` | refutation above | none |

---

## A. Dead symbols (rg evidence)

Notation: "zero refs" = rg over all `*.rs` in the repo (tests included, fuzz excluded where noted) returns only the definition site(s) listed.

### A1. Unused MFT record-number constants — SAFE REMOVE
`crates/diskwizard-core/src/ntfs/mod.rs:26-30`:
```rust
pub const MFT_RECORD: u64 = 0;
pub const MFTMIRR_RECORD: u64 = 1;
pub const LOGFILE_RECORD: u64 = 2;
pub const VOLUME_RECORD: u64 = 3;
pub const ATTRDEF_RECORD: u64 = 4;
pub const BITMAP_RECORD: u64 = 6;
```
rg `MFTMIRR_RECORD|LOGFILE_RECORD|VOLUME_RECORD|ATTRDEF_RECORD|MFT_RECORD|BITMAP_RECORD` → matches only at `ntfs/mod.rs:26-31` (definitions) **plus** `ntfs/bitmap.rs:5,19` for `BITMAP_RECORD` (`.read_record_with_mirr(..., BITMAP_RECORD, ...)`). So **five of six constants have zero references anywhere, tests included**. The MFT reader addresses record 0 via `boot.mft_lcn * cs` (mft.rs:106) and the mirror via `boot.mftmirr_lcn` (mft.rs:114) — the constants are never consulted. Keep `BITMAP_RECORD`; remove lines 26-30.

### A2. `sequence_of()` — SAFE REMOVE
`ntfs/mod.rs:39-41`. rg `sequence_of` → single match (the definition). `record_number()` (line 35) IS used (scan/mod.rs:280 + mft.rs:203 test) and stays. The decoder never needs the sequence half of a reference — `FileNode.sequence` comes from the record header instead (scan/mod.rs:279).

### A3. `make_reference()` — SAFE REMOVE (one test line to inline)
`ntfs/mod.rs:43-45`. rg `make_reference` → two matches: the definition and `mft.rs:197` inside `#[cfg(test)] mod tests` (`attr_list_entries_decode_and_bounded`). Zero non-test callers. Inline `9 | (1u64 << 48)` in that test and delete.

### A4–A11. Pointer claims REFUTED (verified alive)
- **`error::Error::parse`** — rg `Error::parse` → 70+ call sites across core/ipc/testkit (take/boot/record/attribute/mft/bitmap/recover/partitions/device/dw-e2e). Fully alive.
- **`recover::read_data`** — callers: `recover/mod.rs:155` (inside `recover_file`) and `ipc/results.rs:511` (preview). The `pub` from 49d18b4-era is used cross-crate; justified.
- **`ntfs::NtfsVolume::read_record`** — caller `recover/mod.rs:83`. Alive.
- **`record::parse_header`** — callers: recover:85, scan:145, scan:184, mft:80, bitmap:21, record:81 (apply_fixup), fuzz_mft_record.rs:11. Alive.
- **`scan::PROGRESS_INTERVAL_RECORDS`** — used at scan/mod.rs:165. Alive.
- **`device::AlignedBuf`** — used by `device/raw.rs:43,87` (prod, Windows) + its own test (device/mod.rs:211). Alive.
- **`device::list_devices`** — used by `ipc/state.rs:57`. Alive.
- **`device::enumerate_physical_drives`** — used by `device::list_devices` (device/mod.rs:197). Alive (see B10 for a design note on its 0..32 probe loop).

### A5. `classify::sniff` — DECISION (documented deferred placeholder)
`classify/mod.rs:27-41`. rg `sniff` → matches only at the definition and its own unit test (classify/mod.rs:51,54). No prod caller; carving is deferred. **But** `docs/ROADMAP.md:70-73` explicitly documents it: "Carving — only a placeholder signature registry exists (`classify::sniff`: png/jpeg/pdf/zip magic). Full carving ... is deferred." This is a deliberate placeholder, not accidental dead code. Decision item F-D3.

### A6/A7. `runlist::physical_offset` + `total_clusters` — DECISION
`runlist.rs:104-107` (`total_clusters`) and `runlist.rs:111-136` (`physical_offset`). rg `physical_offset|total_clusters` (rust, tests included, fuzz excluded) → every hit is inside `runlist.rs` itself: `physical_offset` is called only from the module's own tests (lines 175, 182-188); `total_clusters` only from `physical_offset` (line 116) and its own test (line 154). **No non-test caller outside the module.** The recovery reader does NOT use them — `recover/mod.rs:111-133` iterates runs directly (`for run in runs { ... lcn * cs ... }`). These are the VCN→LCN mapping primitive presumably intended for the deferred deep scan. Decision item F-D2.

### A12. `Attribute::name_is()` — SAFE REMOVE
`ntfs/attribute.rs:64-66`. rg `name_is` → single match (the definition). Everything checks named-ness via `is_unnamed()` (attribute.rs:61; used at mft.rs:84, scan:231, bitmap:37, recover:92).

### A13. `parse_attr_list` / `AttrListEntry` — DECISION (documented roadmap API)
`mft.rs:24-66`. rg `parse_attr_list|AttrListEntry|attr_list` → matches only in mft.rs: definitions (24, 31) + construction (51) + `#[cfg(test)]` tests (189, 199, 205, 209). No prod caller; `node_from_record` drops extension records before ever parsing an $ATTRIBUTE_LIST (scan/mod.rs:185-188). The module doc (mft.rs:10-13) and `docs/ROADMAP.md:55-58` (item 4, "$ATTRIBUTE_LIST following. Entry parsing is implemented and unit tested") make this an explicitly staged API. Recommendation: keep (roadmap item 4 is its direct consumer), but it is dead-in-prod today. Decision item F-D4.

### A14. `session::SessionStore` — **[MAJOR] DECISION**
`session/mod.rs` (whole module, 146 lines). rg `SessionStore` → matches only in: `session/mod.rs:11,29` (definition/impl), own tests (`session/mod.rs:178,185`), and `tests/seeded_image.rs:246,250,256`. **The ipc bridge never touches it** — sessions in the product are JSON `.rsf` files: `AppState::save_session/list_sessions/load_session/get_session_meta` (ipc/state.rs:411-547) serialize `SessionFile` with `serde_json`. So the SQLite store is dead-in-prod while an alternative implementation ships. Compounding evidence: `docs/ROADMAP.md:20-21` claims "SQLite session store (WAL, checkpoints, resume)" is implemented today — inaccurate for the product path; `worklog/BUILD-PLAN.md:85-86,113` also specify rusqlite/WAL for results/sessions. If removed: core drops `rusqlite`, `uuid`, and (see D) `serde_json`, plus `Error::Session(#[from] rusqlite::Error)` (error.rs:22) and the seeded_image.rs session test; docs need the truth pass. If kept: ROADMAP item 3 (deep scan "checkpointed in the session store") needs wiring it into ipc. Decision item F-D1.

### A15. Dead constants (zero refs) — SAFE REMOVE
rg over each name, all `*.rs`, tests included:
- `record.rs:14` `CORRUPT_MAGIC` → only its definition. (Never compared; "BAAD" is never sniffed.)
- `attribute.rs:9` `ATTR_ATTRIBUTE_LIST` (0x20) → only its definition. (Note the irony: `parse_attr_list` decodes the attribute type raw and never uses this constant.)
- `attribute.rs:11` `ATTR_VOLUME_NAME` (0x60), `:12` `ATTR_VOLUME_INFORMATION` (0x70), `:14` `ATTR_INDEX_ROOT` (0x90), `:15` `ATTR_INDEX_ALLOCATION` (0xA0) → definitions only. (scan/mod.rs imports only `ATTR_DATA`, `ATTR_FILE_NAME`, `ATTR_STANDARD_INFORMATION`.)

### A16. Test-only pub constants — SAFE TIDY
- `partitions.rs:18` `MBR_NTFS_OR_IFS` → only `partitions.rs:258` (test). Prod never branches on 0x07 — the boot probe is authoritative (per the constant's own doc comment).
- `partitions.rs:23` `GPT_BASIC_DATA` → only `partitions.rs:327` (test assertion).
Move both into `mod tests` (prod code compares against the all-zero GUID string at partitions.rs:140, not this constant).

### A17. Dead patterns (one-liners) — SAFE REMOVE
- `partitions.rs:78` `let status = sector[base];` … `partitions.rs:96` `let _ = status;` — byte read then explicitly discarded; delete both lines.
- `testkit/src/lib.rs:297-299` `for (i, runs) in ... .enumerate() { ... let _ = i; }` — index never used; drop `.enumerate()` and the `let _ = i;`.
- `ipc/results.rs:921` `// lock_compat: placeholder module reference removed below.` — dangling comment, nothing below it.
- `ipc/state.rs:899` `let _ = message;` inside `scan_failed` — the failure message parameter is dead-on-arrival (see B8).

---

## B. Dead branches (each traced, kept-or-killed stated)

### B1. `b.checked_add(0)` — DEAD BRANCH, SAFE FIX
`recover/mod.rs:153-160`:
```rust
let (bytes, sha) = {
    let mut tmp = std::fs::File::create(&tmp_path)?;
    let (b, s) = read_data(volume, node, &mut tmp)?;
    tmp.flush()?;
    b.checked_add(0)
        .map(|_| (b, s))
        .ok_or_else(|| Error::parse("size overflow", 0))?
};
```
**Condition that can never hold:** `u64::checked_add(0)` returns `Some(b)` for every `b: u64` — adding zero cannot overflow. The `ok_or_else` branch ("size overflow") is unreachable under all inputs; the `map(|_| ...)` discards the computed sum anyway. This is dead code dressed as an overflow guard. Replace the block tail with `?; (b, s)` (i.e. `let (b, s) = read_data(...)?; tmp.flush()?;`).

### B2. `node_from_record` `!hdr.is_directory && runs.is_none() && resident.is_none()` — NOT DEAD (traced)
`scan/mod.rs:256-258`. Trace for deleted non-directories: `runs` is `decode(...).ok()` (scan/mod.rs:238-241) — a deleted file whose runlist fails to decode yields `runs == None`, `resident == None` (no $DATA resident arm matched), `hdr.is_directory == false` → the branch fires and the record is correctly dropped as nothing-to-show (counted unused/corrupt at scan/mod.rs:145-157). Metadata records with only typed attributes (e.g. $Bitmap via 0xB0) also reach it. The directory exemption (`!hdr.is_directory` guard) keeps empty directories listable while non-directories still need a $DATA description. Introduced with the engine in d95ad5f; untouched by 49d18b4. **Reachable and load-bearing — keep.**

### B3. `$MFT $DATA is resident — unsupported` refusal — NOT DEAD (defensive)
`mft.rs:92-94`. By NTFS on-disk invariant $MFT's own $DATA is always non-resident (it must describe its own extents; a resident $DATA could never hold the MFT — PLATFORM-DOCS.md §3, REF-NTFS-DEEP.md). On well-formed volumes the branch never holds — but `attribute::iterate` will happily decode a resident 0x80 header on corrupt/forged/fuzzed input, so the branch is a reachable defensive rejection (fail-closed, never misparse). **Keep.**

### B4. `ClusterBitmap::load` early-continue branches — NOT DEAD
`bitmap.rs:45-47` (`if filled >= needed { break; }`): reachable whenever $Bitmap's runs cover more bytes than `needed` (real volumes round the bitmap up to cluster size). `bitmap.rs:56` (`None => {}` sparse arm): reachable for sparse $Bitmap runs — bits stay zero. Both reachable and correct. **Keep.**

### B5. attr-list entry bounds branches — NOT DEAD (but see A13)
`mft.rs:39-47` — all three error arms are exercised by the unit test at mft.rs:189-209 (`entry_len < 0x1A` → err at 205 via short slice, bad length → err at 209, name-overrun arm present). Reachable. The whole function is prod-dead per A13, though.

### B6. `get_result_tree` third mode — HONEST-EMPTY, NOT DEAD
`ipc/results.rs:351-360`: `"path" | "type"` are real; any other mode (the contract's raw-origin mode) returns an empty `TreePage` with the comment "Raw-origin nodes come from the deep scan (deferred — the honest state today is an empty page, never fabricated entries)." Verified: no `raw` string handling exists in ipc (rg `"raw"` → only classify's extension list and dw-e2e). This is a deliberate typed empty state, **not** dead code. Keep.

### B7. dw-e2e `is_image` — NOT DEAD
`dw-e2e.rs:396` `let is_image = !device.starts_with(r"\\.\");` used at 483 and 535 to pass `Some(Path::new(&device))` (source-overlap guard) for image devices, `None` for raw Windows devices. On Linux it is constant-true — honest, since Linux only supports image devices here; on Windows both arms are driven by the phase-1/2/3 scripts. **Keep.**

### B8. `scan_failed(message)` — dead parameter, swallowed diagnostic
`ipc/state.rs:888-902`:
```rust
fn scan_failed(job: &Arc<ScanJobHandle>, message: &str) {
    ...
    job.set_status("failed");
    let mut p = lock(&job.progress).expect("job lock");
    let _ = message;
    p.current_path = None;
    ...
}
```
`message` is constructed by both callers (`format!("cannot open NTFS volume: {e}")` state.rs:787, `"MFT walk failed: {e}"` state.rs:847) and then explicitly discarded at :899. `FailureInfo` (dto.rs:98-103) carries only `code` ("unknown") + `reason_key` — **the actual failure reason never reaches the UI.** Either wire `message` into the DTO (recommended; it changes no engine behavior) or drop the parameter. Related dead strings: both caller sites build a String that is guaranteed discarded.

### B9. Dead error-branch note — `friendly`/`kind_of` cfg-gating
`ipc/state.rs:101-112`: both `#[cfg(windows)]`-gated "used by the Windows enumeration below" — correct gating, not dead on the target matrix (non-Windows keeps the build warning-free). Keep.

### B10. `enumerate_physical_drives` 0..32 probe loop — design note, NOT dead
`raw.rs:266-276`: blind `\\.\PhysicalDrive0..=31` open probe, failures logged at debug. It is the only enumeration mechanism and is documented as such ("a real enumeration; drives we cannot open are skipped"). Not dead code; two honest limitations worth a production-plan line: (a) drives ≥ 32 are invisible, (b) it opens each device fully (geometry IOCTLs) just to build descriptors — see C3 for the double-open cost this causes.

---

## C. Duplicate code (side-by-side)

### C1. `enumerate_physical()` vs `register_image()` — same volume-probe engine, two copies [MAJOR]
`ipc/state.rs:62-86` vs `ipc/state.rs:158-182`. Side by side (left = enumerate_physical, right = register_image):

```rust
// state.rs:62-71 (enumerate_physical)              // state.rs:158-167 (register_image)
if partitions::probe_ntfs(&*dev, 0) {               if partitions::probe_ntfs(&*dev, 0) {
    volumes.push(RegisteredVolume {                     volumes.push(RegisteredVolume {
        id: format!("{}:volume-0", d.id),                   id: format!("{id}:volume-0"),
        partition_index: None,                               partition_index: None,
        offset: 0,                                           offset: 0,
        size: d.size,                                        size: dev.size(),
        label: format!("{} (whole disk)", friendly(&d.path)),   label: "Disk image volume".into(),
        fs: "ntfs".into(),                                   fs: "ntfs".into(),
        used: volume_used_bytes(&dev, 0, d.size),             used: volume_used_bytes(&dev, 0, dev.size()),
    });                                                  });
} else if let Ok(parts) =                            } else if let Ok(parts) =
    partitions::parse_partitions(&*dev)                  partitions::parse_partitions(&*dev)
        .and_then(|p| partitions::with_ntfs_probes(          .and_then(|p| partitions::with_ntfs_probes(
            &*dev, p))                                        &*dev, p))
{                                                    {
    for p in parts.iter().filter(|p| p.ntfs) {           for p in parts.iter().filter(|p| p.ntfs) {
        volumes.push(RegisteredVolume {                       volumes.push(RegisteredVolume {
            id: format!("{}:volume-{}", d.id, p.index),            id: format!("{id}:volume-{}", p.index),
            partition_index: Some(p.index),                       partition_index: Some(p.index),
            offset: p.offset_bytes,                               offset: p.offset_bytes,
            size: p.size_bytes,                                   size: p.size_bytes,
            label: format!(                                       label: format!(
                "{} partition {}",                                    "Disk image partition {}",
                friendly(&d.path), p.index + 1),                       p.index + 1),
            fs: "ntfs".into(),                                     fs: "ntfs".into(),
            used: volume_used_bytes(                               used: volume_used_bytes(
                &dev, p.offset_bytes, p.size_bytes),                  &dev, p.offset_bytes, p.size_bytes),
        });                                                    });
    }                                                        }
}                                                        }
```
**Similarity: ~90% line-for-line.** Only the label strings, id prefix, and size source differ (`d.size` vs `dev.size()`, and `sector: d.sector_size` vs hardcoded `sector: 512` at state.rs:92/188 — itself a latent inconsistency for 4Kn images). Both then wrap in a `RegisteredDevice`. Extract `fn ntfs_volumes_for(dev, id, whole_label, part_label) -> Vec<RegisteredVolume>`.

### C2. The same pattern twice more in dw-e2e — 4 copies total in the tree
`testkit/src/bin/dw-e2e.rs:52-56` (`resolve_volume`) and `dw-e2e.rs:280-284` (`run_plan`):
```rust
// resolve_volume                                     // run_plan
if partitions::probe_ntfs(&*dev, 0) {                 let whole_ntfs = partitions::probe_ntfs(&*dev, 0);
    return Ok((dev, None));                           if !whole_ntfs {
}                                                         parts = partitions::parse_partitions(&*dev)
let parts = partitions::parse_partitions(&*dev)?;              .and_then(|p| partitions::with_ntfs_probes(&*dev, p))...
let parts = partitions::with_ntfs_probes(&*dev, parts)?;
```
Combined with C1 that is **four implementations** of "whole-device NTFS probe → else parse partitions + probe". A core-level `resolve_ntfs_layout(device) -> WholeDisk | Vec<Partition>` would collapse all four.

### C3. Device double-open: `list_devices()` opens every drive, then ipc re-opens every drive
- Core: `device/mod.rs:194-203` `list_devices()` → `raw::enumerate_physical_drives()` (raw.rs:266-276) → `RawDevice::open(&path)` (CreateFileW + 2 geometry IOCTLs) per drive, clones the descriptor, **drops the device** (CloseHandle in Drop, raw.rs:255-262).
- IPC: `state.rs:57-59` then re-opens each: `RawDevice::open(&d.path)` — a second CreateFileW + IOCTL pair per physical drive.
- And it happens on **every** UI `listDevices`/`getDeviceInfo`/`refreshDevices`: `refresh_devices_if_needed` (state.rs:308-312) unconditionally calls `refresh_devices()` (state.rs:199-206) on each call.
Net: **2 opens per drive per device-list call.** Not a correctness bug (read-only handles), but a real cost + churn. Fix directions: return open `Arc<RawDevice>`s from the enumeration, or cache descriptors.

### C4. Two "reveal in explorer" implementations — [MAJOR]
Left `ui/src-tauri/src/commands/system.rs:14-40` (`reveal_in_explorer`, old shell), right `crates/diskwizard-ipc/src/state.rs:1013-1029` (`open_path`, product bridge):
```rust
#[tauri::command]                                     pub fn open_path(path: &str) -> IpcResult<()> {
pub fn reveal_in_explorer(path: String) -> Result<(), String> {   #[cfg(windows)]
    ...                                                   std::process::Command::new("explorer")
    #[cfg(target_os = "windows")]                              .arg(path)
    {                                                           .spawn()
        if p.is_dir() {                                          .map_err(...)?;
            std::process::Command::new("explorer")           Ok(())
                .arg(&path).spawn()...;                  }
        } else {                                          #[cfg(not(windows))]
            std::process::Command::new("explorer")            Err(IpcError::not_available(
                .arg(format!("/select,{path}")).spawn()...;        "openPath is a Windows-shell capability"))
        }                                                  }
    }
}
```
Both spawn `explorer`; the **old-shell version is strictly richer** (file → `/select,` highlighting; existence pre-check; per-OS error strings). The product path (ipc `open_path`) lacks `/select` — evidence the better implementation lives in the shell the product no longer builds (see E9). If the old shell is removed, port the `/select` behavior into ipc `open_path`; if it is kept, delete one of the two.

### C5. Destination probing duplicated across layers
`ipc/results.rs:630-639` (`validate_destination_real`) vs `src-tauri/src/commands.rs:400-420` (`validate_destination`), side by side:
```rust
// ipc/results.rs:631-637                              // src-tauri/src/commands.rs:401-420
let dest = Path::new(destination);                     let dest = std::path::Path::new(&path);
std::fs::create_dir_all(dest)                          if std::fs::create_dir_all(dest).is_err() {
    .map_err(|_| IpcError::new(                            ... "errors.destinationInvalid" ...
        "destination-invalid", "destination path cannot be created"))?;     }
let probe = dest.join(format!(".dw-probe-{}",          let probe = dest.join(format!(
    std::process::id()));                                 ".dw-probe-{}", std::process::id()));
std::fs::write(&probe, b"probe")                        if std::fs::write(&probe, b"probe").is_err() {
    .map_err(|_| IpcError::new(                            ... "errors.destinationUnwritable" ...
        "destination-unwritable", "destination is not writable"))?;       }
let _ = std::fs::remove_file(&probe);                  let _ = std::fs::remove_file(&probe);
```
**Near-verbatim duplication** (same probe filename `.dw-probe-{pid}`, same byte payload, same sequence) — the Tauri command re-implements the bridge's validation inline instead of delegating (contrast: every other command in commands.rs delegates via `ipr(...)`). The Tauri layer adds the free-space arm (`commands.rs:421-432`) which ipc could own. Also related: `ui/src-tauri/system.rs:45-47` `path_exists` is a trivial `Path::exists()` that the real UI never calls (the adapter calls `validate_destination` — rg in ui/src shows zero `path_exists`/`reveal_in_explorer`/`app_environment` invocations).

### C6. `AppError` vs `IpcError` — assessed, justified adapter (no action)
`src-tauri/src/lib.rs:20-49` defines `AppError` with exactly one variant `Ipc(String, String)` wrapping `IpcError`'s `code`/`message` and serializing `{kind:"ipc", code, message}`. This is the Tauri serialization boundary (Tauri needs a `Serialize` error; IpcError is Tauri-free by design) — thin on purpose, single site, no "old AppError remnants" found beyond it. `From<diskwizard_ipc::IpcError>` (lib.rs:28-33) is the only mapping. Keep.

### C7. Lock-poisoned error mapping duplicated 14×
rg `map_err\(\|_\| IpcError::new\("unknown"` in ipc/src → **state.rs: 4, results.rs: 10 (14 total)**, mostly `"job lock poisoned"`, despite the `lock()` helper existing at state.rs:21-24 (used for `self.inner` only). The job-handle mutexes bypass the helper. Extract `fn job_lock<T>(m: &Mutex<T>) -> IpcResult<MutexGuard<T>>` (or switch to `unwrap_or_else(|e| e.into_inner())` like results.rs recovery thread already does at :653, :683-684, :814).

### C8. `RecoveryProgressEvent` constructed twice, near-identically
`ipc/results.rs:858-878` (`snapshot_progress`) vs `ipc/results.rs:894-919` (`broadcast_recovery`): both hand-build the same 13-field event; only `throughput_bytes_per_second` differs (0.0 vs computed), `current_file`/`eta_seconds` are `None`/`Some(None)` placeholders in both. Extract `fn recovery_event(handle, status, throughput) -> RecoveryProgressEvent`.

### C9. partitions.rs read wrappers — duplicate indirection, inline-able
```rust
fn read_u32_le(buf: &[u8], off: usize) -> Result<u32> {   // partitions.rs:225-227
    crate::ntfs::read_u32(buf, off)
}
fn read_u64_le(buf: &[u8], off: usize) -> Result<u64> {   // partitions.rs:229-231
    crate::ntfs::read_u64(buf, off)
}
```
Pure pass-throughs to `ntfs::read_u32/read_u64` (mod.rs:63-73) — call the ntfs functions directly (they are already `use`d at partitions.rs:13). `read_u32_opt` (212-223) re-implements the same little-endian read as an `Option` (fine as an inline expression, but it duplicates the byte assembly). `hex_byte_pair` (208-210) has exactly one call site (line 200).

### C10. Byte-hex formatting, three styles
- `partitions.rs:198-205` `guid_le`: `hex_byte_pair(d4[0], d4[1])` **plus** a separate `d4[2..8].iter().map(|b| format!("{b:02x}")).collect::<String>()` — two hex mechanisms in one expression.
- `dw-e2e.rs:269` `first[..64].iter().map(|b| format!("{b:02x}")).collect::<Vec<String>>()` — a third hand-rolled hex loop.
- core/testkit use `hex::encode` for digests (recover:99,134,175; testkit:399).
Minor: pick one (the `hex` crate is already a dependency of both crates).

### C11. Serde casing — single style, no duplication found
ipc/dto.rs uses `#[serde(rename_all = "camelCase")]` uniformly (≈30 structs); core's wire types (`PartitionEntry`) use per-field `#[serde(rename = "offsetBytes")]` (partitions.rs:45-48) — mixed but each in one place; scan/device/session types rely on default field names (consumed only via ipc which re-maps). No duplicated casing helper exists. No action.

### C12. UI `not-implemented.ts` — dead module after 49d18b4
`ui/src/connector/tauri/not-implemented.ts` exports only `connNotImplemented`. rg over `ui/src`, `ui/tests`, `ui/e2e` for `connNotImplemented|not-implemented'` → the only hits are the file itself plus the string literal `'not-implemented'` in the error-code union (contract.ts:79, mock-connector:1576, tauri-connector:69,102). The real adapter throws via its own `connError('not-implemented', ...)` at tauri-connector.ts:101-104. **Zero imports of the module — dead file** in the UI tree (removal is a UI-tree change; safe).

### C13. Test temp-dir helpers duplicated ×5
```rust
// core/tests/seeded_image.rs:29-33                 // core/src/partitions.rs:297-303
fn temp_path(tag: &str) -> PathBuf {                fn write_temp(name: &str, data: &[u8]) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(          let dir = std::env::temp_dir().join(format!(
        "dw-e2e-{}-{}", std::process::id(), tag));          "dw-part-{}-{}", std::process::id(), name));
    std::fs::create_dir_all(&d).unwrap();               std::fs::create_dir_all(&dir).unwrap();
    d                                                    let p = dir.join("img.raw");
}                                                        std::fs::write(&p, data).unwrap();
                                                         p
// ipc/tests/bridge.rs:12-15                        }
let dir = std::env::temp_dir().join(format!(
    "dw-ipc-{}-{}", std::process::id(), name));     // core/src/session/mod.rs:173-174
                                                   // core/src/device/mod.rs:221-222 (same "dw-{pid}" shape)
```
Five sites of the same `temp_dir + pid + tag + create_dir_all` shape (`dw-e2e-`, `dw-part-`, `dw-ipc-`, `dw-`, `dw-`). A dev-dependency helper (e.g. in testkit, which is already a dev-dep of core and ipc) would collapse them.

---

## D. Unused / redundant dependencies

### D0. Cargo trees (recorded, `source ~/.cargo/env`, from repo root)
`cargo tree --workspace -e normal` succeeded on Linux (full tree incl. src-tauri's tauri 2.13 stack — no exclusion needed). Depth-1 per crate:

```
diskwizard-core:      hex, rusqlite, serde, serde_json, sha2, thiserror, tracing, uuid
                      [dev] diskwizard-testkit
                      [cfg(windows)] windows 0.62.2 {Win32_Storage_FileSystem, Win32_System_IO,
                      Win32_System_Ioctl, Win32_System_Threading, Win32_Foundation, Win32_Security}
diskwizard-ipc:       diskwizard-core, serde, serde_json, uuid
                      [dev] diskwizard-testkit, hex, sha2
                      [cfg(windows)] windows 0.62.2 {Win32_Storage_FileSystem, Win32_System_Ioctl,
                      Win32_Foundation}
diskwizard-testkit:   diskwizard-core, hex, serde, serde_json, sha2
                      (no dev-deps)
src-tauri (diskwizard-app): tauri 2.13, serde, serde_json, thiserror, diskwizard-core, diskwizard-ipc
                      [build] tauri-build 2.8
ui/src-tauri (recovery-wizard-ui): tauri 2, tauri-plugin-dialog, tauri-plugin-opener, serde
                      [build] tauri-build 2
fuzz (standalone):    libfuzzer-sys 0.4.13, diskwizard-core
```

### D1. `src-tauri` depends on `diskwizard-core` but never uses it — REMOVE
`src-tauri/Cargo.toml` declares `diskwizard-core = { workspace = true }`. rg `diskwizard_core` in `src-tauri/src` → **zero matches** (commands.rs speaks only `diskwizard_ipc::*`; lib.rs only `diskwizard_ipc::AppState`). It compiles only because the dep is a path edge. One-line removal.

### D2. Windows features declared but unreferenced in core — LIKELY REMOVE (verify on Windows CI)
`crates/diskwizard-core/Cargo.toml` (cfg-windows) lists `Win32_System_Threading` and `Win32_Security`. rg `Threading|Security` across `crates/diskwizard-core/src` → zero matches; `raw.rs` imports only `windows::core::PCWSTR`, `Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE}`, `Win32::Storage::FileSystem::*`, `Win32::System::Ioctl::*`, `Win32::System::IO::{DeviceIoControl, OVERLAPPED}` (raw.rs:21-32,39,130). `scripts/dev/check-windows.sh:55,57` copies the same stale feature list into its scratch crate. Windows-gated, so removal needs one green Windows CI run to confirm (feature-flag side effects are reference-counted, not inferred — this is the one place my Linux rg evidence is weaker than a compile).

### D3. Windows features declared but unreferenced in ipc — LIKELY REMOVE (verify on Windows CI)
`crates/diskwizard-ipc/Cargo.toml` (cfg-windows) lists `Win32_System_Ioctl` and `Win32_Foundation`, commented "only the APIs this bridge needs beyond core: free space, logical drives, per-disk device numbers". rg in `ipc/src` for `windows::` → state.rs:941,967,981 only: `GetDiskFreeSpaceExW` + `GetLogicalDrives` (both `Win32_Storage_FileSystem`) and `windows::core::PCWSTR` (windows-core, feature-free). No "per-disk device number" code exists (the comment promises IOCTL usage that was never written). Same caveat as D2.

### D4. Core's `rusqlite` / `uuid` / `serde_json` hang only off the dead-in-prod `SessionStore`
rg per crate: `rusqlite` → session/mod.rs + error.rs:22 (`Error::Session`) only. `uuid` → session/mod.rs:59,176 only. `serde_json` → session/mod.rs:71,100 only. All three are real, working dependencies of a module no product path calls (A14). Not "unused" in the compiler sense — chained to decision F-D1.

### D5. Everything else checks out (no unused dev/build deps)
- ipc dev-deps: `sha2`+`hex` used in tests/bridge.rs:363-366; `diskwizard-testkit` at bridge.rs:15. core dev-dep `diskwizard-testkit` used by tests/seeded_image.rs. `tauri-build`/`libfuzzer-sys` are build-harness deps, used.
- Root `[workspace.dependencies]`: all 8 entries referenced by ≥1 crate (`thiserror`: core+src-tauri; `serde`/`serde_json`: core, ipc, testkit, src-tauri; `sha2`/`hex`: core, testkit, ipc-dev; `rusqlite`/`tracing`: core; `uuid`: core+ipc). No orphan workspace entries.
- `tracing` per crate: core only (mft.rs:112 warn — live; session:104 — dead path; raw.rs:272 debug — live). ipc/testkit/src-tauri correctly declare none.
- thiserror in src-tauri AND ipc: ipc deliberately does NOT use thiserror (plain struct IpcError, ipc/lib.rs:24-52); src-tauri's is the Tauri Serialize boundary (C6). Both justified, not duplicated.
- **Workspace lints:** no `[workspace.lints]` section exists anywhere; the lint gate is CI `cargo clippy --all-targets -- -D warnings` (ci.yml). Note: this is why the dead `pub` items in A compile silently — `pub` items never trigger dead_code, and no lint (e.g. `unused` via cargo-machete/udeps) is configured. Suggest adding `cargo-machete`/`cargo-udeps` + `[workspace.lints] rust = { unused = "warn" }` to the plan (process fix, not code).
- Fuzz Cargo.toml: `libfuzzer-sys 0.4.13` matches the pinned cargo-fuzz 0.13.2 in fuzz.yml. Not stale.

---

## E. Orphan files / configs / docs references

### E1. Root `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `tsconfig.node.json` — ORPHANS, REMOVE
Evidence (all verified live at HEAD):
- `ls package.json src` at repo root → **both do not exist**.
- root `vite.config.ts` line 3: `readFileSync("./package.json", "utf-8")` — would panic on run; port 1430 `strictPort`.
- root `tsconfig.json`: `"include": ["src"]`, `"paths": {"@/*": ["src/*"]}` — includes nothing that exists.
- root `vitest.config.ts`: `"include": ["src/**/*.test.ts", "src/**/*.test.tsx"]` — matches zero files.
- root `tsconfig.node.json`: includes only the two orphan vite/vitest configs.
These are remnants of the pre-merge root UI that commit `ebd69f4` ("remove: superseded root demo UI + mock src-tauri shell (T4)") deleted — the configs were left behind. No workflow, script, or doc references root vite/vitest/tsconfig (rg `.github/ scripts/` → zero hits). The real UI configs live in `ui/` (`ui/vite.config.ts` port 1420, `ui/tsconfig.json`, `ui/vitest` via package.json).

**Related mismatch found while verifying (not dead code, flag to consolidation):** the product shell `src-tauri/tauri.conf.json` sets `devUrl http://localhost:5173`, but `ui/vite.config.ts` serves on `1420` (or 3000, `PORT` overridable) and the orphan root vite used 1430 — no in-repo config serves 5173. `tauri dev` from src-tauri would miss its devUrl unless `PORT=5173` is exported. Verify intended dev flow.

### E2–E4. `docs/` and worklog references — live
worklog/*.md and docs/LICENSING-ARCHITECTURE.md reference real paths (checked the ROADMAP/BUILD-PLAN citations used in this audit — all resolve). One **inaccuracy** (not an orphan): ROADMAP.md:20-21 claims the SQLite session store is part of "what is implemented today" while the shipped session path is JSON `.rsf` (A14). Fix wording with the F-D1 decision.

### E5. `AGENTS.md` — every operational reference is stale
Checked one by one at HEAD: `src/lib/ipc.ts` **missing**; `src/mock/` **missing**; `src-tauri/src/commands/*` (dir, SIMULATED comments) **missing** (root src-tauri has a single `commands.rs`, no SIMULATED markers anywhere — rg found zero); `src/theme/tokens.css` **missing** (real: `ui/src/styles/tokens.css`, `ui/src/theme/adopted/tokens.css`); `src/components/Icon.tsx` **missing**; `scripts/with_dev.sh` **missing**; `window.__dwMock` / `?tour=1` **zero matches in ui/src**; `npm run` — no root package.json exists at all (repo is cargo + `ui/` pnpm). The file describes the removed pre-merge layout wholesale. It is followed by coding agents (its own header) — stale instructions are worse than none. Rewrite decision F-D9.

### E6. `ui/.github/workflows/` (ci, release, ui-smoke, visual-compare) — never execute in this repo
Evidence: `git rev-parse --show-toplevel` → `/home/z/my-project/DiskWizard`; `ui/.git` does not exist (not a nested repo); `git submodule status` → empty; the four files ARE tracked (`git ls-files ui/.github` lists them). GitHub Actions only executes `.github/workflows` at the **repository root** — nested `ui/.github/workflows` is inert content for this repo. They target the standalone-UI era: branch `v3`, `working-directory: src-tauri` (= ui/src-tauri), `pnpm tauri build` (release.yml builds **ui/src-tauri**, the old shell), pnpm 12.15.0. The executed workflows for this repo are the four at root `.github/workflows/`. F-D7 decision.

### E7. `scripts/dev/gen-core-{a,b,c}.sh`, `gen-meta.sh` — stale one-shot generators, HAZARD
They write (`cat >`) the current tree's files verbatim from frozen snapshots: gen-meta.sh:17 writes root `Cargo.toml`, :45 README.md, :86-158 the three root workflows, :188-338 `src-tauri/*`; gen-core-a.sh writes core Cargo.toml/lib/sources; gen-core-c.sh exists to patch what gen-core-a got wrong (`# core needs uuid for session ids`). Paths still exist, but **re-running them would clobber evolved content** (e.g. gen-core-a emits the core Cargo.toml *without* uuid; gen-meta emits workflows/Cargo.toml as of its era — the E10 refutation applies here too: the snapshot's trigger line is `[main]`, verified by od). They are history, not tooling. F-D8 (archive to worklog or delete).

### E8. `scripts/dev/check-windows.sh` — LIVE, one stale copy
Used and documented (ROADMAP:25). Its embedded scratch-crate feature list carries D2's two stale features — update with D2.

### E9. `ui/src-tauri` (recovery-wizard-ui 0.3.4) — reachability evidence, decision required [MAJOR]
What it is: the pre-bridge standalone shell — 3 commands (`reveal_in_explorer`, `path_exists`, `app_environment`), zero engine dependencies (Cargo.toml: tauri, tauri-plugin-dialog, tauri-plugin-opener, serde — no diskwizard-*), own product identity (`com.heicfast.recoverywizard`, "Recovery Wizard" 0.3.4 vs the product `com.heicfast.diskwizard` 0.1.0). Its own doc says the commands are for "the future real connector adapter ... once the engine integration session wires the real bridge" (commands/mod.rs) — 49d18b4 wired that bridge through **root src-tauri** instead; the real UI adapter invokes only snake_case product commands (`open_path` at tauri-connector.ts:310; zero `reveal_in_explorer`/`path_exists`/`app_environment` hits in ui/src).

Reachability, exhaustively:
- Root cargo workspace: **not a member** (Cargo.toml:6 lists core, ipc, testkit, src-tauri only). Not excluded, just untracked by the workspace.
- Root CI: ci.yml/e2e.yml/fuzz.yml/device-e2e.yml — **none build it** (e2e.yml builds the root workspace + the ui *frontend* with VITE_CONNECTOR=tauri).
- ui/.github workflows that build it (release.yml `pnpm tauri build`, ui-smoke.yml `tauri-debug-build`) — **never execute** in this repo (E6).
- Only remaining path: **manual `pnpm tauri dev` / `pnpm tauri build` from `ui/`** — documented in ui/README.md:26-27 (Quick start). That command launches the old, engine-less shell.

Verdict per instructions — evidence only, no architecture decision: it IS reachable by a documented manual command, but that path builds a different product (mock-era shell, no engine), and every CI/product path ignores it. Because a documented path exists, this is a **[MAJOR] consolidate-later/removal decision** (F-D6), not an auto-removal. Its `reveal_in_explorer` carries the only `/select` behavior (C4) — port before any removal.

### E10. Root workflows' push filter — REFUTED: display artifact, files are correct
> **Correction (2026-12-01, main-agent verification):** this finding was a tooling artifact, not a defect. Re-checking with `sed -n '4p' <file> | od -c` on the working tree AND on every committed blob (`git show HEAD:.github/workflows/*`), the actual bytes are `branches: [main]` — correct — in all four workflows and in `scripts/dev/gen-meta.sh`. The audit tooling viewed these lines through Bash stdout rendering, which silently consumes a bare `[m` prefix (a lenient ANSI-CSI parser eating the start of the literal `[main]`), displaying `ain]`. The empirical CI record (every push since d95ad5f fired all four workflows) is consistent with the correct filter. **No fix needed; D10 is withdrawn.** Retained here because the audit trail must show refutations, not hide them. (Verification: `git show HEAD:.github/workflows/ci.yml | sed -n '4p' | od -c` → `b r a n c h e s :   [ m a i n ] \n`.)

---

## F. Removal plan

### F-S. Safe removals (mechanical, zero product-behavior change; each verified above)
1. `ntfs/mod.rs:26-30` — delete `MFT_RECORD`, `MFTMIRR_RECORD`, `LOGFILE_RECORD`, `VOLUME_RECORD`, `ATTRDEF_RECORD` (A1; keep `BITMAP_RECORD`).
2. `ntfs/mod.rs:39-41` — delete `sequence_of` (A2).
3. `ntfs/mod.rs:43-45` — delete `make_reference`; inline `9 | (1u64 << 48)` in mft.rs:197 test (A3).
4. `attribute.rs:64-66` — delete `name_is` (A12).
5. `record.rs:14` `CORRUPT_MAGIC`; `attribute.rs:9,11,12,14,15` `ATTR_ATTRIBUTE_LIST`, `ATTR_VOLUME_NAME`, `ATTR_VOLUME_INFORMATION`, `ATTR_INDEX_ROOT`, `ATTR_INDEX_ALLOCATION` (A15).
6. `recover/mod.rs:157-159` — replace `b.checked_add(0).map(...).ok_or_else(...)` with the plain tuple (B1).
7. `partitions.rs` — call `ntfs::read_u32/read_u64` directly (drop `read_u32_le`/`read_u64_le`, C9); inline `hex_byte_pair` (single call site); drop `let status` + `let _ = status;` (A17); move `MBR_NTFS_OR_IFS` + `GPT_BASIC_DATA` into `mod tests` (A16).
8. `testkit/src/lib.rs:291-299` — drop the unused `enumerate()` index + `let _ = i;` (A17).
9. `ipc/state.rs:888-902` — `scan_failed` either records `message` into the failure DTO or loses the parameter; today the diagnostic is provably discarded (`let _ = message;`) (B8). `ipc/results.rs:921` — delete the dangling `lock_compat` comment.
10. `src-tauri/Cargo.toml` — remove the unused `diskwizard-core` dependency (D1).
11. Root `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `tsconfig.node.json` — delete (E1; nothing references them; `./package.json` does not exist).
12. `ui/src/connector/tauri/not-implemented.ts` — delete (C12; zero imports; the adapter throws via `connError` since 49d18b4). UI-tree file — flag to the UI owner.
13. ipc lock boilerplate — route job-handle locks through a shared helper (C7, 14 sites) and extract the `RecoveryProgressEvent` constructor (C8). Refactor-grade but zero-behavior.

### F-D. Decision items for the production plan (each states the exact question)
- **D1 (MAJOR) — Session store.** `session::SessionStore` (SQLite/WAL) has zero product callers; the shipped sessions are JSON `.rsf` via ipc. **Q:** Is resumable SQLite checkpointing still the intended backbone for deep scan (ROADMAP item 3 says "checkpointed in the session store"), or is `.rsf` final? Wiring it in keeps `rusqlite`/`uuid`/`serde_json` in core justified; removing it drops those three deps + `Error::Session` and requires updating ROADMAP.md:20-21 and BUILD-PLAN.md:85-86,113 to the truth.
- **D2 — runlist mapping primitives.** `physical_offset`/`total_clusters` are prod-dead (recover iterates runs directly). **Q:** Keep as the documented VCN→LCN primitive for the deferred deep scan, or remove until that session? (If kept, note them in ROADMAP like `sniff` is.)
- **D3 — `classify::sniff`.** ROADMAP:70-73 documents it as the carving placeholder; zero prod callers. **Q:** Keep the placeholder or delete until carving?
- **D4 — `parse_attr_list`/`AttrListEntry`.** Zero prod callers; ROADMAP item 4 builds directly on them ("Entry parsing is implemented and unit tested"). **Q:** Keep (recommended — explicit roadmap dependency) or remove?
- **D5 — `_overlapped_shape_note` + `OVERLAPPED` import.** Roadmap item 5 cites "design note in `device/raw.rs`"; the note is a `#[allow(dead_code)]` stub returning `None` plus an import kept alive only by it. **Q:** Convert to a pure doc-comment design note (no code, no import) — recommended — or keep as-is until the overlapped reader lands?
- **D6 (MAJOR) — old UI shell.** `ui/src-tauri` is reachable only by the manually documented `pnpm tauri dev/build` (ui/README.md:26-27) and builds an engine-less mock-era product; no CI or workspace path builds it. **Q:** Does any supported workflow (designer previews, packaging experiments) still need the standalone shell? If no — remove `ui/src-tauri/` + `ui/.github/workflows/` (E6) + the two README lines, after porting the `/select` reveal behavior (C4) into ipc `open_path`. If yes — it becomes a [MAJOR] consolidate-later item (three duplicated surfaces: reveal, path_exists, validate-probe).
- **D7 — destination probing.** Extract the `.dw-probe` sequence into one ipc helper and let the Tauri `validate_destination` command delegate (C5); fold the free-space arm into the bridge.
- **D8 — gen scripts.** `scripts/dev/gen-*.sh` are stale one-shot generators whose re-run would clobber evolved files. **Q:** Archive to `worklog/` (history-preserving, matching repo habit) or delete (git history keeps them)?
- **D9 — AGENTS.md.** All working-agreement references point at the removed pre-merge layout (E5). Rewrite for the current tree (cargo workspace + `ui/` pnpm + product `src-tauri`), or delete until rewritten — stale agent instructions are actively harmful.
- **D10 — CI trigger.** All four root workflows carry `branches: ain]` (E10). Confirm the intended branch filter and fix; also fold the E1 devUrl/port mismatch (5173 vs 1420) into the same config pass.
- **D11 — lint process.** The silent-dead `pub` items in A compiled clean because nothing runs unused-dep/unused-export detection (D, workspace lints note). **Q:** Add `cargo-machete` (or `cargo-udeps`) + a `[workspace.lints]` section to CI?

---

*No product code was changed during this audit.*
