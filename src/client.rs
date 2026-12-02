use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client as Http;
use reqwest::Method;
use serde_json::Value;

use crate::account::Account;
use crate::batches::Batches;
use crate::error::{Error, Result};
use crate::transcripts::Transcripts;

pub const VERSION: &str = "0.1.1";
const DEFAULT_BASE_URL: &str = "https://api.youtubetranscript.net";
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

pub(crate) struct Inner {
    pub(crate) api_key: String,
    pub(crate) base_url: String,
    pub(crate) max_retries: u32,
    pub(crate) http: Http,
}

/// A raw successful HTTP response.
pub(crate) struct Raw {
    #[allow(dead_code)]
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
    pub(crate) request_id: Option<String>,
}

impl Raw {
    pub(crate) fn json(&self) -> Result<Value> {
        serde_json::from_slice(&self.body).map_err(|e| Error {
            status: 0,
            code: "INVALID_RESPONSE".into(),
            message: format!("response is not valid JSON: {e}"),
            request_id: self.request_id.clone(),
            retry_after: None,
            details: None,
            retryable: false,
        })
    }

    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// One outgoing request.
pub(crate) struct Req<'a> {
    pub(crate) method: Method,
    pub(crate) path: String,
    pub(crate) query: Vec<(&'static str, String)>,
    pub(crate) body: Option<&'a Value>,
    pub(crate) idempotency_key: Option<&'a str>,
    /// Whether the request may be retried automatically.
    pub(crate) retry: bool,
}

impl<'a> Req<'a> {
    /// GET / DELETE: always safe to retry.
    pub(crate) fn new(method: Method, path: String) -> Self {
        Req {
            method,
            path,
            query: Vec::new(),
            body: None,
            idempotency_key: None,
            retry: true,
        }
    }

    pub(crate) fn query(mut self, key: &'static str, value: Option<String>) -> Self {
        if let Some(v) = value {
            self.query.push((key, v));
        }
        self
    }
}

/// Builder for [`Client`]. Every setting is optional.
#[derive(Default, Clone)]
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: Option<String>,
    timeout: Option<Duration>,
    max_retries: Option<u32>,
}

impl ClientBuilder {
    /// API key. Defaults to the `YTT_API_KEY` environment variable.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// Base URL. Defaults to `YTT_BASE_URL`, then `https://api.youtubetranscript.net`.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// Timeout of a single HTTP request. Default 60 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Automatic retries for retryable failures. Default 2.
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = Some(n);
        self
    }

    pub fn build(self) -> Result<Client> {
        let api_key = non_empty(self.api_key)
            .or_else(|| non_empty(std::env::var("YTT_API_KEY").ok()))
            .ok_or_else(|| {
                Error::local(
                    "API_KEY_REQUIRED",
                    "no API key: pass one to the builder or set YTT_API_KEY",
                )
            })?;
        let base_url = non_empty(self.base_url)
            .or_else(|| non_empty(std::env::var("YTT_BASE_URL").ok()))
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
        let base_url = base_url.trim_end_matches('/').to_string();
        let http = Http::builder()
            .timeout(self.timeout.unwrap_or(Duration::from_secs(60)))
            .user_agent(format!("youtubetranscript-net-rust/{VERSION}"))
            .build()
            .map_err(|e| {
                Error::local("INVALID_REQUEST", format!("cannot build HTTP client: {e}"))
            })?;
        Ok(Client {
            inner: Arc::new(Inner {
                api_key,
                base_url,
                max_retries: self.max_retries.unwrap_or(2),
                http,
            }),
        })
    }
}

