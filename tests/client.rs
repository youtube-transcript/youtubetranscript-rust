mod common;

use std::time::{Duration, Instant};

use common::*;
use serde_json::json;
use youtubetranscript_net::{
    Client, CreateBatchOptions, DownloadFormat, ExportOptions, GetBatchOptions, GetOptions,
    ListOptions, ListSort, SubmitOptions, TranscriptFormat, TranscriptResponse, WaitOptions,
};

const JOB: &str = "11111111-2222-4333-8444-555555555555";

fn fast_get() -> GetOptions {
    GetOptions::default().poll_interval(Duration::from_millis(10))
}

// ---------- headers & request shape ----------

#[test]
fn sends_required_headers_on_get() {
    let server = FakeServer::start(vec![Reply::json(
        200,
        json!({ "credits": { "available": 7 } }),
    )]);
    let usage = server.client().account().usage().unwrap();
    assert_eq!(usage.credits.available, 7);
    let r = &server.requests()[0];
    assert_eq!(r.method, "GET");
    assert_eq!(r.path, "/v1/usage");
    assert_eq!(r.header("authorization"), Some("Bearer ytt_test_key"));
    assert_eq!(
        r.header("user-agent"),
        Some("youtubetranscript-net-rust/0.1.0")
    );
    assert_eq!(r.header("accept"), Some("application/json"));
    assert_eq!(r.header("content-type"), None);
    assert_eq!(r.header("idempotency-key"), None);
}

#[test]
fn strips_trailing_slash_from_base_url() {
    let server = FakeServer::start(vec![Reply::json(200, json!({}))]);
    let client = Client::builder()
        .api_key("k")
        .base_url(format!("{}///", server.url))
        .build()
        .unwrap();
    client.account().usage().unwrap();
    assert_eq!(server.requests()[0].path, "/v1/usage");
}

#[test]
fn post_transcript_has_body_content_type_and_idempotency_key() {
    let server = FakeServer::start(vec![Reply::json(200, success_body(JOB))]);
    let result = server
        .client()
        .transcripts()
        .get(
            "https://youtu.be/jNQXAC9IVRw",
            fast_get()
                .language("en,auto")
                .format(TranscriptFormat::Json)
                .include_timestamp(false)
                .send_metadata(true)
                .confirm_credits(true),
        )
        .unwrap();
    assert_eq!(result.status, "success");
    let r = &server.requests()[0];
    assert_eq!(r.method, "POST");
    assert_eq!(r.path, "/v1/transcript");
    assert_eq!(r.header("content-type"), Some("application/json"));
    let key = r.header("idempotency-key").unwrap();
    assert_eq!(key.len(), 36);
    assert_eq!(key.as_bytes()[14], b'4', "UUID v4");
    assert_eq!(
        r.json(),
        json!({
            "url": "https://youtu.be/jNQXAC9IVRw", "waitMs": 10000, "language": "en,auto",
            "format": "json", "includeTimestamp": false, "sendMetadata": true, "confirmCredits": true
        })
    );
}

#[test]
fn transcript_result_exposes_fields_and_raw() {
    let server = FakeServer::start(vec![Reply::json(200, success_body(JOB))]);
    let r = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap();
    assert_eq!(r.job_id.as_deref(), Some(JOB));
    assert_eq!(r.length_text.as_deref(), Some("0:19"));
    assert_eq!(r.cached, Some(false));
    let t = r.transcript.as_ref().unwrap();
    assert_eq!(t.title.as_deref(), Some("Me at the zoo"));
    assert_eq!(t.segments[0].start, Some(1.2));
    assert_eq!(r.raw["unknownTopLevel"], json!(true));
    assert_eq!(r.raw["transcript"]["someFutureField"], json!(1));
}

#[test]
fn bare_get_keeps_defaults_out_of_body() {
    let server = FakeServer::start(vec![Reply::json(200, success_body(JOB))]);
    server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", GetOptions::default())
        .unwrap();
    assert_eq!(
        server.requests()[0].json(),
        json!({ "url": "jNQXAC9IVRw", "waitMs": 10000 })
    );
}

