//! Local seed material for the device-level e2e runner (`dw-e2e`):
//! writes a PARTITIONED image (MBR wrapping the NTFS volume at LBA 1) plus a
//! ground-truth manifest the runner validates against. This is the local
//! twin of the Windows runner's PowerShell seeding
//! (windows-e2e/seed.ps1), which formats and seeds REAL volumes — both sides
//! produce the same manifest shape, so `dw-e2e` validates them identically.

use crate::{build, Reclaim, SeedFile};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Ground-truth manifest: what dw-e2e must prove on the device.
#[derive(Serialize)]
pub struct E2eManifest {
    pub entries: Vec<E2eManifestEntry>,
}

#[derive(Serialize)]
pub struct E2eManifestEntry {
    /// Volume-root-relative path, forward slashes (the engine's path model).
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// `live` | `deleted` | `recycle` | `gone` — the expected recoverability.
    pub expect: &'static str,
}

/// Wrap a whole-disk NTFS image in an MBR with a single type-0x07 partition
/// starting at LBA 1 (the classic single-NTFS-volume Windows layout).
pub fn wrap_mbr(image: Vec<u8>) -> Vec<u8> {
    assert_eq!(image.len() % 512, 0, "image must be sector-sized");
    let sectors = u32::try_from(image.len() / 512).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(image.len() + 512);
    let mut mbr = vec![0u8; 512];
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    let e = 446;
    mbr[e + 4] = 0x07; // NTFS (IFS) partition
    mbr[e + 8..e + 12].copy_from_slice(&1u32.to_le_bytes());
    mbr[e + 12..e + 16].copy_from_slice(&sectors.to_le_bytes());
    out.extend_from_slice(&mbr);
    out.extend_from_slice(&image);
    out
}

/// The local seed set: the same category/size mix the Windows seeding stage
/// creates on a real volume — resident tinies, small documents, images,
/// multi-megabyte media, a fragmented multi-run file, and deleted entries.
pub fn e2e_specs() -> Vec<SeedFile> {
    vec![
        SeedFile {
            name: "readme.txt".into(),
            size: 24,
            resident: true,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "config.json".into(),
            size: 312,
            resident: true,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "tiny.dat".into(),
            size: 1,
            resident: true,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "notes.md".into(),
            size: 780,
            resident: false,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "photo.jpg".into(),
            size: 2_500,
            resident: false,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "report.pdf".into(),
            size: 200_000,
            resident: false,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "archive.zip".into(),
            size: 1_500_000,
            resident: false,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "video.mp4".into(),
            size: 5_000_000,
            resident: false,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "fragmented.bin".into(),
            size: 40_960,
            resident: false,
            deleted: false,
            fragments: 2,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "deleted_doc.docx".into(),
            size: 2_000,
            resident: false,
            deleted: true,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
        SeedFile {
            name: "deleted_note.txt".into(),
            size: 100,
            resident: true,
            deleted: true,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        },
    ]
}

/// Write `<dir>/image.raw` (MBR-partitioned) + `<dir>/manifest.json`.
/// Returns the two paths.
pub fn write_seed(dir: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    let seeded = build(&e2e_specs());
    let image = wrap_mbr(seeded.image);
    let img = dir.join("image.raw");
    std::fs::write(&img, &image)?;
    let manifest = E2eManifest {
        entries: seeded
            .manifest
            .iter()
            .map(|m| E2eManifestEntry {
                path: m.name.clone(),
                size: m.size,
                sha256: m.sha256.clone(),
                expect: if m.deleted { "deleted" } else { "live" },
            })
            .collect(),
    };
    let man = dir.join("manifest.json");
    std::fs::write(
        &man,
        serde_json::to_vec_pretty(&manifest)
            .expect("manifest serialization is total for these types"),
    )?;
    Ok((img, man))
}
