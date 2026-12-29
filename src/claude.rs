use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::child::{self, Job};
use crate::fault::{Res, wrong};
use crate::parts;
use crate::py::cut;
use crate::store;

const SERVER: &str = "pc";
const HOOK: &str = "hook_0";
const PATIENCE: Duration = Duration::from_secs(60);

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub shape: Value,
}

#[derive(Default)]
pub struct Options {
    pub prompt: String,
    pub model: &'static str,
    pub effort: &'static str,
    pub turns: u32,
    pub tools: Vec<Tool>,
    pub partial: bool,
    pub folder: PathBuf,
    pub env: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum Event {
    Said(Value),
    Call { id: String, name: String, input: Value, message: Value },
    AfterTool { id: String },
    Gone(String),
}

type Waiting = Arc<Mutex<HashMap<String, Sender<Result<Value, String>>>>>;
type Pipe = Arc<Mutex<Option<ChildStdin>>>;

#[derive(Clone)]
pub struct Wire {
    pipe: Pipe,
    waiting: Waiting,
    count: Arc<AtomicU64>,
    job: Arc<Mutex<Job>>,
}

impl Wire {
    fn write(&self, line: &Value) -> Res<()> {
        let mut pipe = self.pipe.lock().unwrap();
        let Some(pipe) = pipe.as_mut() else { return wrong("Claude Code has closed") };
        pipe.write_all(format!("{line}\n").as_bytes())?;
        Ok(pipe.flush()?)
    }

    fn order(&self, request: Value) -> Res<Receiver<Result<Value, String>>> {
        let id = format!("req_{}_{}", self.count.fetch_add(1, Ordering::Relaxed) + 1, crate::alerts::short_id());
        let (tell, told) = channel();
        self.waiting.lock().unwrap().insert(id.clone(), tell);
        self.write(&json!({ "type": "control_request", "request_id": id, "request": request }))?;
        Ok(told)
    }

    fn reply(&self, id: &str, response: Value) -> Res<()> {
        self.write(&json!({ "type": "control_response", "response": { "subtype": "success", "request_id": id, "response": response } }))
    }

    pub fn interrupt(&self) {
        let _ = self.order(json!({ "subtype": "interrupt" }));
    }

    pub fn effort(&self, level: &str) {
        let _ = self.order(json!({ "subtype": "apply_flag_settings", "settings": { "effortLevel": level } }));
    }

    pub fn end(&self) {
        self.pipe.lock().unwrap().take();
        self.job.lock().unwrap().end();
    }
}

pub struct Client {
    pub wire: Wire,
    pub account: Value,
    pub kept: String,
    pub written_for: String,
    inbox: Receiver<Event>,
    dropped: Arc<Mutex<HashSet<String>>>,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.wire.end();
    }
}

pub fn find() -> Option<PathBuf> {
    let name = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let home = store::home();
    let usual = [".local/bin", ".claude/local", ".npm-global/bin", "node_modules/.bin", ".yarn/bin"].map(|place| home.join(place).join(&name));
    child::on_path("claude").into_iter().chain(usual).find(|path| path.is_file()).or_else(|| parts::ready("claude"))
}

fn arguments(options: &Options) -> Vec<OsString> {
    let mut made = vec!["--output-format".into(), "stream-json".into(), "--verbose".into(), format!("--system-prompt={}", options.prompt), "--tools=".into()];
    if !options.tools.is_empty() {
        let names: Vec<String> = options.tools.iter().map(|tool| format!("mcp__{SERVER}__{}", tool.name)).collect();
        made.push(format!("--allowedTools={}", names.join(",")));
        made.extend(["--mcp-config".into(), json!({ "mcpServers": { SERVER: { "type": "sdk", "name": SERVER } } }).to_string()]);
    }
    made.extend([format!("--max-turns={}", options.turns), format!("--model={}", options.model), "--permission-mode=dontAsk".into()]);
    if options.partial {
        made.push("--include-partial-messages".into());
    }
    made.extend(["--strict-mcp-config", "--setting-sources=", "--effort", options.effort, "--no-session-persistence", "--input-format", "stream-json"].map(String::from));
    made.into_iter().map(OsString::from).collect()
}

pub fn is_ours(name: &str) -> bool {
    let name = name.to_uppercase();
    ["ANTHROPIC_", "CLAUDE", "AWS_BEARER_TOKEN_BEDROCK"].iter().any(|start| name.starts_with(start))
}

