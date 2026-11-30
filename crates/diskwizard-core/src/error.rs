//! Typed engine error surface. Every IPC error maps deterministically from
//! here (worklog/BUILD-PLAN.md §4).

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
    #[error("runlist error: {0}")]
    Runlist(&'static str),
    #[error("torn MFT record — USA fixup mismatch")]
    TornRecord,
    #[error("destination overlaps the source device")]
    DestinationOverlapsSource,
    #[error("session store error: {0}")]
    Session(#[from] rusqlite::Error),
    #[error("engine limit reached: {0}")]
    Limit(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn parse(context: &'static str, offset: usize) -> Self {
        Error::Parse { context, offset }
    }
}
