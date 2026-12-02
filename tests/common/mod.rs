#![allow(dead_code)]
//! A tiny scripted HTTP server for the unit tests: replies are served in
//! order, every request is recorded. No network beyond 127.0.0.1.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use youtubetranscript_net::Client;

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    /// Path including the query string.
    pub path: String,
    /// Header names are lower-cased.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(&name.to_lowercase()).map(String::as_str)
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

pub enum Reply {
    Http {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        delay: Duration,
    },
    /// Close the connection without answering.
    Drop,
}

impl Reply {
    pub fn json(status: u16, value: serde_json::Value) -> Self {
        Reply::Http {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: value.to_string().into_bytes(),
            delay: Duration::ZERO,
        }
    }

    pub fn raw(status: u16, content_type: &str, body: &[u8]) -> Self {
        Reply::Http {
            status,
            headers: vec![("Content-Type".into(), content_type.into())],
            body: body.to_vec(),
            delay: Duration::ZERO,
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        if let Reply::Http { headers, .. } = &mut self {
            headers.push((name.into(), value.into()));
        }
        self
    }

    pub fn delay(mut self, d: Duration) -> Self {
        if let Reply::Http { delay, .. } = &mut self {
            *delay = d;
        }
        self
    }
}

pub fn error_reply(status: u16, code: &str) -> Reply {
    Reply::json(
        status,
        serde_json::json!({ "error": { "code": code, "message": format!("{code} happened") } }),
    )
}

pub struct FakeServer {
    pub url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
    handle: Option<JoinHandle<()>>,
}

impl FakeServer {
    pub fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (reqs, stop2) = (requests.clone(), stop.clone());
        let handle = thread::spawn(move || {
            let mut replies = replies.into_iter();
            for stream in listener.incoming() {
                if stop2.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let Some(rec) = read_request(&stream) else {
                    continue;
                };
                reqs.lock().unwrap().push(rec);
                let reply = replies.next().unwrap_or_else(|| {
                    error_reply(500, "SCRIPT_EXHAUSTED").header("Retry-After", "0")
                });
                respond(stream, reply);
            }
        });
        FakeServer {
            url: format!("http://{addr}"),
            requests,
            stop,
            addr,
            handle: Some(handle),
        }
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }

    pub fn client(&self) -> Client {
        self.client_with(0)
    }

    pub fn client_with(&self, max_retries: u32) -> Client {
        Client::builder()
            .api_key("ytt_test_key")
            .base_url(&self.url)
            .max_retries(max_retries)
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn read_request(stream: &TcpStream) -> Option<Recorded> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).ok()?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    let len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).ok()?;
    Some(Recorded {
        method,
        path,
        headers,
        body,
    })
}

fn respond(mut stream: TcpStream, reply: Reply) {
    match reply {
        Reply::Drop => {}
        Reply::Http {
            status,
            headers,
            body,
            delay,
        } => {
            thread::sleep(delay);
            let mut out = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n");
            for (k, v) in headers {
                out.push_str(&format!("{k}: {v}\r\n"));
            }
            out.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
            let _ = stream.write_all(out.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    }
}

pub fn success_body(job_id: &str) -> serde_json::Value {
    serde_json::json!({
        "status": "success", "jobId": job_id, "cached": false, "language": "en", "format": "json",
        "lengthSeconds": 19, "lengthText": "0:19",
        "transcript": {
            "platform": "youtube", "externalId": "jNQXAC9IVRw", "lang": "en", "origin": "original",
            "title": "Me at the zoo", "channel": "jawed", "durationSec": 19,
            "segments": [{ "text": "All right, so here we are", "start": 1.2, "duration": 2.1 }],
            "someFutureField": 1
        },
        "unknownTopLevel": true
    })
}

pub fn job_body(status: &str, job_id: &str) -> serde_json::Value {
    serde_json::json!({ "status": status, "jobId": job_id, "stage": "caption_fetch" })
}