#[test]
fn info_list_download_delete_build_the_right_requests() {
    let server = FakeServer::start(vec![
        Reply::json(
            200,
            json!({ "title": "Me at the zoo", "availableLanguages": ["en"] }),
        ),
        Reply::json(
            200,
            json!({ "transcripts": [], "total": 3, "page": 2, "pageSize": 5, "langs": ["en"] }),
        ),
        Reply::raw(
            200,
            "application/x-subrip",
            b"1\n00:00:01,000 --> 00:00:02,000\nhi\n",
        ),
        Reply::json(200, json!({ "removed": true })),
    ]);
    let client = server.client();
    let t = client.transcripts();
    let info = t
        .info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        .unwrap();
    assert_eq!(info.title.as_deref(), Some("Me at the zoo"));
    let list = t
        .list(
            ListOptions::default()
                .q("zoo")
                .sort(ListSort::Title)
                .page(2)
                .page_size(5),
        )
        .unwrap();
    assert_eq!((list.total, list.page, list.page_size), (3, 2, 5));
    let srt = t
        .download("jNQXAC9IVRw", DownloadFormat::Srt, Some("en"))
        .unwrap();
    assert!(srt.contains("-->"));
    assert!(t.delete("jNQXAC9IVRw", None).unwrap().removed);

    let reqs = server.requests();
    assert_eq!(
        reqs[0].path,
        "/v1/transcript/info?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw"
    );
    assert_eq!(
        reqs[1].path,
        "/v1/library/transcripts?q=zoo&sort=title&page=2&pageSize=5"
    );
    assert_eq!(
        reqs[2].path,
        "/v1/library/transcripts/youtube/jNQXAC9IVRw/download?format=srt&language=en"
    );
    assert_eq!(reqs[3].method, "DELETE");
    assert_eq!(reqs[3].path, "/v1/library/transcripts/youtube/jNQXAC9IVRw");
}

// ---------- error mapping ----------

#[test]
fn maps_json_error_body() {
    let server = FakeServer::start(vec![Reply::json(
        404,
        json!({ "error": { "code": "LANGUAGE_NOT_AVAILABLE", "message": "nope",
                           "availableLanguages": ["en", "de"] } }),
    )
    .header("X-Request-Id", "req_123")]);
    let err = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap_err();
    assert_eq!(err.status, 404);
    assert_eq!(err.code, "LANGUAGE_NOT_AVAILABLE");
    assert_eq!(err.message, "nope");
    assert_eq!(err.request_id.as_deref(), Some("req_123"));
    assert_eq!(
        err.details.as_ref().unwrap()["availableLanguages"],
        json!(["en", "de"])
    );
    assert!(!err.retryable);
    assert_eq!(err.retry_after, None);
    assert!(err.to_string().contains("LANGUAGE_NOT_AVAILABLE"));
}

#[test]
fn maps_rate_limit_with_retry_after() {
    let server = FakeServer::start(vec![
        error_reply(429, "RATE_LIMITED").header("Retry-After", "7")
    ]);
    let err = server.client().account().usage().unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (429, "RATE_LIMITED"));
    assert_eq!(err.retry_after, Some(7.0));
    assert!(err.retryable);
}

#[test]
fn maps_non_json_error_to_http_code() {
    let server = FakeServer::start(vec![Reply::raw(502, "text/html", b"<h1>Bad gateway</h1>")]);
    let err = server.client().account().usage().unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (502, "HTTP_502"));
    assert!(err.message.contains("Bad gateway"));
    assert!(err.retryable);
}

#[test]
fn maps_dropped_connection_to_network_error() {
    let server = FakeServer::start(vec![Reply::Drop]);
    let err = server.client().account().usage().unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (0, "NETWORK_ERROR"));
    assert!(err.retryable);
}

#[test]
fn unreachable_server_is_network_error() {
    let client = Client::builder()
        .api_key("k")
        .base_url("http://127.0.0.1:1")
        .max_retries(0)
        .build()
        .unwrap();
    let err = client.account().usage().unwrap_err();
    assert_eq!(err.code, "NETWORK_ERROR");
}

