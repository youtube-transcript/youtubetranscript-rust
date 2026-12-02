//! Response types. Unknown fields are ignored; the original JSON stays
//! available in each type's `raw` field.

use serde::Deserialize;
use serde_json::Value;

use crate::error::{Error, Result};

fn parse<T: for<'de> Deserialize<'de>>(value: &Value) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|e| Error {
        status: 0,
        code: "INVALID_RESPONSE".into(),
        message: format!("unexpected response shape: {e}"),
        request_id: None,
        retry_after: None,
        details: Some(value.clone()),
        retryable: false,
    })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    #[serde(default)]
    pub text: String,
    pub start: Option<f64>,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub id: Option<String>,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub external_id: String,
    pub source_url: Option<String>,
    #[serde(default)]
    pub lang: String,
    pub origin: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration_sec: Option<i64>,
    pub published_at: Option<String>,
    #[serde(default)]
    pub segments: Vec<Segment>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMetadata {
    pub platform: Option<String>,
    pub external_id: Option<String>,
    pub source_url: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub thumbnail_url: Option<String>,
    pub published_at: Option<String>,
    pub length_seconds: Option<i64>,
    pub language: Option<String>,
}

/// A finished transcript (`status == "success"`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptResult {
    #[serde(default)]
    pub status: String,
    pub job_id: Option<String>,
    pub cached: Option<bool>,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub format: String,
    pub metadata_status: Option<String>,
    pub length_seconds: Option<i64>,
    pub length_text: Option<String>,
    /// Present when `format` is `json`.
    pub transcript: Option<Transcript>,
    /// Present when `format` is `text`.
    pub text: Option<String>,
    /// Present when `send_metadata` was requested.
    pub metadata: Option<VideoMetadata>,
    /// The full response body.
    #[serde(skip)]
    pub raw: Value,
}

impl TranscriptResult {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let mut out: TranscriptResult = parse(&value)?;
        out.raw = value;
        Ok(out)
    }
}

/// A transcript that is still being made (or failed).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub job_id: String,
    pub stage: Option<String>,
    pub metadata_status: Option<String>,
    pub asr_processed_sec: Option<f64>,
    /// Present when `status` is `failed`: `{code, message}`.
    pub error: Option<Value>,
    #[serde(skip)]
    pub raw: Value,
}

impl Job {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let mut out: Job = parse(&value)?;
        out.raw = value;
        Ok(out)
    }
}

/// What `submit` and `job` return: the finished transcript or a job to poll.
#[derive(Debug, Clone)]
pub enum TranscriptResponse {
    Result(Box<TranscriptResult>),
    Job(Job),
}

impl TranscriptResponse {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        if value.get("status").and_then(Value::as_str) == Some("success") {
            Ok(TranscriptResponse::Result(Box::new(
                TranscriptResult::from_value(value)?,
            )))
        } else {
            Ok(TranscriptResponse::Job(Job::from_value(value)?))
        }
    }

    pub fn status(&self) -> &str {
        match self {
            TranscriptResponse::Result(r) => &r.status,
            TranscriptResponse::Job(j) => &j.status,
        }
    }

    pub fn job_id(&self) -> Option<&str> {
        match self {
            TranscriptResponse::Result(r) => r.job_id.as_deref(),
            TranscriptResponse::Job(j) => Some(&j.job_id),
        }
    }

    pub fn raw(&self) -> &Value {
        match self {
            TranscriptResponse::Result(r) => &r.raw,
            TranscriptResponse::Job(j) => &j.raw,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub title: Option<String>,
    pub start: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionTrack {
    pub lang: Option<String>,
    pub auto_generated: Option<bool>,
}

/// Result of `transcripts().info()`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub platform: Option<String>,
    pub external_id: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub channel_id: Option<String>,
    pub thumbnail_url: Option<String>,
    pub length_seconds: Option<i64>,
    pub length_text: Option<String>,
    pub published_at: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    #[serde(default)]
    pub available_languages: Vec<String>,
    #[serde(default)]
    pub caption_tracks: Vec<CaptionTrack>,
    pub source_url: Option<String>,
    #[serde(skip)]
    pub raw: Value,
}

impl VideoInfo {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let mut out: VideoInfo = parse(&value)?;
        out.raw = value;
        Ok(out)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: Option<String>,
    pub platform: Option<String>,
    pub external_id: Option<String>,
    pub source_url: Option<String>,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub thumbnail_url: Option<String>,
    pub words: Option<i64>,
    pub duration_sec: Option<i64>,
    pub starred: Option<bool>,
    pub origin: Option<String>,
    pub created_at: Option<String>,
}

/// Result of `transcripts().list()`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptList {
    #[serde(default)]
    pub transcripts: Vec<LibraryItem>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub page: i64,
    #[serde(default)]
    pub page_size: i64,
    #[serde(default)]
    pub langs: Vec<String>,
    #[serde(skip)]
    pub raw: Value,
}

