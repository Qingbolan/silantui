//! Stateless model calls. Resolve a connection once and reuse it across workers.
use crate::{
    AIClient, CommandManager, ConfigManager, Message, Provider, client::ResponseStream, home,
};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::{
    env,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Defaults {
    provider: Option<Provider>,
    base_url: Option<String>,
    user: Option<String>,
    model: Option<String>,
    token_env: Option<String>,
    env_file: Option<PathBuf>,
}

#[derive(Default, clap::Args)]
pub struct ModelOptions {
    /// Model identifier for this request.
    #[arg(long, global = true)]
    pub model: Option<String>,
    /// HTTP protocol for the endpoint.
    #[arg(long, global = true)]
    pub provider: Option<Provider>,
    /// API root including /v1 for OpenAI-compatible servers.
    #[arg(long, global = true)]
    pub base_url: Option<String>,
    /// Pseudonymous end-user identifier sent to the provider.
    #[arg(long, global = true)]
    pub user: Option<String>,
    /// API credential for this invocation. Prefer a token environment variable.
    #[arg(long = "api-key", global = true)]
    pub token: Option<String>,
    /// System instruction for this invocation.
    #[arg(long, global = true)]
    pub system: Option<String>,
}

impl Defaults {
    fn load(directory: &Path) -> Result<Self> {
        let config = ConfigManager::open(directory.join("config.json"), false)?;
        config
            .get("llm")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .context("Invalid model defaults")
            .map(Option::unwrap_or_default)
    }

    fn conflicts(&self, provider: Option<Provider>, base: Option<&str>) -> bool {
        fn path(root: &str) -> &str {
            root.trim_end_matches('/')
        }
        let configured =
            self.provider.is_some() || self.base_url.is_some() || self.token_env.is_some();
        configured
            && (provider.is_some_and(|p| p != self.provider.unwrap_or(Provider::Openai))
                || base.is_some_and(|root| Some(path(root)) != self.base_url.as_deref().map(path)))
    }
}

fn infer_provider(base: Option<&str>, model: Option<&str>) -> Provider {
    match model {
        _ if base.is_some() => Provider::Openai,
        Some(name) if name.starts_with("claude") => Provider::Anthropic,
        Some(_) => Provider::Openai,
        None if setting("SILANTUI_TOKEN").is_some()
            || (setting("OPENAI_API_KEY").is_some() && setting("ANTHROPIC_API_KEY").is_none()) =>
        {
            Provider::Openai
        }
        None => Provider::Anthropic,
    }
}

fn setting(name: &str) -> Option<String> {
    env::var(name).ok().filter(|s| !s.trim().is_empty())
}
pub(crate) fn validate_model(model: &str) -> Result<()> {
    ensure!(
        !model.trim().is_empty() && !model.contains(char::is_control),
        "Invalid model identifier"
    );
    Ok(())
}

fn validate_url(root: &str) -> Result<()> {
    let url = url::Url::parse(root).context("Invalid model API root")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Use an HTTP(S) API root without credentials, query or fragment"
    );
    Ok(())
}
// Read only an explicitly chosen file. Do not export variables to this process
// or to child processes. Parse errors may contain entire credential lines.
fn file_connection(path: &Path, token_env: &str) -> Result<(String, String)> {
    let prefix = token_env
        .strip_suffix("_API_KEY")
        .context("Invalid environment key reference")?;
    let base_env = format!("{prefix}_BASE_URL");
    let mut base = None;
    let mut token = None;
    let entries = dotenvy::from_path_iter(path)
        .map_err(|_| anyhow::anyhow!("Cannot open the specified environment file"))?;
    for pair in entries {
        let (key, value) = pair.map_err(|_| anyhow::anyhow!("Malformed environment file"))?;
        if key == base_env {
            base = Some(value);
        } else if key == token_env {
            token = Some(value);
        }
    }
    let base = base.context("Missing API root in the specified environment file")?;
    let token = token
        .filter(|s| !s.trim().is_empty())
        .context("Missing or empty token in the specified environment file")?;
    Ok((base, token))
}

impl ModelOptions {
    /// Keep a reference to the key and require the same API root on each load.
    pub fn save_from_file(mut self, file: &Path, prefix: &str) -> Result<()> {
        ensure!(
            self.base_url.is_none(),
            "Use either --base-url or --env-file"
        );
        ensure!(
            !prefix.is_empty()
                && prefix
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "Invalid environment prefix"
        );
        let path = file
            .canonicalize()
            .context("Cannot locate environment file")?;
        ensure!(path.is_file(), "Expected an environment file");
        let token_env = format!("{prefix}_API_KEY");
        self.base_url = Some(file_connection(&path, &token_env)?.0);
        self.save_connection(Some(token_env), Some(path))
    }

    /// Save a complete default connection, never the credential.
    pub fn save(self, token_env: Option<String>) -> Result<()> {
        self.save_connection(token_env, None)
    }

