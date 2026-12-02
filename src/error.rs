use std::fmt;

use serde_json::Value;

/// The single error type returned by every SDK call.
///
/// * `status` is the HTTP status, or `0` for errors raised locally
///   (missing key, invalid arguments, timeouts, network failures, failed jobs).
/// * `code` is the server's `error.code`; `HTTP_<status>` for non-JSON
///   responses; `NETWORK_ERROR` / `TIMEOUT` for transport problems.
#[derive(Debug, Clone)]
pub struct Error {
    pub status: u16,
    pub code: String,
    pub message: String,
    /// Value of the `X-Request-Id` response header.
    pub request_id: Option<String>,
    /// Seconds from the `Retry-After` response header.
    pub retry_after: Option<f64>,
    /// The server's `error` object as sent (e.g. `availableLanguages`,
    /// `creditsRequired`, `jobId`).
    pub details: Option<Value>,
    /// True for 429, 5xx and `NETWORK_ERROR`.
    pub retryable: bool,
}

/// Convenient result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn local(code: &str, message: impl Into<String>) -> Self {
        Error {
            status: 0,
            code: code.to_string(),
            message: message.into(),
            request_id: None,
            retry_after: None,
            details: None,
            retryable: false,
        }
    }

    pub(crate) fn network(message: impl Into<String>) -> Self {
        Error {
            retryable: true,
            ..Error::local("NETWORK_ERROR", message)
        }
    }

    pub(crate) fn with_job_id(mut self, job_id: &str) -> Self {
        let mut map = match self.details.take() {
            Some(Value::Object(map)) => map,
            _ => serde_json::Map::new(),
        };
        map.insert("jobId".into(), Value::String(job_id.to_string()));
        self.details = Some(Value::Object(map));
        self
    }

    /// The job id attached to the error (timeouts and failed jobs), if any.
    pub fn job_id(&self) -> Option<&str> {
        self.details.as_ref()?.get("jobId")?.as_str()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (status {}): {}",
            self.code, self.status, self.message
        )?;
        if let Some(id) = &self.request_id {
            write!(f, " [request {id}]")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
