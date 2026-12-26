//! A fake Ollama that records what it is sent.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

pub type Requests = Arc<Mutex<Vec<Value>>>;

/// Answers each chat request with the first reply whose key is in the document.
pub fn ollama(replies: Vec<(&'static str, Value)>) -> (u16, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Requests::default();
    let log = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let reply = if first.starts_with("GET /api/tags ") {
                json!({"models": [
                    {"name": "qwen3.5:4b", "model": "qwen3.5:4b"},
                    {"name": "far", "model": "far", "remote_host": "https://ollama.com:443"}
                ]})
            } else {
                assert!(first.starts_with("POST /api/chat "), "{first}");
                let sent: Value = serde_json::from_slice(&body).unwrap();
                let messages = sent["messages"].to_string();
                let found = replies.iter().find(|(key, _)| messages.contains(key));
                log.lock().unwrap().push(sent);
                if messages.contains("SLOW") {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
                found.unwrap().1.clone()
            };
            let reply = reply.to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
        }
    });
    (port, requests)
}

pub fn says(reason: &str, content: &str) -> Value {
    json!({
        "model": "qwen3.5:4b", "created_at": "2026-12-10T00:00:00Z", "done": true, "done_reason": reason,
        "message": {"role": "assistant", "content": content},
        "prompt_eval_count": 1, "eval_count": 1
    })
}