    fn save_connection(self, token_env: Option<String>, env_file: Option<PathBuf>) -> Result<()> {
        ensure!(
            self.token.is_none() && self.system.is_none(),
            "Use --token-env to reference a credential and command to save a system instruction"
        );
        validate_model(self.model.as_deref().context("Specify --model")?)?;
        if let Some(name) = &token_env {
            ensure!(
                !name.is_empty()
                    && !name.starts_with(|c: char| c.is_ascii_digit())
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "Invalid token variable name"
            );
        }
        if let Some(url) = &self.base_url {
            validate_url(url)?;
        }
        let defaults = Defaults {
            provider: Some(self.provider.unwrap_or(Provider::Openai)),
            base_url: self.base_url,
            user: self.user,
            model: self.model,
            token_env,
            env_file,
        };
        let mut config = ConfigManager::open(home().join("config.json"), false)?;
        config.set("llm", serde_json::to_value(defaults)?)?;
        config.save()
    }
}

pub struct Llm {
    pub(crate) client: AIClient,
    pub(crate) system: Option<String>,
}

impl Llm {
    pub fn load(profile: Option<&str>, options: ModelOptions) -> Result<Self> {
        Self::load_in(&home(), profile, options)
    }

    pub(crate) fn load_in(
        directory: &Path,
        profile: Option<&str>,
        options: ModelOptions,
    ) -> Result<Self> {
        let commands = CommandManager::open(directory)?;
        Self::resolve(profile, options, &commands, false)?
            .context("Missing API token. Set SILANTUI_TOKEN or a provider key")
    }

    pub(crate) fn resolve(
        profile: Option<&str>,
        mut options: ModelOptions,
        commands: &CommandManager,
        demo: bool,
    ) -> Result<Option<Self>> {
        if let Some(name) = profile {
            let entry = commands.profile(name)?;
            options.model = options
                .model
                .or_else(|| entry["model"].as_str().map(str::to_owned));
            options.system = options
                .system
                .or_else(|| entry["system"].as_str().map(str::to_owned));
        }
        let saved = Defaults::load(commands.directory())?;
        let provider_override = match options.provider {
            Some(p) => Some(p),
            None => setting("SILANTUI_PROVIDER")
                .map(|s| Provider::from_str(&s, true).map_err(anyhow::Error::msg))
                .transpose()?,
        };
        let env_base = setting("SILANTUI_BASE_URL");
        let redirected = options
            .base_url
            .as_deref()
            .zip(env_base.as_deref())
            .is_some_and(|(explicit, env)| {
                explicit.trim_end_matches('/') != env.trim_end_matches('/')
            });
        let base_override = options.base_url.or(env_base);
        let changed = saved.conflicts(provider_override, base_override.as_deref());
        // Never carry saved credentials, identity or model to another endpoint.
        let saved = if changed { Defaults::default() } else { saved };
        let base = base_override.or(saved.base_url);
        if let Some(url) = &base {
            validate_url(url)?;
        }
        let model = options
            .model
            .or_else(|| setting("SILANTUI_MODEL"))
            .or(saved.model);
        let provider = provider_override
            .or(saved.provider)
            .unwrap_or_else(|| infer_provider(base.as_deref(), model.as_deref()));
        let (env_key, default_model) = match provider {
            Provider::Anthropic => ("ANTHROPIC_API_KEY", "claude-sonnet-4-20250514"),
            Provider::Openai => ("OPENAI_API_KEY", "gpt-4o"),
        };
        let key = if demo {
            String::new()
        } else if let Some(key) = options.token {
            key
        } else if let Some(name) = saved.token_env {
            match saved.env_file {
                Some(path) => {
                    let (root, token) = file_connection(&path, &name)?;
                    ensure!(
                        Some(&root) == base.as_ref(),
                        "API root changed in environment file. Run configure again"
                    );
                    token
                }
                None => setting(&name).context("Configured token variable is unset or empty")?,
            }
        } else if changed || redirected {
            String::new()
        } else {
            setting("SILANTUI_TOKEN")
                .or_else(|| setting("LLM_API_KEY"))
                .or_else(|| base.is_none().then(|| setting(env_key)).flatten())
                .unwrap_or_default()
        };
        if !demo && key.trim().is_empty() && base.is_none() {
            return Ok(None);
        }
        ensure!(!key.contains(char::is_control), "Invalid API token");
        let model = model.unwrap_or_else(|| default_model.into());
        validate_model(&model)?;
        let mut client = AIClient::new(provider, key, model);
        if let Some(base) = base {
            client.base_url = base;
        }
        client.user = options
            .user
            .or_else(|| setting("SILANTUI_USER").filter(|_| !redirected))
            .or(saved.user);
        Ok(Some(Self {
            client,
            system: options.system,
        }))
    }
    pub fn model(&self) -> &str {
        &self.client.model
    }
    pub fn base_url(&self) -> &str {
        &self.client.base_url
    }
    pub fn user(&self) -> Option<&str> {
        self.client.user.as_deref()
    }
    pub fn with_model(&self, model: &str) -> Result<Self> {
        validate_model(model)?;
        let mut client = self.client.clone();
        client.model = model.to_owned();
        Ok(Self {
            client,
            system: self.system.clone(),
        })
    }
    fn input(prompt: &str) -> Result<[Message; 1]> {
        ensure!(!prompt.trim().is_empty(), "Provide a nonempty prompt");
        Ok([Message::new("user", prompt)])
    }
    pub fn submit(&self, prompt: &str) -> Result<String> {
        self.client
            .chat(&Self::input(prompt)?, self.system.as_deref(), 0.7)
    }
    pub fn stream(&self, prompt: &str) -> Result<ResponseStream> {
        self.client
            .chat_stream(&Self::input(prompt)?, self.system.as_deref(), 0.7)
    }
}