fn server(message: &Value, tools: &Value) -> Value {
    let id = &message["id"];
    let result = match message["method"].as_str().unwrap_or("") {
        "initialize" => json!({ "protocolVersion": message["params"]["protocolVersion"], "capabilities": { "tools": {} }, "serverInfo": { "name": SERVER, "version": "1.0.0" } }),
        "tools/list" => json!({ "tools": tools }),
        "ping" => json!({}),
        _ if id.is_null() => return json!({ "jsonrpc": "2.0", "result": {} }),
        other => return json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {other}") } }),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn listen(out: impl std::io::Read, wire: &Wire, tools: &Value, tell: &Sender<Event>, dropped: &Mutex<HashSet<String>>) {
    for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
        let Ok(line) = serde_json::from_slice::<Value>(&line) else { continue };
        let id = line["request_id"].as_str().unwrap_or("").to_string();
        match line["type"].as_str().unwrap_or("") {
            "control_response" => {
                let answer = &line["response"];
                if let Some(waiting) = wire.waiting.lock().unwrap().remove(answer["request_id"].as_str().unwrap_or("")) {
                    let _ = waiting.send(if answer["subtype"] == "error" { Err(answer["error"].as_str().unwrap_or("Unknown error").into()) } else { Ok(answer["response"].clone()) });
                }
            }
            "control_cancel_request" => {
                dropped.lock().unwrap().insert(id);
            }
            "control_request" => {
                let (request, message) = (&line["request"], &line["request"]["message"]);
                let kind = request["subtype"].as_str().unwrap_or("");
                let sent = match kind {
                    "mcp_message" if message["method"] == "tools/call" => tell
                        .send(Event::Call { id, name: message["params"]["name"].as_str().unwrap_or("").into(), input: message["params"]["arguments"].clone(), message: message["id"].clone() })
                        .is_ok(),
                    "mcp_message" => wire.reply(&id, json!({ "mcp_response": server(message, tools) })).is_ok(),
                    "hook_callback" => tell.send(Event::AfterTool { id }).is_ok(),
                    _ => wire.write(&json!({ "type": "control_response", "response": { "subtype": "error", "request_id": id, "error": format!("Unsupported control request subtype: {kind}") } })).is_ok(),
                };
                if !sent {
                    return;
                }
            }
            _ => {
                if tell.send(Event::Said(line)).is_err() {
                    return;
                }
            }
        }
    }
}

impl Client {
    pub fn open(options: &Options) -> Res<Self> {
        let Some(program) = find() else { return wrong("Claude Code isn't on this computer. Install it from claude.com/claude-code, sign in, then ask me again.") };
        Self::with(&program, options)
    }

    pub fn with(program: &Path, options: &Options) -> Res<Self> {
        let mut command = child::quiet(program);
        for (name, _) in std::env::vars_os() {
            if name.to_str().is_some_and(is_ours) {
                command.env_remove(name);
            }
        }
        command.args(arguments(options)).envs(options.env.iter().cloned()).env("CLAUDE_CODE_ENTRYPOINT", "sdk-py").current_dir(&options.folder);
        let mut job = Job(command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?);
        let (Some(pipe), Some(out), Some(trouble)) = (job.0.stdin.take(), job.0.stdout.take(), job.0.stderr.take()) else { return wrong("Claude Code didn't start") };
        let tools: Value = options.tools.iter().map(|tool| json!({ "name": tool.name, "description": tool.about, "inputSchema": tool.shape })).collect();
        let hooked = !options.tools.is_empty();
        let wire = Wire { pipe: Arc::new(Mutex::new(Some(pipe))), waiting: Waiting::default(), count: Arc::default(), job: Arc::new(Mutex::new(job)) };
        let (tell, inbox) = channel();
        let dropped = Arc::new(Mutex::new(HashSet::new()));
        let (held, gone) = (wire.clone(), dropped.clone());
        let complaint = thread::spawn(move || {
            let mut last = String::new();
            for line in BufReader::new(trouble).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line).trim().to_string();
                if !line.is_empty() {
                    last = line;
                }
            }
            last
        });
        thread::spawn(move || {
            listen(out, &held, &tools, &tell, &gone);
            held.waiting.lock().unwrap().clear();
            let _ = tell.send(Event::Gone(cut(&complaint.join().unwrap_or_default(), 200).to_string()));
        });
        let hooks = if hooked { json!({ "PostToolUse": [{ "matcher": null, "hookCallbackIds": [HOOK] }] }) } else { Value::Null };
        let mut made = Self { wire, account: Value::Null, kept: String::new(), written_for: String::new(), inbox, dropped };
        match made.wire.order(json!({ "subtype": "initialize", "hooks": hooks }))?.recv_timeout(PATIENCE) {
            Ok(Ok(said)) => made.account = said["account"].clone(),
            Ok(Err(why)) => return wrong(why),
            Err(_) => {
                let why = match made.inbox.try_iter().last() {
                    Some(Event::Gone(why)) if !why.is_empty() => format!("Claude Code closed: {why}"),
                    _ => "Claude Code didn't answer".into(),
                };
                return wrong(why);
            }
        }
        Ok(made)
    }

    pub fn query(&self, content: Value) -> Res<()> {
        self.wire.write(&json!({ "type": "user", "message": { "role": "user", "content": content }, "parent_tool_use_id": null, "session_id": "default" }))
    }

    pub fn next(&self, within: Option<Duration>) -> Res<Event> {
        loop {
            let event = match within {
                Some(within) => self.inbox.recv_timeout(within).map_err(|_| crate::fault::Fault::Wrong("Claude took too long".into()))?,
                None => self.inbox.recv().unwrap_or(Event::Gone(String::new())),
            };
            match event {
                Event::Gone(why) => return wrong(if why.is_empty() { "Claude Code closed".to_string() } else { format!("Claude Code closed: {why}") }),
                Event::Call { ref id, .. } | Event::AfterTool { ref id } if self.dropped.lock().unwrap().remove(id) => {}
                event => return Ok(event),
            }
        }
    }

    pub fn answer_call(&self, id: &str, message: &Value, content: Value, failed: bool) -> Res<()> {
        self.wire.reply(id, json!({ "mcp_response": { "jsonrpc": "2.0", "id": message, "result": { "content": content, "isError": failed } } }))
    }

    pub fn answer_hook(&self, id: &str, output: Value) -> Res<()> {
        self.wire.reply(id, output)
    }
}
