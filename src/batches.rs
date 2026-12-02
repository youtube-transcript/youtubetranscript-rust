use std::time::{Duration, Instant};

use reqwest::Method;
use serde_json::{json, Map, Value};

use crate::client::{segment, sleep, Client, Req};
use crate::error::{Error, Result};
use crate::types::{Batch, BatchPage, BatchRetry, Removed};

/// Source and settings of [`Batches::create`]. Give exactly one of
/// `items`, `playlist` or `channel`.
#[derive(Debug, Clone, Default)]
pub struct CreateBatchOptions {
    /// Video links (or ids).
    pub items: Option<Vec<String>>,
    /// Playlist link or id.
    pub playlist: Option<String>,
    /// Channel link, `@handle` or id.
    pub channel: Option<String>,
    pub language: Option<String>,
    /// Playlist / channel: at most this many videos.
    pub limit: Option<u32>,
    pub name: Option<String>,
}

impl CreateBatchOptions {
    pub fn items<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        CreateBatchOptions {
            items: Some(items.into_iter().map(Into::into).collect()),
            ..Default::default()
        }
    }
    pub fn playlist(playlist: impl Into<String>) -> Self {
        CreateBatchOptions {
            playlist: Some(playlist.into()),
            ..Default::default()
        }
    }
    pub fn channel(channel: impl Into<String>) -> Self {
        CreateBatchOptions {
            channel: Some(channel.into()),
            ..Default::default()
        }
    }
    pub fn language(mut self, v: impl Into<String>) -> Self {
        self.language = Some(v.into());
        self
    }
    pub fn limit(mut self, v: u32) -> Self {
        self.limit = Some(v);
        self
    }
    pub fn name(mut self, v: impl Into<String>) -> Self {
        self.name = Some(v.into());
        self
    }
}

/// Options of [`Batches::get`].
#[derive(Debug, Clone, Default)]
pub struct GetBatchOptions {
    pub max_results: Option<u32>,
    pub page_token: Option<String>,
}

/// Options of [`Batches::wait`].
#[derive(Debug, Clone)]
pub struct WaitOptions {
    /// Default 1800 s.
    pub timeout: Duration,
    /// Default 3 s.
    pub poll_interval: Duration,
}

impl Default for WaitOptions {
    fn default() -> Self {
        WaitOptions {
            timeout: Duration::from_secs(1800),
            poll_interval: Duration::from_secs(3),
        }
    }
}

/// Export container of [`Batches::export`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Zip,
    Csv,
    Txt,
    Json,
    Srt,
    Vtt,
}

impl ExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            ExportFormat::Zip => "zip",
            ExportFormat::Csv => "csv",
            ExportFormat::Txt => "txt",
            ExportFormat::Json => "json",
            ExportFormat::Srt => "srt",
            ExportFormat::Vtt => "vtt",
        }
    }
}

/// Per-file format when exporting a zip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFiles {
    Txt,
    Srt,
    Vtt,
    Json,
    Csv,
}

impl ExportFiles {
    pub fn as_str(self) -> &'static str {
        match self {
            ExportFiles::Txt => "txt",
            ExportFiles::Srt => "srt",
            ExportFiles::Vtt => "vtt",
            ExportFiles::Json => "json",
            ExportFiles::Csv => "csv",
        }
    }
}

/// Options of [`Batches::export`].
#[derive(Debug, Clone)]
pub struct ExportOptions {
    /// Default `Zip`.
    pub format: ExportFormat,
    /// `Zip` only: format of each file.
    pub files: Option<ExportFiles>,
    pub timestamps: Option<bool>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            format: ExportFormat::Zip,
            files: None,
            timestamps: None,
        }
    }
}

/// Batch endpoints. Get it with [`Client::batches`].
pub struct Batches<'a> {
    pub(crate) client: &'a Client,
}