#[test]
fn request_timeout_maps_to_timeout_and_is_not_retried() {
    let server = FakeServer::start(vec![
        Reply::json(200, json!({})).delay(Duration::from_millis(800)),
        Reply::json(200, json!({})),
    ]);
    let client = Client::builder()
        .api_key("k")
        .base_url(&server.url)
        .timeout(Duration::from_millis(200))
        .max_retries(2)
        .build()
        .unwrap();
    let err = client.account().usage().unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (0, "TIMEOUT"));
    assert!(!err.retryable);
    assert_eq!(server.requests().len(), 1);
}

// ---------- retries ----------

#[test]
fn get_retries_retryable_errors_then_succeeds() {
    let server = FakeServer::start(vec![
        error_reply(503, "UNAVAILABLE").header("Retry-After", "0"),
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        Reply::json(200, json!({ "credits": { "available": 1 } })),
    ]);
    let usage = server.client_with(2).account().usage().unwrap();
    assert_eq!(usage.credits.available, 1);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn get_gives_up_after_max_retries() {
    let server = FakeServer::start(vec![
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        Reply::json(200, json!({})),
    ]);
    let err = server.client_with(2).account().usage().unwrap_err();
    assert_eq!(err.code, "RATE_LIMITED");
    assert_eq!(server.requests().len(), 3, "1 try + 2 retries");
}

#[test]
fn retry_without_retry_after_backs_off_half_a_second() {
    let server = FakeServer::start(vec![
        error_reply(500, "INTERNAL"),
        Reply::json(200, json!({})),
    ]);
    let started = Instant::now();
    server.client_with(1).account().usage().unwrap();
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(480), "waited {waited:?}");
    assert!(waited < Duration::from_millis(1500), "waited {waited:?}");
}

#[test]
fn retry_after_header_is_honoured() {
    let server = FakeServer::start(vec![
        error_reply(429, "RATE_LIMITED").header("Retry-After", "1"),
        Reply::json(200, json!({})),
    ]);
    let started = Instant::now();
    server.client_with(1).account().usage().unwrap();
    assert!(started.elapsed() >= Duration::from_millis(950));
}

