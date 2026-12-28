use crate::{app::*, *};
use anyhow::{Result, ensure};
use clap::Parser;
use std::{
    fs::OpenOptions,
    io::{self, IsTerminal, Write},
};

mod live;
mod mcp;
mod model;
use model::Operation;

#[derive(clap::ValueEnum, Clone, Copy, PartialEq)]
enum InputMode {
    Prompt,
    Multiline,
}

#[derive(Parser)]
#[command(
    name = "silantui",
    version,
    about = "SilanTUI · streaming terminal workspace"
)]
struct Options {
    /// Try the interface locally. No API calls or automatic saves.
    #[arg(long)]
    demo: bool,
    #[command(flatten)]
    model_options: ModelOptions,
    #[command(subcommand)]
    operation: Option<Operation>,
    /// Load a named profile from commands.json.
    #[arg(long, global = true)]
    profile: Option<String>,
    #[arg(long)]
    log_level: Option<Level>,
    /// Use a plain text prompt, including for pipes.
    #[arg(long)]
    traditional: bool,
    /// Capture mouse scrolling inside the application.
    #[arg(long, env = "EASYCLI_LOCKED")]
    locked: bool,
    /// Configure a slash command shortcut interactively.
    #[arg(long)]
    setup_aliases: bool,
    /// List saved slash command shortcuts.
    #[arg(long)]
    list_aliases: bool,
    /// Save a shortcut, e.g. --add-alias dark "/theme ember".
    #[arg(long,num_args=2,value_names=["NAME","COMMAND"])]
    add_alias: Vec<String>,
    /// Delete a shortcut.
    #[arg(long)]
    remove_alias: Option<String>,
    #[arg(long, env = "EASYCLI_INPUT_MODE", default_value = "multiline")]
    input_mode: InputMode,
    #[arg(long, env = "EASYCLI_INPUT_LABEL", default_value = "chat")]
    input_label: String,
    #[arg(long, env = "EASYCLI_INPUT_TIPS")]
    input_tips: Option<String>,
    #[arg(long, env = "EASYCLI_FOOTER_OFFSET", default_value = "1")]
    footer_offset: u16,
    #[arg(long, env = "EASYCLI_INPUT_RESERVE", default_value = "1")]
    input_reserve_lines: u16,
    #[arg(long, default_value = "aurora")]
    theme: Theme,
    #[arg(long, env = "SILANTUI_LANG", default_value = "en")]
    lang: String,
    #[arg(value_name = "SLASH_COMMAND")]
    command: Option<String>,
}

