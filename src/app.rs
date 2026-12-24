//! One conversation controller for the live and line-oriented frontends.
use crate::{ui::clean, *};
use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

pub struct Workspace {
    pub chat: ChatDisplay,
    pub sessions: SessionManager,
    pub aliases: CommandManager,
    pub system: Option<String>,
    pub client: AIClient,
    pub theme: Theme,
    pub translator: Translator,
    pub demo: bool,
}
pub enum Action {
    Quit,
    Notice(String),
    Document(String),
    Help(String),
    ConfirmClear,
    ConfirmExit,
    Send,
}
use Action::*;
pub type Commands = CommandRegistry<Workspace, Action>;
pub fn builtins() -> Commands {
    let mut registry = Commands::default();
    let mut add = |usage: &str,
                   description: &str,
                   aliases: &[&str],
                   category: &str,
                   handler: fn(&mut Workspace, &str) -> Result<Action>| {
        let name = usage.split_whitespace().next().unwrap();
        registry
            .register(
                CommandBuilder::new(name, handler)
                    .usage(&format!("/{usage}"))
                    .description(description)
                    .category(category)
                    .aliases(aliases)
                    .requires_args(usage.contains('<')),
            )
            .expect("unique builtins");
    };
    add(
        "help [command]",
        "Show command help",
        &["h", "?", "commands", "cmd", "cmds"],
        "System",
        |_, a| Ok(Help(a.into())),
    );
    add(
        "new",
        "Start a new conversation",
        &["n"],
        "Session",
        |w, _| {
            w.chat.clear_messages();
            Ok(Notice(w.translator.get("chat.new_session").into()))
        },
    );
    add(
        "list",
        "Browse saved sessions",
        &["ls"],
        "Session",
        |w, _| {
            let items = w.sessions.list_sessions(Some(20))?;
            if items.is_empty() {
                return Ok(Notice("No saved sessions".into()));
            }
            Ok(Document(format!(
                "Saved sessions    /load <id>\n\n{}",
                items
                    .iter()
                    .map(|s| format!("{}   ·   {} messages", s.id, s.messages))
                    .collect::<Vec<_>>()
                    .join("\n")
            )))
        },
    );
    add(
        "load <id>",
        "Resume a saved conversation",
        &["l"],
        "Session",
        |w, id| {
            w.chat = ChatDisplay {
                session: w.sessions.load(id)?.context("Session not found")?,
                ..Default::default()
            };
            Ok(Notice(format!("Loaded {id}")))
        },
    );
    add("save", "Save this session", &["s"], "Session", |w, _| {
        Ok(Notice(format!(
            "Saved {}",
            w.sessions.save(&w.chat.session)?.display()
        )))
    });
    add(
        "export",
        "Export as Markdown",
        &["exp"],
        "Session",
        |w, _| {
            w.sessions.save(&w.chat.session)?;
            let path = w
                .sessions
                .export_markdown(&w.chat.session.session_id)?
                .context("Session not found")?;
            Ok(Notice(format!("Exported {}", path.display())))
        },
    );
    add(
        "theme [name]",
        "Cycle aurora, ember and paper",
        &[],
        "Settings",
        |w, a| {
            w.theme = if a.is_empty() {
                match w.theme {
                    Theme::Aurora => Theme::Ember,
                    Theme::Ember => Theme::Paper,
                    Theme::Paper => Theme::Aurora,
                }
            } else {
                Theme::from_str(a, true).map_err(anyhow::Error::msg)?
            };
            Ok(Notice(format!("Theme   {:?}", w.theme)))
        },
    );
    add(
        "model [name]",
        "View or switch model",
        &["m"],
        "Settings",
        |w, a| {
            if !a.is_empty() {
                w.client.model = a.into()
            }
            Ok(Notice(format!("Model   {}", w.client.model)))
        },
    );
    add(
        "system [prompt]",
        "View or set system prompt",
        &["sys"],
        "Settings",
        |w, a| {
            if !a.is_empty() {
                w.system = Some(a.into())
            }
            Ok(Document(
                w.system
                    .clone()
                    .unwrap_or_else(|| "No system prompt".into()),
            ))
        },
    );
    add("alias", "List custom shortcuts", &[], "Settings", |w, _| {
        Ok(Document(w.aliases_text()))
    });
    add(
        "clear",
        "Clear the conversation",
        &["cls", "reset"],
        "Session",
        |_, _| Ok(ConfirmClear),
    );
    add("exit", "Exit SilanTUI", &["q", "quit"], "System", |_, _| {
        Ok(ConfirmExit)
    });
    add("bye", "Exit immediately", &[], "System", |_, _| Ok(Quit));
    registry
}
impl Workspace {
    pub fn aliases_text(&self) -> String {
        let mut s = String::from("Aliases    --add-alias NAME COMMAND\n");
        for (k, v) in self.aliases.list_aliases() {
            s.push_str(&format!("\n/{k}  →  {v}"))
        }
        s
    }
    pub fn dispatch(&mut self, commands: &Commands, input: &str) -> Result<Action> {
        ensure!(
            matches!(self.chat.state, ChatState::Ready),
            "Finish the current reply first"
        );
        let Some(cmd) = input.strip_prefix('/') else {
            ensure!(
                self.demo || self.client.base_url.starts_with("http"),
                "Invalid base URL"
            );
            self.chat.add_user_message(input);
            self.chat.start_assistant_message();
            return Ok(Send);
        };
        let (name, args) = cmd.split_once(char::is_whitespace).unwrap_or((cmd, ""));
        let name = name.to_lowercase();
        let expanded = self
            .aliases
            .list_aliases()
            .get(name.as_str())
            .map(|v| format!("{} {}", v.trim_start_matches('/'), args));
        let (name, args) = if let Some(s) = &expanded {
            s.split_once(' ').unwrap_or((s, ""))
        } else {
            (name.as_str(), args)
        };
        let action = commands.execute(
            if name.is_empty() { "help" } else { name },
            self,
            args.trim(),
        )?;
        if let Help(arg) = action {
            if arg.is_empty() {
                return Ok(Document(commands.help()));
            }
            let info = commands
                .get(arg.trim_start_matches('/'))
                .context("Unknown command")?;
            return Ok(Document(format!(
                "{}\n{}\nAliases   {}",
                info.usage,
                info.description,
                info.aliases.join(", ")
            )));
        }
        Ok(action)
    }
    pub fn confirm(&mut self, yes: bool) -> bool {
        let state = std::mem::take(&mut self.chat.state);
        match state {
            ChatState::Confirm(Confirmation::Exit) => yes,
            ChatState::Confirm(Confirmation::Clear) => {
                if yes {
                    self.chat.clear_messages()
                }
                false
            }
            other => {
                self.chat.state = other;
                false
            }
        }
    }
    pub fn start_stream(&self) -> Receiver<StreamEvent> {
        let (tx, rx) = mpsc::sync_channel(64);
        let messages = self.chat.session.messages.clone();
        let client = self.client.clone();
        let system = self.system.clone();
        let demo = self.demo;
        thread::spawn(move || {
            let run = || -> Result<()> {
                if demo {
                    let msg = &messages.last().context("Missing input")?.content;
                    let response = format!(
                        "**Local preview** · Message {}\n\n> {}\n\nTry `/theme ember` to change colors, or `/export` to save this conversation.",
                        messages.len().div_ceil(2),
                        msg
                    );
                    for chunk in response.split_inclusive(' ') {
                        thread::sleep(Duration::from_millis(38));
                        tx.send(StreamEvent::Chunk(chunk.into()))?;
                    }
                } else {
                    for chunk in client.chat_stream(&messages, system.as_deref(), 0.7)? {
                        tx.send(StreamEvent::Chunk(chunk?))?;
                    }
                }
                Ok(())
            };
            let _ = tx.send(StreamEvent::End(run()));
        });
        rx
    }
    pub fn cancel(&mut self) -> Option<String> {
        if matches!(self.chat.state, ChatState::Streaming(_)) {
            self.chat.state = ChatState::Ready;
            return self.chat.session.messages.pop().map(|m| m.content);
        }
        None
    }
    pub fn receive(&mut self, event: StreamEvent) -> Result<bool> {
        let ChatState::Streaming(s) = &self.chat.state else {
            bail!("No active stream")
        };
        match event {
            StreamEvent::Chunk(chunk) => {
                self.chat.append_streaming(&clean(&chunk));
                Ok(false)
            }
            StreamEvent::End(result) => {
                result?;
                ensure!(!s.is_empty(), "Empty reply");
                self.chat.finish_assistant_message();
                if !self.demo {
                    self.sessions.save(&self.chat.session)?;
                }
                Ok(true)
            }
        }
    }
}
#[derive(Debug)]
pub enum StreamEvent {
    Chunk(String),
    End(Result<()>),
}
