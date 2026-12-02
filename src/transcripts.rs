use std::time::{Duration, Instant};

use reqwest::Method;
use serde_json::{json, Map, Value};

use crate::client::{segment, sleep, Client, Req};
use crate::error::{Error, Result};
use crate::types::{Job, Removed, TranscriptList, TranscriptResponse, TranscriptResult, VideoInfo};

/// Output format of `get` / `submit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptFormat {
    /// Structured transcript with segments (default).
    Json,
    /// Plain text in `TranscriptResult::text`.
    Text,
}

impl TranscriptFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            TranscriptFormat::Json => "json",
            TranscriptFormat::Text => "text",
        }
    }
}

/// File format of `download`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadFormat {
    Txt,
    Srt,
    Vtt,
    Json,
    Md,
}

impl DownloadFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            DownloadFormat::Txt => "txt",
            DownloadFormat::Srt => "srt",
            DownloadFormat::Vtt => "vtt",
            DownloadFormat::Json => "json",
            DownloadFormat::Md => "md",
        }
    }
}

/// Sort order of `list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSort {
    Recent,
    Oldest,
    Title,
}

impl ListSort {
    pub fn as_str(self) -> &'static str {
        match self {
            ListSort::Recent => "recent",
            ListSort::Oldest => "oldest",
            ListSort::Title => "title",
        }
    }
}

/// Options of [`Transcripts::get`].
#[derive(Debug, Clone)]
pub struct GetOptions {
    pub language: Option<String>,
    pub format: Option<TranscriptFormat>,
    pub include_timestamp: Option<bool>,
    pub send_metadata: Option<bool>,
    pub confirm_credits: Option<bool>,
    /// How long to wait for a queued job. Default 300 s.
    pub timeout: Duration,
    /// Delay between job polls. Default 2 s.
    pub poll_interval: Duration,
}

impl Default for GetOptions {
    fn default() -> Self {
        GetOptions {
            language: None,
            format: None,
            include_timestamp: None,
            send_metadata: None,
            confirm_credits: None,
            timeout: Duration::from_secs(300),
            poll_interval: Duration::from_secs(2),
        }
    }
}

impl GetOptions {
    /// Comma-separated priority list, e.g. `"en,auto"`.
    pub fn language(mut self, v: impl Into<String>) -> Self {
        self.language = Some(v.into());
        self
    }
    pub fn format(mut self, v: TranscriptFormat) -> Self {
        self.format = Some(v);
        self
    }
    pub fn include_timestamp(mut self, v: bool) -> Self {
        self.include_timestamp = Some(v);
        self
    }
    pub fn send_metadata(mut self, v: bool) -> Self {
        self.send_metadata = Some(v);
        self
    }
    pub fn confirm_credits(mut self, v: bool) -> Self {
        self.confirm_credits = Some(v);
        self
    }
    pub fn timeout(mut self, v: Duration) -> Self {
        self.timeout = v;
        self
    }
    pub fn poll_interval(mut self, v: Duration) -> Self {
        self.poll_interval = v;
        self
    }
}

/// Options of [`Transcripts::submit`].
#[derive(Debug, Clone, Default)]
pub struct SubmitOptions {
    pub language: Option<String>,
    pub format: Option<TranscriptFormat>,
    pub include_timestamp: Option<bool>,
    pub send_metadata: Option<bool>,
    pub confirm_credits: Option<bool>,
    /// How long the server may hold the request for a fast result (0-10000 ms).
    pub wait_ms: Option<u32>,
}

impl SubmitOptions {
    pub fn language(mut self, v: impl Into<String>) -> Self {
        self.language = Some(v.into());
        self
    }
    pub fn format(mut self, v: TranscriptFormat) -> Self {
        self.format = Some(v);
        self
    }
    pub fn include_timestamp(mut self, v: bool) -> Self {
        self.include_timestamp = Some(v);
        self
    }
    pub fn send_metadata(mut self, v: bool) -> Self {
        self.send_metadata = Some(v);
        self
    }
    pub fn confirm_credits(mut self, v: bool) -> Self {
        self.confirm_credits = Some(v);
        self
    }
    pub fn wait_ms(mut self, v: u32) -> Self {
        self.wait_ms = Some(v);
        self
    }
}