impl TranscriptList {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let mut out: TranscriptList = parse(&value)?;
        out.raw = value;
        Ok(out)
    }
}

/// Result of `transcripts().delete()` and `batches().delete()`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Removed {
    #[serde(default)]
    pub removed: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchCounts {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub pending: i64,
    #[serde(default)]
    pub success: i64,
    #[serde(default)]
    pub failed: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub status: String,
    pub name: Option<String>,
    pub source_type: Option<String>,
    pub lang: Option<String>,
    pub total_credits: Option<i64>,
    pub counts: Option<BatchCounts>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    #[serde(skip)]
    pub raw: Value,
}

impl Batch {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let mut out: Batch = parse(&value)?;
        out.raw = value;
        Ok(out)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub id: Option<String>,
    pub platform: Option<String>,
    pub external_id: Option<String>,
    pub source_url: Option<String>,
    pub lang: Option<String>,
    #[serde(default)]
    pub status: String,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub duration_sec: Option<i64>,
    pub words: Option<i64>,
    pub error: Option<String>,
}

/// Result of `batches().get()` and `batches().wait()`.
#[derive(Debug, Clone, Default)]
pub struct BatchPage {
    pub batch: Batch,
    pub items: Vec<BatchItem>,
    pub next_page_token: Option<String>,
    pub raw: Value,
}

impl BatchPage {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let batch = Batch::from_value(value.get("batch").cloned().unwrap_or(Value::Null))?;
        let items: Vec<BatchItem> = match value.get("items") {
            Some(v) => parse(v)?,
            None => Vec::new(),
        };
        let next_page_token = value
            .get("nextPageToken")
            .and_then(Value::as_str)
            .map(str::to_string);
        Ok(BatchPage {
            batch,
            items,
            next_page_token,
            raw: value,
        })
    }
}

/// Result of `batches().retry()`.
#[derive(Debug, Clone, Default)]
pub struct BatchRetry {
    pub batch: Batch,
    pub retried: i64,
    pub credits: i64,
    pub raw: Value,
}

impl BatchRetry {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        Ok(BatchRetry {
            batch: Batch::from_value(value.get("batch").cloned().unwrap_or(Value::Null))?,
            retried: value.get("retried").and_then(Value::as_i64).unwrap_or(0),
            credits: value.get("credits").and_then(Value::as_i64).unwrap_or(0),
            raw: value,
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeToday {
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub used: i64,
    #[serde(default)]
    pub remaining: i64,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credits {
    #[serde(default)]
    pub balance: i64,
    #[serde(default)]
    pub free_today: FreeToday,
    #[serde(default)]
    pub available: i64,
    #[serde(default)]
    pub has_purchased: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchLimits {
    #[serde(default)]
    pub items_per_job: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub task_concurrency: Option<i64>,
    pub active_tasks: Option<i64>,
}

/// Result of `account().usage()`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[serde(default)]
    pub credits: Credits,
    #[serde(default)]
    pub batch: BatchLimits,
    #[serde(default)]
    pub limits: Limits,
    #[serde(skip)]
    pub raw: Value,
}

impl Usage {
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        let mut out: Usage = parse(&value)?;
        out.raw = value;
        Ok(out)
    }
}
