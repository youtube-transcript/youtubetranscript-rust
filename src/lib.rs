//! Rust SDK for the [YouTubeTranscript.net](https://youtubetranscript.net/docs/api) API.
//!
//! ```no_run
//! use youtubetranscript_net::{Client, GetOptions};
//!
//! # fn main() -> youtubetranscript_net::Result<()> {
//! let client = Client::new()?; // reads YTT_API_KEY
//! let result = client.transcripts().get("jNQXAC9IVRw", GetOptions::default())?;
//! if let Some(t) = result.transcript {
//!     for seg in t.segments.iter().take(3) {
//!         println!("{:>6.1}s  {}", seg.start.unwrap_or(0.0), seg.text);
//!     }
//! }
//! # Ok(())
//! # }
//! ```

// `Error` carries full diagnostics (request id, details); its size is deliberate.
#![allow(clippy::result_large_err)]

mod account;
mod batches;
mod client;
mod error;
mod transcripts;
mod types;

pub use account::Account;
pub use batches::{
    Batches, CreateBatchOptions, ExportFiles, ExportFormat, ExportOptions, GetBatchOptions,
    WaitOptions,
};
pub use client::{Client, ClientBuilder, VERSION};
pub use error::{Error, Result};
pub use transcripts::{
    DownloadFormat, GetOptions, ListOptions, ListSort, SubmitOptions, TranscriptFormat, Transcripts,
};
pub use types::*;
