# youtubetranscript-net

Rust SDK for the [YouTubeTranscript.net API](https://youtubetranscript.net/api): get YouTube transcripts with timestamps, download them as TXT / SRT / VTT / JSON / Markdown, manage your library, and run batches over lists, playlists and channels.

Blocking client built on `reqwest` (rustls, no OpenSSL), `serde` and `uuid`.

## Install

```toml
[dependencies]
youtubetranscript-net = "0.1"
```

Create an API key at <https://youtubetranscript.net/account/api-keys>. Requests spend the same credits as the website. Creating a key needs a [subscription or a credit pack](https://youtubetranscript.net/pricing).

```sh
export YTT_API_KEY=ytt_...
```

## Quick start

```rust
use youtubetranscript_net::{Client, GetOptions};

fn main() -> youtubetranscript_net::Result<()> {
    let client = Client::new()?; // reads YTT_API_KEY

    // A watch / youtu.be / Shorts link or an 11-character id.
    let result = client
        .transcripts()
        .get("https://youtu.be/jNQXAC9IVRw", GetOptions::default())?;

    let transcript = result.transcript.expect("format json carries a transcript");
    println!("{}", transcript.title.unwrap_or_default());
    for seg in transcript.segments.iter().take(3) {
        println!("{:>6.1}s  {}", seg.start.unwrap_or(0.0), seg.text);
    }
    Ok(())
}
```

## Client

```rust
use std::time::Duration;
use youtubetranscript_net::Client;

let client = Client::builder()
    .api_key("ytt_...")                          // default: $YTT_API_KEY
    .base_url("https://api.youtubetranscript.net") // default: $YTT_BASE_URL, then this
    .timeout(Duration::from_secs(60))            // per HTTP request, default 60 s
    .max_retries(2)                              // default 2
    .build()?;
```

`Client::new()` is `Client::builder().build()`. If no key is given and `YTT_API_KEY` is unset or empty, construction fails with code `API_KEY_REQUIRED` and nothing is sent. The client is cheap to clone and safe to share between threads.

## Methods

All calls return `youtubetranscript_net::Result<T>`. Options structs implement `Default` and have chainable setters. Response structs ignore unknown fields and keep the original JSON in a `raw` field.

### `client.transcripts()`

| Method | Endpoint | Returns |
|---|---|---|
| `get(video, GetOptions)` | `POST /v1/transcript`, then polls `GET /v1/transcript/job/{id}` on 202 | `TranscriptResult` |
| `submit(video, SubmitOptions)` | `POST /v1/transcript` (once, no polling) | `TranscriptResponse` (`Result` or `Job`) |
| `job(job_id)` | `GET /v1/transcript/job/{id}` | `TranscriptResponse` |
| `info(video)` | `GET /v1/transcript/info` (free) | `VideoInfo` |
| `list(ListOptions)` | `GET /v1/library/transcripts` | `TranscriptList` |
| `download(video_id, DownloadFormat, language)` | `GET /v1/library/transcripts/youtube/{id}/download` | `String` |
| `delete(video_id, language)` | `DELETE /v1/library/transcripts/youtube/{id}` | `Removed` |

`GetOptions`: `language` (e.g. `"en,auto"`), `format` (`TranscriptFormat::Json` / `Text`), `include_timestamp`, `send_metadata`, `confirm_credits`, `timeout` (job wait, default 300 s), `poll_interval` (default 2 s). `SubmitOptions` has the same request fields plus `wait_ms` (0-10000) instead of the two timing fields.

```rust
use youtubetranscript_net::{GetOptions, TranscriptFormat, DownloadFormat, ListOptions};

let text = client.transcripts().get(
    "jNQXAC9IVRw",
    GetOptions::default().format(TranscriptFormat::Text).language("en,auto"),
)?;
println!("{}", text.text.unwrap_or_default());

let srt = client.transcripts().download("jNQXAC9IVRw", DownloadFormat::Srt, None)?;
let page = client.transcripts().list(ListOptions::default().page_size(5))?;
println!("{} transcripts in your library", page.total);
```

`get` sends `waitMs: 10000` and an auto-generated `Idempotency-Key` (UUID v4). A 200 `success` is returned directly. A 202 is polled every `poll_interval` until `success`; a `failed` job becomes an error whose `code` is the job's `error.code` (or `TRANSCRIPT_FAILED`); running past `timeout` gives `TIMEOUT` with the job id in `error.job_id()`. A `429` while polling waits for `Retry-After` and continues.

To manage jobs yourself:

```rust
use youtubetranscript_net::{SubmitOptions, TranscriptResponse};

match client.transcripts().submit("jNQXAC9IVRw", SubmitOptions::default().wait_ms(0))? {
    TranscriptResponse::Result(done) => println!("ready: {}", done.language),
    TranscriptResponse::Job(job) => {
        println!("queued: {}", job.job_id);
        let status = client.transcripts().job(&job.job_id)?;
        println!("{}", status.status());
    }
}
```

### `client.batches()`

| Method | Endpoint | Returns |
|---|---|---|
| `create(CreateBatchOptions)` | `POST /v1/batch` | `Batch` |
| `get(batch_id, GetBatchOptions)` | `GET /v1/batch/{id}` | `BatchPage` (`batch`, `items`, `next_page_token`) |
| `wait(batch_id, WaitOptions)` | polls `get` until `completed` / `failed` | `BatchPage` |
| `export(batch_id, ExportOptions)` | `GET /v1/batch/{id}/export` | `Vec<u8>` (zip by default) |
| `retry(batch_id)` | `POST /v1/batch/{id}/retry` | `BatchRetry` (`batch`, `retried`, `credits`) |
| `delete(batch_id)` | `DELETE /v1/library/batches/{id}` | `Removed` |

Give exactly one source to `create`: `CreateBatchOptions::items([...])`, `::playlist("...")` or `::channel("@handle")`, optionally with `.language()`, `.limit()`, `.name()`. Anything else fails locally with `INVALID_REQUEST`. `wait` defaults to a 1800 s timeout and a 3 s poll interval.

```rust
use youtubetranscript_net::{CreateBatchOptions, ExportOptions, WaitOptions};

let batch = client.batches().create(CreateBatchOptions::items([
    "https://www.youtube.com/watch?v=jNQXAC9IVRw",
    "https://youtu.be/9bZkp7q19f0",
]))?;
let page = client.batches().wait(&batch.id, WaitOptions::default())?;
println!("{} -> {} items", page.batch.status, page.items.len());
let zip = client.batches().export(&batch.id, ExportOptions::default())?;
std::fs::write("transcripts.zip", zip)?;
client.batches().delete(&batch.id)?;
```

### `client.account()`

`usage()` → `Usage { credits { balance, free_today { limit, used, remaining, resets_at }, available, has_purchased }, batch { items_per_job }, limits }`.

## Errors

Every failure is one type, `youtubetranscript_net::Error` (implements `std::error::Error`):

| Field | Meaning |
|---|---|
| `status` | HTTP status; `0` for errors raised locally |
| `code` | The server's `error.code` (`INVALID_VIDEO`, `INVALID_API_KEY`, `RATE_LIMITED`, `INSUFFICIENT_CREDITS`, `NO_TRANSCRIPT`, ...), or `HTTP_<status>` for non-JSON responses, `NETWORK_ERROR`, `TIMEOUT`, `API_KEY_REQUIRED`, `INVALID_REQUEST`, `TRANSCRIPT_FAILED` |
| `message` | Human-readable message |
| `request_id` | `X-Request-Id` response header, for support |
| `retry_after` | Seconds from `Retry-After`, if sent |
| `details` | The server's `error` object as sent (`availableLanguages`, `creditsRequired`, `jobId`, ...) |
| `retryable` | `true` for 429, 5xx and `NETWORK_ERROR` |

```rust
match client.transcripts().get("https://www.youtube.com/watch?v=xxxxxxxxxxx", GetOptions::default()) {
    Ok(r) => println!("{}", r.language),
    Err(e) if e.code == "INVALID_VIDEO" => eprintln!("bad link: {}", e.message),
    Err(e) if e.code == "CREDITS_CONFIRMATION_REQUIRED" => {
        // A video over 10 credits: repeat with `.confirm_credits(true)` to accept the cost.
    }
    Err(e) => eprintln!("{e}"), // e.g. "RATE_LIMITED (status 429): ... [request req_123]"
}
```

## Retries

The SDK retries automatically, at most `max_retries` times (default 2), and only when the error is `retryable` (429, 5xx, network failure):

- `GET` and `DELETE` requests are retried.
- `POST /v1/transcript` (`get` and `submit`) is retried with the **same** `Idempotency-Key`, so a retry never starts or charges a second extraction.
- `POST /v1/batch` and `POST /v1/batch/{id}/retry` are **never** retried, because a repeat could charge twice. Handle the error yourself.
- Wait time: the `Retry-After` header when present (capped at 60 s), otherwise 0.5 s x 2^n plus 0-250 ms of jitter.
- A request that exceeds `timeout` fails with `TIMEOUT` and is not retried.

## Tests and end-to-end check

```sh
cargo test                       # unit tests against a local fake server, no network
YTT_API_KEY=ytt_... YTT_BASE_URL=http://127.0.0.1:3461 cargo run --example e2e
```

The `e2e` example runs nine steps against a real API and prints `ok <step>` for each.

## License

MIT
