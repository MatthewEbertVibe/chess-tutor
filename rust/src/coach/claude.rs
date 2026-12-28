//! Asking Claude. The Claude Code program is used when it is installed, so the student's own Claude
//! login pays for it; otherwise an `ANTHROPIC_API_KEY` reaches the Messages API.

use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::prompt::SYSTEM;
use crate::system;

const API_MODEL: &str = "claude-opus-5-6";
const PATIENCE: Duration = Duration::from_secs(180);
/// Claude Code without tools, saved sessions or MCP servers: only a question and an answer.
const FLAGS: [&str; 9] = [
    "-p",
    "--output-format",
    "text",
    "--effort",
    "low",
    "--strict-mcp-config",
    "--no-session-persistence",
    "--tools",
    "",
];

pub struct News {
    pub seq: u64,
    pub answer: Result<String, String>,
}

/// How Claude is reached on this computer.
#[derive(Clone)]
pub enum Route {
    ClaudeCode(PathBuf),
    /// The Messages API, with this key.
    Api(String),
    Nowhere,
}

impl Route {
    pub fn find() -> Self {
        // npm installs `claude.cmd`; Rust runs batch files, and quotes their arguments safely.
        let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
        // The native installer's folder, which a fresh install may not have on PATH yet.
        let native = || Some(env::home_dir()?.join(".local/bin").join(names[0])).filter(|p| p.is_file());
        if let Some(path) = system::which(names).or_else(native) {
            return Self::ClaudeCode(path);
        }
        match env::var("ANTHROPIC_API_KEY") {
            Ok(key) if !key.trim().is_empty() => Self::Api(key.trim().to_owned()),
            _ => Self::Nowhere,
        }
    }

    /// What to call it, or `None` when Claude cannot be reached.
    pub fn label(&self) -> Option<&'static str> {
        match self {
            Self::ClaudeCode(_) => Some("Claude Code"),
            Self::Api(_) => Some("Claude API"),
            Self::Nowhere => None,
        }
    }
}

/// Answers one question at a time: a newer one replaces any still being answered.
pub struct Claude {
    route: Route,
    /// A folder of the app's own, so Claude Code does not pick up instructions from wherever the app
    /// was started.
    work_dir: PathBuf,
    latest: Arc<AtomicU64>,
    tell: Arc<dyn Fn(News) + Send + Sync>,
}

impl Claude {
    pub fn new(route: Route, work_dir: PathBuf, tell: impl Fn(News) + Send + Sync + 'static) -> Self {
        Self { route, work_dir, latest: Arc::default(), tell: Arc::new(tell) }
    }

    pub fn ask(&self, seq: u64, prompt: String) {
        self.latest.store(seq, Ordering::Relaxed);
        let (route, latest, tell) = (self.route.clone(), Arc::clone(&self.latest), Arc::clone(&self.tell));
        let work_dir = self.work_dir.clone();
        thread::spawn(move || {
            let answer = match route {
                Route::ClaudeCode(path) => {
                    let mut cmd = system::command(path);
                    cmd.args(FLAGS).args(["--system-prompt", SYSTEM]).current_dir(work_dir);
                    converse(cmd, &prompt, || latest.load(Ordering::Relaxed) == seq)
                }
                Route::Api(key) => ask_api(&key, &prompt),
                Route::Nowhere => Err("Claude is not connected. Install Claude Code from claude.com/claude-code and sign in, or set ANTHROPIC_API_KEY, then restart this app.".to_owned()),
            };
            tell(News { seq, answer });
        });
    }
}

/// Feeds Claude Code its question and collects its answer, giving up once `wanted` says no.
fn converse(mut cmd: Command, input: &str, wanted: impl Fn() -> bool) -> Result<String, String> {
    let spawned = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = spawned.map_err(|e| format!("Could not start Claude Code ({e})."))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A program that stops early explains itself in its output.
        let _ = stdin.write_all(input.as_bytes());
    }
    let out = collect(child.stdout.take());
    let err = collect(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if wanted() && started.elapsed() < PATIENCE => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Claude took too long to answer.".to_owned());
            }
        }
    };
    let out = out.join().unwrap_or_default();
    let text = out.trim();
    if status.success() {
        return if text.is_empty() { Err("Claude sent an empty answer.".to_owned()) } else { Ok(text.to_owned()) };
    }
    // A failed program explains itself on either stream.
    let why = format!("{text}\n{}", err.join().unwrap_or_default());
    Err(match why.trim() {
        "" => "Claude Code stopped without an answer.".to_owned(),
        why if why.contains("/login") => {
            "Claude Code is not signed in. Open a terminal, run claude, sign in, then ask again.".to_owned()
        }
        why => format!("Claude Code: {why}"),
    })
}

/// Reads a stream to its end on another thread, so that neither stream can fill up and block.
fn collect(stream: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn ask_api(key: &str, prompt: &str) -> Result<String, String> {
    let unreachable = |e: ureq::Error| format!("The Claude API could not be reached: {e}.");
    let body = json!({
        "model": API_MODEL,
        "max_tokens": 16000,
        "output_config": { "effort": "low" },
        "fallbacks": "default",
        "system": SYSTEM,
        "messages": [{ "role": "user", "content": prompt }],
    });
    let mut reply = system::web(PATIENCE)
        .post("https://api.anthropic.com/v1/messages")
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01")
        .header("x-api-key", key)
        .send_json(body)
        .map_err(unreachable)?;
    let status = reply.status().as_u16();
    let body = reply.body_mut().read_to_string().map_err(unreachable)?;
    read_api(&body, status)
}

fn read_api(body: &str, status: u16) -> Result<String, String> {
    let reply: Value = serde_json::from_str(body)
        .map_err(|_| format!("The Claude API answered {status} with something this app cannot read."))?;
    if status != 200 {
        let why = reply["error"]["message"].as_str().unwrap_or("no reason given");
        return Err(format!("The Claude API answered {status}: {why}"));
    }
    if reply["stop_reason"] == "refusal" {
        return Err("Claude declined to answer that.".to_owned());
    }
    let blocks = reply["content"].as_array().map_or(&[][..], Vec::as_slice);
    let text: String = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
    match text.trim() {
        "" => Err("Claude sent an empty answer.".to_owned()),
        text => Ok(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_replies_give_text_refusals_and_errors() {
        let good =
            r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"Hi "}],"stop_reason":"end_turn"}"#;
        assert_eq!(read_api(good, 200).unwrap(), "Hi");
        assert!(read_api(r#"{"content":[],"stop_reason":"refusal"}"#, 200).is_err());
        let bad = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        assert_eq!(read_api(bad, 401).unwrap_err(), "The Claude API answered 401: invalid x-api-key");
        assert!(read_api("<html>", 502).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn an_answer_comes_back_from_a_program_and_an_unwanted_one_is_stopped() {
        assert_eq!(converse(Command::new("cat"), "hello", || true).unwrap(), "hello");
        let mut slow = Command::new("sleep");
        slow.arg("20");
        let started = Instant::now();
        assert!(converse(slow, "", || false).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
        let mut signed_out = Command::new("sh");
        signed_out.args(["-c", "echo 'Please run /login'; exit 1"]);
        assert!(converse(signed_out, "", || true).unwrap_err().contains("not signed in"));
    }
}
