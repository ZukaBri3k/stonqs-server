//! A real server on loopback ports over a data folder of its own, and a client that reads every
//! status instead of failing on 4xx.
#![allow(dead_code, reason = "each test binary uses its own part of the support")]

use serde_json::Value;
use sq_server::Running;
use sq_server::config::{Config, PasswordSource, Web};
use std::path::{Path, PathBuf};

pub const PASSWORD: &str = "correct horse battery";

/// A fresh, empty folder under the system's temp dir; removed when dropped.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(what: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("sq-server-{what}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn config(data: &Path, password: &str, web_root: Option<&Path>) -> Config {
    Config {
        password: PasswordSource::Plain(password.into()),
        data_dir: data.to_path_buf(),
        api_addr: "127.0.0.1:0".parse().unwrap(),
        web: web_root.map(|root| Web {
            addr: "127.0.0.1:0".parse().unwrap(),
            root: root.to_path_buf(),
        }),
    }
}

pub fn start(data: &Path) -> Running {
    sq_server::start(config(data, PASSWORD, None)).unwrap()
}

/// A client signed in on the server's API port.
pub fn logged_in(server: &Running) -> Client {
    let mut client = Client::to(server.api_addr());
    assert_eq!(client.login(PASSWORD).status, 200);
    client
}

pub struct Client {
    agent: ureq::Agent,
    base: String,
    pub cookie: Option<String>,
    pub token: Option<String>,
}

pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

impl Client {
    pub fn to(addr: std::net::SocketAddr) -> Client {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        Client {
            agent,
            base: format!("http://{addr}"),
            cookie: None,
            token: None,
        }
    }

    pub fn get(&self, path: &str) -> Answer {
        let mut request = self.agent.get(format!("{}{path}", self.base));
        if let Some(cookie) = &self.cookie {
            request = request.header("cookie", cookie);
        }
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        read(request.call())
    }

    pub fn post(&self, path: &str, body: &Value) -> Answer {
        self.post_raw(path, body.to_string())
    }

    pub fn post_raw(&self, path: &str, body: String) -> Answer {
        let mut request = self
            .agent
            .post(format!("{}{path}", self.base))
            .header("content-type", "application/json");
        if let Some(cookie) = &self.cookie {
            request = request.header("cookie", cookie);
        }
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        read(request.send(body))
    }

    /// The status, or `None` when the server closed the connection before reading it all.
    pub fn post_status(&self, path: &str, body: String) -> Option<u16> {
        let mut request = self.agent.post(format!("{}{path}", self.base));
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        request.send(body).ok().map(|r| r.status().as_u16())
    }

    /// Every `event:` line and its `data:` line from `/api/events`, as `"<event> <data>"`, read on a
    /// thread of its own; the stream ends when the server or the test does.
    pub fn events(&self) -> std::sync::mpsc::Receiver<String> {
        let mut request = self.agent.get(format!("{}/api/events", self.base));
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let (send, receive) = std::sync::mpsc::channel();
        let response = request.call().expect("the event stream opens");
        assert_eq!(response.status().as_u16(), 200);
        std::thread::spawn(move || {
            use std::io::BufRead;
            let mut body = response.into_body();
            let mut event = String::new();
            for line in std::io::BufReader::new(body.as_reader()).lines() {
                let Ok(line) = line else { return };
                if let Some(name) = line.strip_prefix("event: ") {
                    event = name.to_string();
                } else if let Some(data) = line.strip_prefix("data: ")
                    && send.send(format!("{event} {data}")).is_err()
                {
                    return;
                }
            }
        });
        receive
    }

    /// Logs in on whichever port this client talks to and keeps what that port hands back.
    pub fn login(&mut self, password: &str) -> Answer {
        let answer = self.post(
            "/api/login",
            &serde_json::json!({ "password": password, "device": "test" }),
        );
        if let Some(set) = answer.header("set-cookie") {
            self.cookie = set.split(';').next().map(str::to_string);
        }
        if answer.status == 200
            && let Some(token) = answer.json().get("token").and_then(Value::as_str)
        {
            self.token = Some(token.to_string());
        }
        answer
    }

    /// A command as the frontend sends it: `{ ok }` or `{ err }` in the body.
    pub fn command(&self, name: &str, args: Value) -> Answer {
        self.post(&format!("/api/{name}"), &args)
    }
}

fn read(result: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Answer {
    let mut response = result.expect("the server answers");
    let headers = response
        .headers()
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_str().unwrap_or_default().to_string()))
        .collect();
    Answer {
        status: response.status().as_u16(),
        headers,
        body: response.body_mut().read_to_string().unwrap_or_default(),
    }
}
