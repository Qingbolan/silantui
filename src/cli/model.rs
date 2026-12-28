use crate::{CommandManager, Llm, ModelOptions, home, llm, ui};
use anyhow::{Result, ensure};
use std::{
    io::{self, IsTerminal, Read, Write},
    path::PathBuf,
};

#[derive(clap::Subcommand)]
pub(super) enum Operation {
    /// Serve one model over stdio or register it with a supported MCP host.
    Mcp(super::mcp::Options),
    /// Replace model defaults in config.json. Tokens stay in the environment.
    Configure {
        /// Name of the environment variable holding the token.
        #[arg(long)]
        token_env: Option<String>,
        /// Read PREFIX_BASE_URL and PREFIX_API_KEY from a trusted dotenv file.
        #[arg(long, requires = "env_prefix", conflicts_with = "token_env")]
        env_file: Option<PathBuf>,
        /// Variable prefix used with --env-file.
        #[arg(long, requires = "env_file")]
        env_prefix: Option<String>,
    },
    /// Save a named system instruction and optional model for --profile.
    Command { name: String },
    /// Send a single prompt or read it from stdin. Print just the reply.
    #[command(visible_alias = "submit")]
    Ask(Prompt),
    /// Run a saved command on a prompt or stdin.
    Run {
        name: String,
        #[command(flatten)]
        input: Prompt,
    },
}

#[derive(clap::Args)]
pub(super) struct Prompt {
    prompt: Option<String>,
    /// Stream chunks immediately, including when piping the reply.
    #[arg(long, conflicts_with = "no_stream")]
    stream: bool,
    /// Wait for the complete answer, including in an interactive terminal.
    #[arg(long)]
    no_stream: bool,
}

impl Operation {
    pub(super) fn execute(
        self,
        options: ModelOptions,
        profile: Option<&str>,
        program: &str,
    ) -> Result<u8> {
        match self {
            Self::Mcp(mcp) => mcp.execute(options, profile, program)?,
            Self::Configure {
                token_env,
                env_file,
                env_prefix,
            } => {
                ensure!(
                    profile.is_none(),
                    "Configure sets defaults for all profiles"
                );
                match (env_file, env_prefix) {
                    (Some(path), Some(prefix)) => options.save_from_file(&path, &prefix)?,
                    _ => options.save(token_env)?,
                }
                println!("Saved model defaults");
            }
            Self::Command { name } => {
                ensure!(
                    profile.is_none()
                        && options.token.is_none()
                        && options.base_url.is_none()
                        && options.user.is_none()
                        && options.provider.is_none(),
                    "A command accepts only --system and --model"
                );
                ensure!(
                    options.model.is_some() || options.system.is_some(),
                    "Provide --system or --model"
                );
                let mut commands = CommandManager::open(home())?;
                ensure!(
                    !commands.commands.contains_key(&name),
                    "Name already in use"
                );
                let mut entry = serde_json::json!({});
                if let Some(model) = options.model {
                    llm::validate_model(&model)?;
                    entry["model"] = model.into();
                }
                if let Some(system) = options.system {
                    ensure!(!system.trim().is_empty(), "Empty system instruction");
                    entry["system"] = system.into();
                }
                commands.add_command(&name, entry)?;
                println!("Saved model command");
            }
            Self::Ask(input) => input.send(Llm::load(profile, options)?)?,
            Self::Run { name, input } => {
                ensure!(profile.is_none(), "Pass the command name only once");
                input.send(Llm::load(Some(&name), options)?)?;
            }
        }
        Ok(0)
    }
}

impl Prompt {
    fn send(self, model: Llm) -> Result<()> {
        let prompt = match self.prompt {
            Some(text) => text,
            None => {
                ensure!(
                    !io::stdin().is_terminal(),
                    "Pass a prompt or pipe text to stdin"
                );
                let mut input = String::new();
                io::stdin().read_to_string(&mut input)?;
                input
            }
        };
        let mut out = io::stdout().lock();
        if self.stream || (out.is_terminal() && !self.no_stream) {
            for chunk in model.stream(&prompt)? {
                write!(out, "{}", ui::clean(&chunk?))?;
                out.flush()?;
            }
        } else {
            write!(out, "{}", ui::clean(&model.submit(&prompt)?))?;
        }
        writeln!(out)?;
        Ok(())
    }
}
