//! Optional stdio endpoint. The host chooses one model/profile at startup.
//! Tool arguments cannot change credentials, read files or launch processes.
use crate::{Llm, ModelOptions, home};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(clap::Args)]
pub(super) struct Options {
    /// SilanTUI settings directory for this server.
    #[arg(long, global = true)]
    config_dir: Option<PathBuf>,
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(clap::Subcommand)]
enum Action {
    /// Register the server using the host CLI. Leaves the host model unchanged.
    Install {
        #[arg(value_enum)]
        host: Host,
        #[arg(long, default_value = "silantui")]
        name: String,
    },
}

#[derive(clap::ValueEnum, Clone)]
enum Host {
    Claude,
    Codex,
}

impl Options {
    pub(super) fn execute(
        self,
        options: ModelOptions,
        profile: Option<&str>,
        program: &str,
    ) -> Result<()> {
        let dir = self.config_dir.unwrap_or_else(home);
        if let Some(Action::Install { host, name }) = self.action {
            ensure!(
                options.token.is_none()
                    && options.system.is_none()
                    && options.model.is_none()
                    && options.base_url.is_none()
                    && options.user.is_none()
                    && options.provider.is_none(),
                "Save connection defaults with configure first. Use --profile for a named command"
            );
            return host.register(&name, program, &dir, profile);
        }
        let model = Llm::load_in(&dir, profile, options)?;
        Server {
            model,
            phase: Phase::New,
            output: io::stdout().lock(),
        }
        .serve(io::stdin().lock())
    }
}

impl Host {
    fn register(&self, name: &str, program: &str, dir: &Path, profile: Option<&str>) -> Result<()> {
        ensure!(
            !name.is_empty()
                && !name.starts_with('-')
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
            "Invalid MCP server name"
        );
        let mut cmd = match self {
            Host::Claude => {
                let mut cmd = Command::new("claude");
                cmd.args(["mcp", "add", "--transport", "stdio", "--scope", "local"]);
                cmd
            }
            Host::Codex => {
                let mut cmd = Command::new("codex");
                cmd.args(["mcp", "add"]);
                cmd
            }
        };
        let path = Path::new(program);
        // Use the installed wrapper for Python wheels, never the Python interpreter alone.
        let exe = if path.is_file() && path.extension().is_none_or(|ext| ext != "py") {
            std::path::absolute(path)?
        } else {
            PathBuf::from("silantui")
        };
        cmd.args([name, "--"])
            .arg(exe)
            .args(["mcp", "--config-dir"])
            .arg(std::path::absolute(dir)?);
        if let Some(name) = profile {
            cmd.arg("--profile").arg(name);
        }
        ensure!(
            cmd.status().context("Cannot start MCP host CLI")?.success(),
            "Host registration failed"
        );
        Ok(())
    }
}

#[derive(PartialEq)]
enum Phase {
    New,
    Negotiated,
    Ready,
}

struct Server<W> {
    model: Llm,
    phase: Phase,
    output: W,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    prompt: String,
    stream: Option<bool>,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn tool() -> Value {
    json!({
        "name":"ask",
        "description":"Send a prompt to the configured external model. Only include data intended for that service.",
        "inputSchema":{
            "type":"object","required":["prompt"],"additionalProperties":false,
            "properties":{
                "prompt":{"type":"string","minLength":1},
                "stream":{"type":"boolean","description":"Stream reply fragments as progress when the client supplies a progress token."}
            }
        }
    })
}

impl<W: Write> Server<W> {
    fn send(&mut self, value: Value) -> Result<()> {
        serde_json::to_writer(&mut self.output, &value)?;
        self.output.write_all(b"\n")?;
        self.output.flush()?;
        Ok(())
    }

    fn serve(mut self, mut input: impl BufRead) -> Result<()> {
        const LIMIT: u64 = 1024 * 1024;
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = (&mut input).take(LIMIT + 1).read_until(b'\n', &mut line)?;
            if n == 0 {
                return Ok(());
            }
            ensure!(n <= LIMIT as usize, "MCP message exceeds 1 MiB");
            match serde_json::from_slice(&line) {
                Ok(request) => self.dispatch(request)?,
                Err(_) => self.send(error(&Value::Null, -32700, "Parse error"))?,
            }
        }
    }

    fn dispatch(&mut self, request: Value) -> Result<()> {
        let id = &request["id"];
        let Some(method) = request["method"].as_str() else {
            return self.send(error(&Value::Null, -32600, "Invalid request"));
        };
        if request["jsonrpc"] != "2.0"
            || (request.get("id").is_some() && !id.is_string() && !id.is_number())
        {
            return self.send(error(&Value::Null, -32600, "Invalid request"));
        }
        if id.is_null() {
            if method == "notifications/initialized" && self.phase == Phase::Negotiated {
                self.phase = Phase::Ready;
            }
            return Ok(());
        }
        let params = &request["params"];
        let result = match method {
            "ping" => json!({}),
            "initialize" if self.phase == Phase::New => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return self.send(error(id, -32602, "Missing protocol version"));
                };
                let version = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" => version,
                    _ => "2025-11-25",
                };
                self.phase = Phase::Negotiated;
                json!({"protocolVersion":version,"capabilities":{"tools":{}},
                    "serverInfo":{"name":"silantui","version":env!("CARGO_PKG_VERSION")}})
            }
            "initialize" => return self.send(error(id, -32600, "Already initialized")),
            "tools/list" | "tools/call" if self.phase != Phase::Ready => {
                return self.send(error(id, -32002, "Not initialized"));
            }
            "tools/list" => json!({"tools":[tool()]}),
            "tools/call" => {
                let args = serde_json::from_value::<Ask>(params["arguments"].clone());
                let Ok(args) = args else {
                    return self.send(error(id, -32602, "Expected prompt and optional stream"));
                };
                if params["name"] != "ask" || args.prompt.trim().is_empty() {
                    return self.send(error(id, -32602, "Expected ask with a nonempty prompt"));
                }
                let token = &params["_meta"]["progressToken"];
                let token = (token.is_string() || token.is_number()).then_some(token);
                match self.ask(args, token) {
                    Ok(text) => json!({"content":[{"type":"text","text":text}],"isError":false}),
                    Err(_) => {
                        json!({"content":[{"type":"text","text":"Model request failed. Check the configured endpoint and model."}],"isError":true})
                    }
                }
            }
            _ => return self.send(error(id, -32601, "Method not found")),
        };
        self.send(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    fn ask(&mut self, args: Ask, token: Option<&Value>) -> Result<String> {
        if !args.stream.unwrap_or(token.is_some()) {
            return self.model.submit(&args.prompt);
        }
        let mut answer = String::new();
        for (i, chunk) in self.model.stream(&args.prompt)?.enumerate() {
            let text = chunk?;
            if text.is_empty() {
                continue;
            }
            answer.push_str(&text);
            if let Some(token) = token {
                self.send(
                    json!({"jsonrpc":"2.0","method":"notifications/progress","params":{
                        "progressToken":token,"progress":i+1,"message":text
                    }}),
                )?;
            }
        }
        Ok(answer)
    }
}