fn non_empty(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Blocking client for the YouTubeTranscript.net API. Cheap to clone.
#[derive(Clone)]
pub struct Client {
    pub(crate) inner: Arc<Inner>,
}

impl Client {
    /// Client configured from `YTT_API_KEY` and (optionally) `YTT_BASE_URL`.
    pub fn new() -> Result<Self> {
        ClientBuilder::default().build()
    }

    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    pub fn transcripts(&self) -> Transcripts<'_> {
        Transcripts { client: self }
    }

    pub fn batches(&self) -> Batches<'_> {
        Batches { client: self }
    }

    pub fn account(&self) -> Account<'_> {
        Account { client: self }
    }

    /// Send a request, retrying when the rules allow it.
    pub(crate) fn send(&self, req: &Req<'_>) -> Result<Raw> {
        let mut attempt: u32 = 0;
        loop {
            match self.send_once(req) {
                Ok(raw) => return Ok(raw),
                Err(err) => {
                    if !req.retry || !err.retryable || attempt >= self.inner.max_retries {
                        return Err(err);
                    }
                    thread::sleep(retry_delay(&err, attempt));
                    attempt += 1;
                }
            }
        }
    }

    fn send_once(&self, req: &Req<'_>) -> Result<Raw> {
        let url = format!("{}{}", self.inner.base_url, req.path);
        let mut rb = self
            .inner
            .http
            .request(req.method.clone(), &url)
            .header("Authorization", format!("Bearer {}", self.inner.api_key))
            .header("Accept", "application/json");
        if !req.query.is_empty() {
            rb = rb.query(&req.query);
        }
        if let Some(key) = req.idempotency_key {
            rb = rb.header("Idempotency-Key", key);
        }
        if let Some(body) = req.body {
            rb = rb
                .header("Content-Type", "application/json")
                .body(body.to_string());
        }
        let resp = rb.send().map_err(transport_error)?;
        let status = resp.status().as_u16();
        let request_id = header(&resp, "x-request-id");
        let retry_after = header(&resp, "retry-after").and_then(|v| v.trim().parse::<f64>().ok());
        let body = resp.bytes().map_err(transport_error)?.to_vec();
        if status < 400 {
            return Ok(Raw {
                status,
                body,
                request_id,
            });
        }
        Err(http_error(status, &body, request_id, retry_after))
    }
}

fn header(resp: &reqwest::blocking::Response, name: &str) -> Option<String> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

fn transport_error(e: reqwest::Error) -> Error {
    if e.is_timeout() {
        Error::local("TIMEOUT", format!("request timed out: {e}"))
    } else {
        Error::network(format!("network error: {e}"))
    }
}

fn http_error(
    status: u16,
    body: &[u8],
    request_id: Option<String>,
    retry_after: Option<f64>,
) -> Error {
    let parsed: Option<Value> = serde_json::from_slice(body).ok();
    let err_obj = parsed
        .as_ref()
        .and_then(|v| v.get("error"))
        .filter(|e| e.is_object());
    let code = err_obj
        .and_then(|e| e.get("code"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("HTTP_{status}"));
    let message = err_obj
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            let text = String::from_utf8_lossy(body);
            let text = text.trim();
            if text.is_empty() {
                format!("HTTP {status}")
            } else {
                text.chars().take(300).collect()
            }
        });
    Error {
        status,
        code,
        message,
        request_id,
        retry_after,
        details: err_obj.cloned(),
        retryable: status == 429 || status >= 500,
    }
}

/// `Retry-After` (capped at 60 s) when present, else 0.5 s * 2^attempt plus 0-250 ms jitter.
fn retry_delay(err: &Error, attempt: u32) -> Duration {
    if let Some(secs) = err.retry_after {
        if secs.is_finite() && secs >= 0.0 {
            return Duration::from_secs_f64(secs).min(MAX_RETRY_AFTER);
        }
    }
    Duration::from_millis(500u64.saturating_mul(1u64 << attempt.min(10))) + jitter()
}

fn jitter() -> Duration {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    Duration::from_millis(u64::from(nanos) % 251)
}

/// Percent-encode one URL path segment.
pub(crate) fn segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn sleep(d: Duration) {
    if !d.is_zero() {
        thread::sleep(d);
    }
}