/// Options of [`Transcripts::list`].
#[derive(Debug, Clone, Default)]
pub struct ListOptions {
    pub q: Option<String>,
    pub lang: Option<String>,
    pub sort: Option<ListSort>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

impl ListOptions {
    pub fn q(mut self, v: impl Into<String>) -> Self {
        self.q = Some(v.into());
        self
    }
    pub fn lang(mut self, v: impl Into<String>) -> Self {
        self.lang = Some(v.into());
        self
    }
    pub fn sort(mut self, v: ListSort) -> Self {
        self.sort = Some(v);
        self
    }
    pub fn page(mut self, v: u32) -> Self {
        self.page = Some(v);
        self
    }
    pub fn page_size(mut self, v: u32) -> Self {
        self.page_size = Some(v);
        self
    }
}

/// Transcript endpoints. Get it with [`Client::transcripts`].
pub struct Transcripts<'a> {
    pub(crate) client: &'a Client,
}

#[allow(clippy::too_many_arguments)]
fn request_body(
    video: &str,
    language: &Option<String>,
    format: Option<TranscriptFormat>,
    include_timestamp: Option<bool>,
    send_metadata: Option<bool>,
    confirm_credits: Option<bool>,
    wait_ms: u32,
) -> Value {
    let mut body = Map::new();
    body.insert("url".into(), json!(video));
    body.insert("waitMs".into(), json!(wait_ms));
    if let Some(v) = language {
        body.insert("language".into(), json!(v));
    }
    if let Some(v) = format {
        body.insert("format".into(), json!(v.as_str()));
    }
    if let Some(v) = include_timestamp {
        body.insert("includeTimestamp".into(), json!(v));
    }
    if let Some(v) = send_metadata {
        body.insert("sendMetadata".into(), json!(v));
    }
    if let Some(v) = confirm_credits {
        body.insert("confirmCredits".into(), json!(v));
    }
    Value::Object(body)
}

