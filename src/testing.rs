//! A fake Bot API on `127.0.0.1`, for the tests of the programs that use this crate: it answers each method with a
//! queued answer, else the method's standing one, else 200 with an empty `getUpdates` or `true`, and records every
//! request with its method and form.

use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

/// The answer of a method with no answer set.
const ANSWER: &str = r#"{"ok":true,"result":true}"#;
/// The answer of `getUpdates` with no answer set.
const NO_UPDATES: &str = r#"{"ok":true,"result":[]}"#;

/// One request the fake received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Its path, `/bot<token>/<method>`.
    pub path: String,
    /// The method, the path's last part.
    pub method: String,
    /// Its form's fields, decoded, in their order.
    pub form: Vec<(String, String)>,
}

/// What the fake answers and what it received.
#[derive(Default)]
struct State {
    /// Each method's standing answer, its status and body.
    standing: HashMap<String, (u16, String)>,
    /// Each method's answers to give once each, before the standing one.
    queued: HashMap<String, VecDeque<(u16, String)>>,
    /// Every request so far.
    requests: Vec<Request>,
}

/// A fake Bot API, serving until the test ends.
pub struct FakeApi {
    /// Its address, for [`crate::Bot::new`].
    url: String,
    /// What it answers and received, shared with its threads.
    state: Arc<Mutex<State>>,
}

/// Starting and steering the fake.
impl FakeApi {
    /// A fake on a free port of `127.0.0.1`, each connection served on a thread of its own.
    pub fn start() -> FakeApi {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port on 127.0.0.1");
        let url = format!("http://{}", listener.local_addr().expect("a bound address"));
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&shared);
                thread::spawn(move || serve(stream, &shared));
            }
        });
        FakeApi { url, state }
    }

    /// Its address, such as `http://127.0.0.1:40123`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The standing answer to `method`, from now on.
    pub fn reply(&self, method: &str, status: u16, body: &str) {
        let mut state = self.state.lock().expect("the fake's state");
        state
            .standing
            .insert(method.to_owned(), (status, body.to_owned()));
    }

    /// An answer to `method`, given once, after the answers queued before it.
    pub fn queue(&self, method: &str, status: u16, body: &str) {
        let mut state = self.state.lock().expect("the fake's state");
        state
            .queued
            .entry(method.to_owned())
            .or_default()
            .push_back((status, body.to_owned()));
    }

    /// Every request so far, in the order received.
    pub fn requests(&self) -> Vec<Request> {
        self.state
            .lock()
            .expect("the fake's state")
            .requests
            .clone()
    }

    /// The texts of every `sendMessage` so far, in order.
    pub fn texts(&self) -> Vec<String> {
        self.requests()
            .iter()
            .filter(|request| request.method == "sendMessage")
            .flat_map(|request| request.form.clone())
            .filter(|(key, _)| key == "text")
            .map(|(_, value)| value)
            .collect()
    }
}

/// Reads one request from `stream`, records it, and answers it as `state` says, closing the connection.
fn serve(mut stream: TcpStream, state: &Mutex<State>) {
    let mut received = Vec::new();
    let mut buffer = [0_u8; 4096];
    let head_end = loop {
        if let Some(end) = find(&received, b"\r\n\r\n") {
            break end;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => received.extend_from_slice(&buffer[..read]),
        }
    };
    let head = String::from_utf8_lossy(&received[..head_end]).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    let mut body = received[head_end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => body.extend_from_slice(&buffer[..read]),
        }
    }
    let path = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default()
        .to_owned();
    let method = path.rsplit('/').next().unwrap_or_default().to_owned();
    let form = String::from_utf8_lossy(&body)
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(key), decode(value))
        })
        .collect();
    let (status, answer) = {
        let mut state = state.lock().expect("the fake's state");
        state.requests.push(Request {
            path,
            method: method.clone(),
            form,
        });
        let queued = state.queued.get_mut(&method).and_then(VecDeque::pop_front);
        queued
            .or_else(|| state.standing.get(&method).cloned())
            .unwrap_or_else(|| {
                let body = if method == "getUpdates" {
                    NO_UPDATES
                } else {
                    ANSWER
                };
                (200, body.to_owned())
            })
    };
    let response = format!(
        "HTTP/1.1 {status} Fake\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

/// Where `needle` first stands in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// A form field's text with `+` as a space and `%XX` as its byte.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}
