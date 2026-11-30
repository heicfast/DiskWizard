//! Typed engine error surface. Every IPC error maps deterministically from
//! here (worklog/BUILD-PLAN.md §4; the code mapping lives in
//! diskwizard-ipc's `From<Error>` impl).
//!
//! Variant discipline (AUDIT-QUALITY class 4): `Parse` is only for
//! on-disk-structure interpretation failures (a structure is not what the
//! format says it should be); `Device` is for storage-substrate failures
//! (bounds, alignment, short reads, locks); `Runlist` carries the byte
//! offset where a runlist violated the encoding; `Limit` is an engine
//! refusal (documented bound). Before this split, ~20 device-layer failures
//! masqueraded as "parse error" — misdiagnosable at the boundary.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("cancelled by caller")]
    Cancelled,
    #[error("parse error: {context} (at byte {offset})")]
    Parse {
        context: &'static str,
        offset: usize,
    },
    #[error("runlist error: {context} (at byte {offset})")]
    Runlist {
        context: &'static str,
        offset: usize,
    },
    #[error("torn MFT record — USA fixup mismatch")]
    TornRecord,
    #[error("device error: {context} (at byte {offset})")]
    Device { context: &'static str, offset: u64 },
    #[error("destination overlaps the source device")]
    DestinationOverlapsSource,
    #[error("raw device access denied by the operating system — elevation required")]
    PermissionDenied,
    /// A Win32 call failed; `code` is the HRESULT from the failing call
    /// (captured immediately, before any subsequent call — CONTRIBUTING.md
    /// Windows rules). Constructed only inside `cfg(windows)` code.
    #[error("windows error {code:#010x}: {message}")]
    Windows { code: i32, message: String },
    #[error("engine limit reached: {0}")]
    Limit(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// On-disk structure is not what the format says it should be.
    pub fn parse(context: &'static str, offset: usize) -> Self {
        Error::Parse { context, offset }
    }

    /// Runlist violated the encoding at the given runlist-relative byte.
    pub fn runlist(context: &'static str, offset: usize) -> Self {
        Error::Runlist { context, offset }
    }

    /// The storage substrate failed us: bounds, alignment, short read, lock.
    pub fn device(context: &'static str, offset: u64) -> Self {
        Error::Device { context, offset }
    }
}