pub fn run(args: Vec<String>) -> Result<u8> {
    let mut opt = match Options::try_parse_from(&args) {
        Ok(o) => o,
        Err(e) => {
            e.print()?;
            return Ok(e.exit_code() as u8);
        }
    };
    if let Some(op) = opt.operation.take() {
        ensure!(
            !opt.demo
                && opt.command.is_none()
                && !opt.traditional
                && !opt.setup_aliases
                && !opt.list_aliases
                && opt.add_alias.is_empty()
                && opt.remove_alias.is_none(),
            "Do not combine model operations with interactive or alias options"
        );
        return op.execute(opt.model_options, opt.profile.as_deref(), &args[0]);
    }
    let commands = builtins();
    if let Some(cmd) = &opt.command {
        ensure!(cmd.starts_with('/'), "Expected /help or a CLI flag");
        if cmd == "/help" {
            println!(
                "SilanTUI   /   Commands\n\n{}\n\nUse --help for CLI options.",
                commands.help()
            )
        } else {
            println!("Run {cmd} inside the chat. Use silantui /help to list commands.")
        }
        return Ok(0);
    }
    let mut aliases = CommandManager::open(home())?;
    if opt.list_aliases || opt.setup_aliases {
        for (name, target) in aliases.list_aliases() {
            println!("/{name} → {target}")
        }
        if !opt.setup_aliases {
            return Ok(0);
        }
        let data = UIBuilder::default()
            .form("New shortcut")
            .add_field("name", "Name", FieldType::Text, true)
            .add_field("target", "Command", FieldType::Text, true)
            .prompt(io::stdin().lock(), io::stdout().lock())?;
        opt.add_alias = ["name", "target"]
            .map(|k| data[k].as_str().unwrap().to_owned())
            .into();
    }
    if let [name, target] = &opt.add_alias[..] {
        ensure!(
            commands.get(name).is_none(),
            "Name already used by a built-in"
        );
        let key = target
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("");
        ensure!(
            commands.get(key).is_some(),
            "Alias target must be a slash command"
        );
        aliases.add_alias(name, target)?;
        println!("Added /{name} → {target}");
        return Ok(0);
    }
    if let Some(name) = &opt.remove_alias {
        ensure!(
            aliases.list_aliases().contains_key(name.as_str()),
            "Unknown alias"
        );
        aliases.remove_command(name)?;
        println!("Removed /{name}");
        return Ok(0);
    }
    if let Some(name) = &opt.profile
        && opt.log_level.is_none()
        && let Some(level) = aliases.profile(name)?["log_level"].as_str()
    {
        use clap::ValueEnum;
        opt.log_level = Some(Level::from_str(level, true).map_err(anyhow::Error::msg)?);
    }
    let Some(Llm { client, system }) = Llm::resolve(
        opt.profile.as_deref(),
        std::mem::take(&mut opt.model_options),
        &aliases,
        opt.demo,
    )?
    else {
        println!(
            "SilanTUI\n\n  silantui --demo          Explore locally\n  silantui ask --help      Send one prompt\n  silantui /help           Browse commands\n  silantui --help          View all options\n\nSet SILANTUI_TOKEN or a provider key to start a conversation."
        );
        return Ok(0);
    };
    let mut workspace = Workspace {
        chat: ChatDisplay::default(),
        sessions: SessionManager::new(home().join("sessions")),
        aliases,
        client,
        theme: opt.theme,
        system,
        translator: Translator::default(),
        demo: opt.demo,
    };

    workspace.translator.set_language(&opt.lang)?;
    let mut logger = if opt.demo {
        None
    } else {
        std::fs::create_dir_all(home())?;
        Some(ModernLogger::new(
            OpenOptions::new()
                .append(true)
                .create(true)
                .open(home().join("app.log"))?,
            opt.log_level.unwrap_or(Level::Info),
        ))
    };
    if let Some(log) = &mut logger {
        log.log(Level::Info, "Session started")?
    }
    let result = if opt.traditional
        || !io::stdin().is_terminal()
        || !io::stdout().is_terminal()
        || !ansi_terminal()
    {
        traditional(workspace, commands)
    } else {
        live::run(workspace, commands, opt)
    };
    if let Some(log) = &mut logger {
        if result.is_err() {
            log.log(Level::Error, "Session failed")?
        } else {
            log.log(Level::Info, "Session closed")?
        }
    }
    result?;
    Ok(0)
}

fn traditional(mut w: Workspace, commands: Commands) -> Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if io::stdin().is_terminal() {
            print!("› ");
            io::stdout().flush()?
        }
        if io::stdin().read_line(&mut line)? == 0 {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        match w.dispatch(&commands, line.trim()) {
            Err(e) => eprintln!("{e}"),
            Ok(Action::Quit) => break,
            Ok(Action::Document(text) | Action::Notice(text) | Action::Help(text)) => {
                println!("{}", ui::clean(&text))
            }
            Ok(action @ (Action::ConfirmClear | Action::ConfirmExit)) => {
                let exit = matches!(action, Action::ConfirmExit);
                w.chat.state = ChatState::Confirm(if exit {
                    Confirmation::Exit
                } else {
                    Confirmation::Clear
                });
                print!("{} [y/N] ", if exit { "Exit?" } else { "Clear?" });
                io::stdout().flush()?;
                line.clear();
                io::stdin().read_line(&mut line)?;
                if w.confirm(matches!(line.trim(), "y" | "Y" | "yes")) {
                    break;
                }
            }
            Ok(Action::Send) => {
                for event in w.start_stream() {
                    if let StreamEvent::Chunk(s) = &event {
                        print!("{}", ui::clean(s));
                        io::stdout().flush()?
                    }
                    if let Err(e) = w.receive(event) {
                        w.cancel();
                        if !io::stdin().is_terminal() {
                            return Err(e);
                        }
                        eprintln!("{e}");
                        break;
                    }
                }
                println!()
            }
        }
    }
    Ok(())
}