impl Transcripts<'_> {
    /// Get a transcript, waiting for the job when the server answers 202.
    ///
    /// `video` is a watch / youtu.be / Shorts link or an 11-character id, sent
    /// as is. The request carries an `Idempotency-Key` that is reused by
    /// automatic retries, so a retry never charges twice.
    pub fn get(&self, video: &str, options: GetOptions) -> Result<TranscriptResult> {
        let body = request_body(
            video,
            &options.language,
            options.format,
            options.include_timestamp,
            options.send_metadata,
            options.confirm_credits,
            10_000,
        );
        let started = Instant::now();
        let first = self.post_transcript(&body)?;
        let mut job = match first {
            TranscriptResponse::Result(r) => return Ok(*r),
            TranscriptResponse::Job(j) => j,
        };
        loop {
            match job.status.as_str() {
                "failed" => return Err(job_failure(&job)),
                "pending" | "processing" => {}
                other => {
                    return Err(Error::local(
                        "INVALID_RESPONSE",
                        format!("unexpected job status {other:?}"),
                    )
                    .with_job_id(&job.job_id))
                }
            }
            let remaining = options.timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(timeout_error(&job.job_id, options.timeout));
            }
            sleep(options.poll_interval.min(remaining));
            match self.job(&job.job_id) {
                Ok(TranscriptResponse::Result(r)) => return Ok(*r),
                Ok(TranscriptResponse::Job(next)) => job = next,
                // Rate limited while polling: wait as told, then keep polling.
                Err(e) if e.status == 429 => {
                    let wait = e
                        .retry_after
                        .filter(|s| s.is_finite() && *s >= 0.0)
                        .map(|s| Duration::from_secs_f64(s).min(Duration::from_secs(60)))
                        .unwrap_or(options.poll_interval);
                    let remaining = options.timeout.saturating_sub(started.elapsed());
                    if remaining.is_zero() {
                        return Err(timeout_error(&job.job_id, options.timeout));
                    }
                    sleep(wait.min(remaining));
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Send the request once and return the first response as is: the
    /// finished transcript or a job to poll with [`Transcripts::job`].
    pub fn submit(&self, video: &str, options: SubmitOptions) -> Result<TranscriptResponse> {
        let body = request_body(
            video,
            &options.language,
            options.format,
            options.include_timestamp,
            options.send_metadata,
            options.confirm_credits,
            options.wait_ms.unwrap_or(10_000),
        );
        self.post_transcript(&body)
    }

    fn post_transcript(&self, body: &Value) -> Result<TranscriptResponse> {
        let key = uuid::Uuid::new_v4().to_string();
        let mut req = Req::new(Method::POST, "/v1/transcript".into());
        req.body = Some(body);
        req.idempotency_key = Some(&key);
        let raw = self.client.send(&req)?;
        TranscriptResponse::from_value(raw.json()?)
    }

    /// `GET /v1/transcript/job/{jobId}`.
    pub fn job(&self, job_id: &str) -> Result<TranscriptResponse> {
        let raw = self.client.send(&Req::new(
            Method::GET,
            format!("/v1/transcript/job/{}", segment(job_id)),
        ))?;
        TranscriptResponse::from_value(raw.json()?)
    }

    /// Video details and caption languages (free).
    pub fn info(&self, video: &str) -> Result<VideoInfo> {
        let req = Req::new(Method::GET, "/v1/transcript/info".into())
            .query("url", Some(video.to_string()));
        VideoInfo::from_value(self.client.send(&req)?.json()?)
    }

    /// List the transcripts in your library.
    pub fn list(&self, options: ListOptions) -> Result<TranscriptList> {
        let req = Req::new(Method::GET, "/v1/library/transcripts".into())
            .query("q", options.q)
            .query("lang", options.lang)
            .query("sort", options.sort.map(|s| s.as_str().to_string()))
            .query("page", options.page.map(|v| v.to_string()))
            .query("pageSize", options.page_size.map(|v| v.to_string()));
        TranscriptList::from_value(self.client.send(&req)?.json()?)
    }

    /// Download a library transcript as text (`json` comes back as a string too).
    pub fn download(
        &self,
        video_id: &str,
        format: DownloadFormat,
        language: Option<&str>,
    ) -> Result<String> {
        let req = Req::new(
            Method::GET,
            format!(
                "/v1/library/transcripts/youtube/{}/download",
                segment(video_id)
            ),
        )
        .query("format", Some(format.as_str().to_string()))
        .query("language", language.map(str::to_string));
        Ok(self.client.send(&req)?.text())
    }

    /// Remove a transcript from your library.
    pub fn delete(&self, video_id: &str, language: Option<&str>) -> Result<Removed> {
        let req = Req::new(
            Method::DELETE,
            format!("/v1/library/transcripts/youtube/{}", segment(video_id)),
        )
        .query("language", language.map(str::to_string));
        let value = self.client.send(&req)?.json()?;
        serde_json::from_value(value).map_err(|e| {
            Error::local(
                "INVALID_RESPONSE",
                format!("unexpected response shape: {e}"),
            )
        })
    }
}

fn job_failure(job: &Job) -> Error {
    let err = job.error.as_ref().filter(|e| e.is_object());
    let code = err
        .and_then(|e| e.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("TRANSCRIPT_FAILED");
    let message = err
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("transcript job failed");
    Error {
        status: 0,
        code: code.to_string(),
        message: message.to_string(),
        request_id: None,
        retry_after: None,
        details: err.cloned(),
        retryable: false,
    }
    .with_job_id(&job.job_id)
}

fn timeout_error(job_id: &str, timeout: Duration) -> Error {
    Error::local(
        "TIMEOUT",
        format!(
            "transcript job {job_id} did not finish within {} seconds",
            timeout.as_secs()
        ),
    )
    .with_job_id(job_id)
}