#[test]
fn network_error_is_retried_for_get() {
    let server = FakeServer::start(vec![Reply::Drop, Reply::json(200, json!({}))]);
    server.client_with(1).account().usage().unwrap();
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn client_errors_are_not_retried() {
    let server = FakeServer::start(vec![
        error_reply(401, "INVALID_API_KEY"),
        Reply::json(200, json!({})),
    ]);
    let err = server.client_with(2).account().usage().unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (401, "INVALID_API_KEY"));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn delete_is_retried() {
    let server = FakeServer::start(vec![
        error_reply(503, "UNAVAILABLE").header("Retry-After", "0"),
        Reply::json(200, json!({ "removed": true })),
    ]);
    assert!(server.client_with(2).batches().delete(JOB).unwrap().removed);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn post_transcript_retries_with_the_same_idempotency_key() {
    let server = FakeServer::start(vec![
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        error_reply(503, "UNAVAILABLE").header("Retry-After", "0"),
        Reply::json(200, success_body(JOB)),
    ]);
    let r = server
        .client_with(2)
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap();
    assert_eq!(r.status, "success");
    let reqs = server.requests();
    assert_eq!(reqs.len(), 3);
    let keys: Vec<_> = reqs
        .iter()
        .map(|r| r.header("idempotency-key").unwrap().to_string())
        .collect();
    assert_eq!(keys[0], keys[1]);
    assert_eq!(keys[1], keys[2]);
}

#[test]
fn each_call_gets_a_fresh_idempotency_key() {
    let server = FakeServer::start(vec![
        Reply::json(200, success_body(JOB)),
        Reply::json(200, success_body(JOB)),
    ]);
    let client = server.client();
    client.transcripts().get("a", fast_get()).unwrap();
    client
        .transcripts()
        .submit("a", SubmitOptions::default())
        .unwrap();
    let reqs = server.requests();
    assert_ne!(
        reqs[0].header("idempotency-key"),
        reqs[1].header("idempotency-key")
    );
}

#[test]
fn post_batch_is_never_retried() {
    let server = FakeServer::start(vec![
        error_reply(503, "UNAVAILABLE").header("Retry-After", "0"),
        Reply::json(202, json!({ "batch": { "id": JOB, "status": "pending" } })),
    ]);
    let err = server
        .client_with(2)
        .batches()
        .create(CreateBatchOptions::items(["jNQXAC9IVRw"]))
        .unwrap_err();
    assert_eq!(err.code, "UNAVAILABLE");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn post_batch_retry_is_never_retried() {
    let server = FakeServer::start(vec![
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        Reply::json(
            200,
            json!({ "batch": { "id": JOB }, "retried": 1, "credits": 1 }),
        ),
    ]);
    let err = server.client_with(2).batches().retry(JOB).unwrap_err();
    assert_eq!(err.code, "RATE_LIMITED");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn submit_retries_with_the_same_idempotency_key() {
    // submit carries an Idempotency-Key, so it follows the same retry rule as get.
    let server = FakeServer::start(vec![
        error_reply(503, "UNAVAILABLE").header("Retry-After", "0"),
        Reply::json(202, job_body("pending", JOB)),
    ]);
    let resp = server
        .client_with(2)
        .transcripts()
        .submit("jNQXAC9IVRw", SubmitOptions::default().wait_ms(0))
        .unwrap();
    assert!(
        matches!(&resp, TranscriptResponse::Job(j) if j.job_id == JOB && j.status == "pending")
    );
    let reqs = server.requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(
        reqs[0].header("idempotency-key"),
        reqs[1].header("idempotency-key")
    );
    assert_eq!(reqs[1].json()["waitMs"], json!(0));
}

// ---------- 202 polling ----------

#[test]
fn get_polls_a_202_job_until_success() {
    let server = FakeServer::start(vec![
        Reply::json(202, job_body("pending", JOB)),
        Reply::json(200, job_body("processing", JOB)),
        Reply::json(200, success_body(JOB)),
    ]);
    let r = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap();
    assert_eq!(r.status, "success");
    let reqs = server.requests();
    assert_eq!(reqs.len(), 3);
    assert_eq!(reqs[1].method, "GET");
    assert_eq!(reqs[1].path, format!("/v1/transcript/job/{JOB}"));
    assert_eq!(reqs[2].path, format!("/v1/transcript/job/{JOB}"));
}

#[test]
fn failed_job_raises_error_code_from_job() {
    let server = FakeServer::start(vec![
        Reply::json(202, job_body("pending", JOB)),
        Reply::json(
            200,
            json!({ "status": "failed", "jobId": JOB, "error": { "code": "NO_TRANSCRIPT", "message": "no captions" } }),
        ),
    ]);
    let err = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap_err();
    assert_eq!(err.code, "NO_TRANSCRIPT");
    assert_eq!(err.message, "no captions");
    assert_eq!(err.job_id(), Some(JOB));
}

#[test]
fn failed_job_without_code_is_transcript_failed() {
    let server = FakeServer::start(vec![
        Reply::json(202, job_body("pending", JOB)),
        Reply::json(200, json!({ "status": "failed", "jobId": JOB })),
    ]);
    let err = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap_err();
    assert_eq!(err.code, "TRANSCRIPT_FAILED");
}

#[test]
fn polling_times_out_with_job_id() {
    let server = FakeServer::start(
        std::iter::once(Reply::json(202, job_body("pending", JOB)))
            .chain((0..200).map(|_| Reply::json(200, job_body("processing", JOB))))
            .collect(),
    );
    let started = Instant::now();
    let err = server
        .client()
        .transcripts()
        .get(
            "jNQXAC9IVRw",
            GetOptions::default()
                .timeout(Duration::from_millis(300))
                .poll_interval(Duration::from_millis(50)),
        )
        .unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (0, "TIMEOUT"));
    assert_eq!(err.job_id(), Some(JOB));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn rate_limit_while_polling_waits_and_continues() {
    let server = FakeServer::start(vec![
        Reply::json(202, job_body("pending", JOB)),
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        Reply::json(200, success_body(JOB)),
    ]);
    // max_retries = 0: the 429 reaches the polling loop, which must not fail.
    let r = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap();
    assert_eq!(r.status, "success");
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn other_polling_errors_propagate() {
    let server = FakeServer::start(vec![
        Reply::json(202, job_body("pending", JOB)),
        error_reply(404, "NOT_FOUND"),
    ]);
    let err = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (404, "NOT_FOUND"));
}

#[test]
fn submit_returns_first_response_untouched() {
    let server = FakeServer::start(vec![
        Reply::json(200, success_body(JOB)),
        Reply::json(202, job_body("pending", JOB)),
        Reply::json(200, job_body("processing", JOB)),
    ]);
    let client = server.client();
    let t = client.transcripts();
    assert!(matches!(
        t.submit("a", SubmitOptions::default()).unwrap(),
        TranscriptResponse::Result(r) if r.status == "success"
    ));
    let job = t.submit("a", SubmitOptions::default()).unwrap();
    assert_eq!(job.status(), "pending");
    assert_eq!(job.job_id(), Some(JOB));
    assert_eq!(t.job(JOB).unwrap().status(), "processing");
    assert_eq!(server.requests().len(), 3, "submit never polls");
}

#[test]
fn failed_post_keeps_job_id_in_details() {
    let server = FakeServer::start(vec![Reply::json(
        502,
        json!({ "error": { "code": "UNAVAILABLE", "message": "Extraction failed.", "jobId": JOB } }),
    )]);
    let err = server
        .client()
        .transcripts()
        .get("jNQXAC9IVRw", fast_get())
        .unwrap_err();
    assert_eq!(err.job_id(), Some(JOB));
}

// ---------- batches ----------

#[test]
fn batch_create_requires_exactly_one_source_locally() {
    let server = FakeServer::start(vec![]);
    let client = server.client();
    let b = client.batches();
    for opts in [
        CreateBatchOptions::default(),
        CreateBatchOptions {
            items: Some(vec!["a".into()]),
            playlist: Some("PL1".into()),
            ..Default::default()
        },
        CreateBatchOptions {
            playlist: Some("PL1".into()),
            channel: Some("@x".into()),
            ..Default::default()
        },
        CreateBatchOptions::items(Vec::<String>::new()),
    ] {
        let err = b.create(opts).unwrap_err();
        assert_eq!((err.status, err.code.as_str()), (0, "INVALID_REQUEST"));
    }
    assert!(server.requests().is_empty(), "nothing is sent");
}

#[test]
fn batch_create_wraps_items_and_returns_the_batch() {
    let server = FakeServer::start(vec![Reply::json(
        202,
        json!({ "batch": { "id": JOB, "status": "pending", "counts": { "total": 2, "pending": 2 } } }),
    )]);
    let batch = server
        .client()
        .batches()
        .create(
            CreateBatchOptions::items(["https://youtu.be/a", "https://youtu.be/b"])
                .language("en")
                .name("n"),
        )
        .unwrap();
    assert_eq!(batch.id, JOB);
    assert_eq!(batch.counts.unwrap().total, 2);
    let r = &server.requests()[0];
    assert_eq!(r.path, "/v1/batch");
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.header("idempotency-key"), None);
    assert_eq!(
        r.json(),
        json!({ "items": [{ "url": "https://youtu.be/a" }, { "url": "https://youtu.be/b" }],
                "language": "en", "name": "n" })
    );
}

#[test]
fn batch_create_playlist_and_channel() {
    let server = FakeServer::start(vec![
        Reply::json(202, json!({ "batch": { "id": JOB } })),
        Reply::json(202, json!({ "batch": { "id": JOB } })),
    ]);
    let client = server.client();
    let b = client.batches();
    b.create(CreateBatchOptions::playlist("PL1").limit(5))
        .unwrap();
    b.create(CreateBatchOptions::channel("@x")).unwrap();
    let reqs = server.requests();
    assert_eq!(reqs[0].json(), json!({ "playlist": "PL1", "limit": 5 }));
    assert_eq!(reqs[1].json(), json!({ "channel": "@x" }));
}

#[test]
fn batch_get_wait_export_retry() {
    let server = FakeServer::start(vec![
        Reply::json(
            200,
            json!({ "batch": { "id": JOB, "status": "processing" }, "items": [] }),
        ),
        Reply::json(
            200,
            json!({ "batch": { "id": JOB, "status": "completed" },
                    "items": [{ "id": "i1", "status": "success", "externalId": "jNQXAC9IVRw" }],
                    "nextPageToken": "tok" }),
        ),
        Reply::raw(200, "application/zip", b"PK\x03\x04binary\xff"),
        Reply::json(
            200,
            json!({ "batch": { "id": JOB, "status": "pending" }, "retried": 2, "credits": 3 }),
        ),
    ]);
    let client = server.client();
    let b = client.batches();
    let page = b
        .wait(
            JOB,
            WaitOptions {
                timeout: Duration::from_secs(5),
                poll_interval: Duration::from_millis(10),
            },
        )
        .unwrap();
    assert_eq!(page.batch.status, "completed");
    assert_eq!(page.items[0].external_id.as_deref(), Some("jNQXAC9IVRw"));
    assert_eq!(page.next_page_token.as_deref(), Some("tok"));
    let zip = b.export(JOB, ExportOptions::default()).unwrap();
    assert_eq!(&zip[..2], b"PK");
    assert_eq!(*zip.last().unwrap(), 0xff, "bytes are not mangled");
    let retried = b.retry(JOB).unwrap();
    assert_eq!((retried.retried, retried.credits), (2, 3));
    let reqs = server.requests();
    assert_eq!(reqs[0].path, format!("/v1/batch/{JOB}"));
    assert_eq!(reqs[2].path, format!("/v1/batch/{JOB}/export?format=zip"));
    assert_eq!(reqs[3].method, "POST");
    assert_eq!(reqs[3].path, format!("/v1/batch/{JOB}/retry"));
}

#[test]
fn batch_get_sends_paging_params() {
    let server = FakeServer::start(vec![Reply::json(200, json!({ "batch": {}, "items": [] }))]);
    server
        .client()
        .batches()
        .get(
            JOB,
            GetBatchOptions {
                max_results: Some(50),
                page_token: Some("t k".into()),
            },
        )
        .unwrap();
    assert_eq!(
        server.requests()[0].path,
        format!("/v1/batch/{JOB}?maxResults=50&pageToken=t+k")
    );
}

#[test]
fn batch_wait_times_out() {
    let server = FakeServer::start(
        (0..200)
            .map(|_| {
                Reply::json(
                    200,
                    json!({ "batch": { "id": JOB, "status": "processing" }, "items": [] }),
                )
            })
            .collect(),
    );
    let err = server
        .client()
        .batches()
        .wait(
            JOB,
            WaitOptions {
                timeout: Duration::from_millis(200),
                poll_interval: Duration::from_millis(30),
            },
        )
        .unwrap_err();
    assert_eq!((err.status, err.code.as_str()), (0, "TIMEOUT"));
}

#[test]
fn batch_wait_survives_a_rate_limit() {
    let server = FakeServer::start(vec![
        error_reply(429, "RATE_LIMITED").header("Retry-After", "0"),
        Reply::json(
            200,
            json!({ "batch": { "id": JOB, "status": "failed" }, "items": [] }),
        ),
    ]);
    let page = server
        .client()
        .batches()
        .wait(
            JOB,
            WaitOptions {
                timeout: Duration::from_secs(5),
                poll_interval: Duration::from_millis(10),
            },
        )
        .unwrap();
    assert_eq!(page.batch.status, "failed");
}

#[test]
fn path_segments_are_percent_encoded() {
    let server = FakeServer::start(vec![Reply::json(200, json!({ "removed": true }))]);
    server.client().transcripts().delete("a/b c", None).unwrap();
    assert_eq!(
        server.requests()[0].path,
        "/v1/library/transcripts/youtube/a%2Fb%20c"
    );
}