impl Batches<'_> {
    /// `POST /v1/batch`. Never retried automatically (a retry could charge twice).
    pub fn create(&self, options: CreateBatchOptions) -> Result<Batch> {
        let sources = [
            options.items.is_some(),
            options.playlist.is_some(),
            options.channel.is_some(),
        ]
        .iter()
        .filter(|given| **given)
        .count();
        if sources != 1 {
            return Err(Error::local(
                "INVALID_REQUEST",
                "give exactly one of items, playlist or channel",
            ));
        }
        let mut body = Map::new();
        if let Some(items) = &options.items {
            if items.is_empty() {
                return Err(Error::local("INVALID_REQUEST", "items must not be empty"));
            }
            let list: Vec<Value> = items.iter().map(|u| json!({ "url": u })).collect();
            body.insert("items".into(), Value::Array(list));
        }
        if let Some(v) = &options.playlist {
            body.insert("playlist".into(), json!(v));
        }
        if let Some(v) = &options.channel {
            body.insert("channel".into(), json!(v));
        }
        if let Some(v) = &options.language {
            body.insert("language".into(), json!(v));
        }
        if let Some(v) = options.limit {
            body.insert("limit".into(), json!(v));
        }
        if let Some(v) = &options.name {
            body.insert("name".into(), json!(v));
        }
        let body = Value::Object(body);
        let mut req = Req::new(Method::POST, "/v1/batch".into());
        req.body = Some(&body);
        req.retry = false;
        let value = self.client.send(&req)?.json()?;
        Batch::from_value(value.get("batch").cloned().unwrap_or(Value::Null))
    }

    /// `GET /v1/batch/{batchId}`: the batch plus a page of items.
    pub fn get(&self, batch_id: &str, options: GetBatchOptions) -> Result<BatchPage> {
        let req = Req::new(Method::GET, format!("/v1/batch/{}", segment(batch_id)))
            .query("maxResults", options.max_results.map(|v| v.to_string()))
            .query("pageToken", options.page_token);
        BatchPage::from_value(self.client.send(&req)?.json()?)
    }

    /// Poll until the batch is `completed` or `failed`; returns the last page.
    pub fn wait(&self, batch_id: &str, options: WaitOptions) -> Result<BatchPage> {
        let started = Instant::now();
        loop {
            let page = match self.get(batch_id, GetBatchOptions::default()) {
                Ok(page) => Some(page),
                Err(e) if e.status == 429 => None,
                Err(e) => return Err(e),
            };
            let mut pause = options.poll_interval;
            match page {
                Some(page) => {
                    if matches!(page.batch.status.as_str(), "completed" | "failed") {
                        return Ok(page);
                    }
                }
                None => {
                    // 429 while polling: not a failure, keep going.
                    pause = Duration::from_secs(1).max(options.poll_interval);
                }
            }
            let remaining = options.timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(Error::local(
                    "TIMEOUT",
                    format!(
                        "batch {batch_id} did not finish within {} seconds",
                        options.timeout.as_secs()
                    ),
                )
                .with_job_id(batch_id));
            }
            sleep(pause.min(remaining));
        }
    }

    /// `GET /v1/batch/{batchId}/export`: the export as raw bytes (a zip by default).
    pub fn export(&self, batch_id: &str, options: ExportOptions) -> Result<Vec<u8>> {
        let req = Req::new(
            Method::GET,
            format!("/v1/batch/{}/export", segment(batch_id)),
        )
        .query("format", Some(options.format.as_str().to_string()))
        .query("files", options.files.map(|f| f.as_str().to_string()))
        .query("timestamps", options.timestamps.map(|t| t.to_string()));
        Ok(self.client.send(&req)?.body)
    }

    /// `POST /v1/batch/{batchId}/retry`: retry failed items. Never retried automatically.
    pub fn retry(&self, batch_id: &str) -> Result<BatchRetry> {
        let mut req = Req::new(
            Method::POST,
            format!("/v1/batch/{}/retry", segment(batch_id)),
        );
        req.retry = false;
        BatchRetry::from_value(self.client.send(&req)?.json()?)
    }

    /// `DELETE /v1/library/batches/{batchId}`.
    pub fn delete(&self, batch_id: &str) -> Result<Removed> {
        let req = Req::new(
            Method::DELETE,
            format!("/v1/library/batches/{}", segment(batch_id)),
        );
        let value = self.client.send(&req)?.json()?;
        serde_json::from_value(value).map_err(|e| {
            Error::local(
                "INVALID_RESPONSE",
                format!("unexpected response shape: {e}"),
            )
        })
    }
}
