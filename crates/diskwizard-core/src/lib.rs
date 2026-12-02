//! diskwizard-core — pure-Rust NTFS recovery engine.
//!
//! Re-implemented from documented on-disk layouts (worklog/PLATFORM-DOCS.md,
//! Microsoft docs verified 2026-11-30) and reference implementations with
//! citations (worklog/REF-NTFS-DEEP.md, REF-FORENSIC.md, REF-UX-STREAMING.md).
//! No code is copied from any reference project. No libfsntfs. Tauri-free.

pub mod classify;
pub mod device;
pub mod error;
pub mod ntfs;
pub mod partitions;
pub mod recover;
pub mod scan;
pub mod signatures;
pub mod smart;

pub use error::{Error, Result};
