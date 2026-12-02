//! End-to-end check against a real API.
//!
//!     YTT_API_KEY=ytt_... cargo run --example e2e
//!
//! Prints one `ok <step>` line per step and exits non-zero on the first failure.

use std::process::exit;

use youtubetranscript_net::{
    Client, CreateBatchOptions, DownloadFormat, ExportOptions, GetOptions, ListOptions,
    TranscriptFormat, WaitOptions,
};

const VIDEO: &str = "jNQXAC9IVRw";

type Step = Result<(), String>;

fn ensure(cond: bool, msg: &str) -> Step {
    if cond {
        Ok(())
    } else {
        Err(msg.to_string())
    }
}

fn api<T>(r: youtubetranscript_net::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

fn run(name: &str, step: impl FnOnce() -> Step) {
    match step() {
        Ok(()) => println!("ok {name}"),
        Err(msg) => {
            eprintln!("FAIL {name}: {msg}");
            exit(1);
        }
    }
}

fn main() {
    let client = match Client::new() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("FAIL setup: {e}");
            exit(1);
        }
    };

    run("1 account.usage", || {
        let usage = api(client.account().usage())?;
        ensure(
            usage.raw["credits"]["available"].is_number(),
            "credits.available is not a number",
        )
    });

    run("2 transcripts.info", || {
        let info = api(client
            .transcripts()
            .info("https://www.youtube.com/watch?v=jNQXAC9IVRw"))?;
        ensure(
            info.title.as_deref().is_some_and(|t| !t.is_empty()),
            "title is empty",
        )
    });

    run("3 transcripts.get", || {
        let r = api(client.transcripts().get(VIDEO, GetOptions::default()))?;
        ensure(r.status == "success", "status is not success")?;
        let segments = r.transcript.map(|t| t.segments).unwrap_or_default();
        ensure(!segments.is_empty(), "no segments")?;
        ensure(segments[0].start.is_some(), "first segment has no start")
    });

    run("4 transcripts.get format=text", || {
        let r = api(client.transcripts().get(
            "https://youtu.be/jNQXAC9IVRw",
            GetOptions::default().format(TranscriptFormat::Text),
        ))?;
        ensure(
            r.text.as_deref().is_some_and(|t| !t.is_empty()),
            "text is empty",
        )
    });

    run("5 transcripts.download srt/vtt", || {
        let srt = api(client
            .transcripts()
            .download(VIDEO, DownloadFormat::Srt, None))?;
        ensure(srt.contains("-->"), "srt has no -->")?;
        let vtt = api(client
            .transcripts()
            .download(VIDEO, DownloadFormat::Vtt, None))?;
        ensure(vtt.starts_with("WEBVTT"), "vtt does not start with WEBVTT")
    });

    run("6 transcripts.list", || {
        let list = api(client
            .transcripts()
            .list(ListOptions::default().page_size(5)))?;
        ensure(
            list.raw["transcripts"].is_array(),
            "transcripts is not an array",
        )?;
        ensure(list.total >= 1, "total < 1")
    });

    run("7 batches create/wait/export/delete", || {
        let batch = api(client.batches().create(CreateBatchOptions::items([
            "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            "https://youtu.be/9bZkp7q19f0",
        ])))?;
        let page = api(client.batches().wait(&batch.id, WaitOptions::default()))?;
        ensure(
            page.batch.status == "completed",
            &format!("batch status is {}", page.batch.status),
        )?;
        let zip = api(client.batches().export(&batch.id, ExportOptions::default()))?;
        ensure(zip.starts_with(b"PK"), "export does not start with PK")?;
        let removed = api(client.batches().delete(&batch.id))?;
        ensure(removed.removed, "batch not removed")
    });

    run("8 errors", || {
        let err = client
            .transcripts()
            .get(
                "https://www.youtube.com/watch?v=xxxxxxxxxxx",
                GetOptions::default(),
            )
            .err()
            .ok_or("expected an error for an invalid video")?;
        ensure(
            err.code == "INVALID_VIDEO",
            &format!("code is {}", err.code),
        )?;
        ensure(err.status == 400, &format!("status is {}", err.status))?;
        ensure(err.request_id.is_some(), "no request id")?;

        let bad_key = format!("ytt_{}", "A".repeat(43));
        let bad = api(Client::builder().api_key(bad_key).build())?;
        let err = bad
            .account()
            .usage()
            .err()
            .ok_or("expected an error for a bad key")?;
        ensure(
            err.code == "INVALID_API_KEY",
            &format!("code is {}", err.code),
        )?;
        ensure(err.status == 401, &format!("status is {}", err.status))
    });

    run("9 missing key", || {
        std::env::remove_var("YTT_API_KEY");
        let err = Client::new()
            .err()
            .ok_or("expected API_KEY_REQUIRED, got a client")?;
        ensure(
            err.code == "API_KEY_REQUIRED",
            &format!("code is {}", err.code),
        )
    });
}
