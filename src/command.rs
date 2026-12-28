use crate::session::atomic_write;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    pub description: String,
    pub aliases: Vec<String>,
    pub category: String,
    pub usage: String,
    pub requires_args: bool,
}
impl CommandInfo {
    fn matches(&self, key: &str) -> bool {
        self.name == key || self.aliases.iter().any(|a| a == key)
    }
}
type Handler<T, R> = Box<dyn Fn(&mut T, &str) -> Result<R>>;
pub struct CommandBuilder<T, R = ()> {
    info: CommandInfo,
    handler: Handler<T, R>,
}
impl<T, R> CommandBuilder<T, R> {
    pub fn new(name: &str, handler: impl Fn(&mut T, &str) -> Result<R> + 'static) -> Self {
        Self {
            info: CommandInfo {
                name: name.into(),
                aliases: vec![],
                description: String::new(),
                usage: format!("/{name}"),
                category: "General".into(),
                requires_args: false,
            },
            handler: Box::new(handler),
        }
    }
    pub fn aliases(mut self, aliases: &[&str]) -> Self {
        self.info.aliases = aliases.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn description(mut self, description: &str) -> Self {
        self.info.description = description.into();
        self
    }
    pub fn category(mut self, category: &str) -> Self {
        self.info.category = category.into();
        self
    }
    pub fn usage(mut self, usage: &str) -> Self {
        self.info.usage = usage.into();
        self
    }
    pub fn requires_args(mut self, required: bool) -> Self {
        self.info.requires_args = required;
        self
    }
}
/// Shared command metadata and dispatch validation. Bindings that own their
/// callbacks outside Rust store only the metadata with a unit payload.
pub struct CommandCatalog<H = ()> {
    entries: Vec<(CommandInfo, H)>,
}
impl<H> Default for CommandCatalog<H> {
    fn default() -> Self {
        Self { entries: vec![] }
    }
}
impl<H> CommandCatalog<H> {
    pub fn insert(&mut self, info: CommandInfo, handler: H) -> Result<()> {
        let mut keys = std::collections::HashSet::new();
        for name in std::iter::once(&info.name).chain(&info.aliases) {
            ensure!(
                valid_name(name) && keys.insert(name) && self.get(name).is_none(),
                "Invalid or duplicate command: {name}"
            );
        }
        self.entries.push((info, handler));
        Ok(())
    }
    pub fn remove(&mut self, name: &str) -> bool {
        if let Some(i) = self.entries.iter().position(|(info, _)| info.matches(name)) {
            self.entries.remove(i);
            true
        } else {
            false
        }
    }
    pub fn get(&self, name: &str) -> Option<&CommandInfo> {
        self.list().find(|info| info.matches(name))
    }
    fn list(&self) -> impl Iterator<Item = &CommandInfo> {
        self.entries.iter().map(|(info, _)| info)
    }
    pub fn resolve(&self, name: &str, args: &str) -> Result<(&CommandInfo, &H)> {
        let (info, handler) = self
            .entries
            .iter()
            .find(|(info, _)| info.matches(name))
            .with_context(|| format!("Unknown command: /{name}"))?;
        ensure!(
            !info.requires_args || !args.trim().is_empty(),
            "Usage: {}",
            info.usage
        );
        Ok((info, handler))
    }
}

pub struct CommandRegistry<T, R = ()> {
    catalog: CommandCatalog<Handler<T, R>>,
}
impl<T, R> Default for CommandRegistry<T, R> {
    fn default() -> Self {
        Self {
            catalog: CommandCatalog::default(),
        }
    }
}
impl<T, R> CommandRegistry<T, R> {
    pub fn register(&mut self, cmd: CommandBuilder<T, R>) -> Result<()> {
        self.catalog.insert(cmd.info, cmd.handler)
    }
    pub fn unregister(&mut self, name: &str) -> bool {
        self.catalog.remove(name)
    }
    pub fn get(&self, name: &str) -> Option<&CommandInfo> {
        self.catalog.get(name)
    }
    pub fn list_commands(&self) -> impl Iterator<Item = &CommandInfo> {
        self.catalog.list()
    }
    pub fn execute(&self, name: &str, app: &mut T, args: &str) -> Result<R> {
        let (_, handler) = self.catalog.resolve(name, args)?;
        handler(app, args)
    }
    pub fn help(&self) -> String {
        self.list_commands()
            .map(|cmd| format!("{:<24} {}", cmd.usage, cmd.description))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\'])
        && !name.contains(char::is_whitespace)
        && !name.contains(char::is_control)
}

pub struct CommandManager {
    path: PathBuf,
    pub commands: BTreeMap<String, Value>,
}
impl CommandManager {
    pub(crate) fn directory(&self) -> &std::path::Path {
        self.path.parent().expect("commands.json has a parent")
    }

    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let path = dir.into().join("commands.json");
        let commands = if path.try_exists()? {
            serde_json::from_slice(&fs::read(&path)?)?
        } else {
            BTreeMap::from([
                ("chat".into(), json!({"description":"Quick chat with LLM"})),
                ("ai".into(), json!({"description":"AI assistant"})),
            ])
        };
        Ok(Self { path, commands })
    }
    pub fn save(&self) -> Result<()> {
        atomic_write(&self.path, &serde_json::to_vec_pretty(&self.commands)?)
    }
    fn replace(&mut self, updated: BTreeMap<String, Value>) -> Result<()> {
        atomic_write(&self.path, &serde_json::to_vec_pretty(&updated)?)?;
        self.commands = updated;
        Ok(())
    }
    pub fn profile(&self, name: &str) -> Result<&Value> {
        self.commands
            .get(name)
            .filter(|entry| entry.is_object() && entry.get("command").is_none())
            .with_context(|| format!("Unknown model profile {name}"))
    }
    pub fn add_command(&mut self, name: &str, value: Value) -> Result<()> {
        ensure!(valid_name(name) && value.is_object(), "Invalid command");
        let mut updated = self.commands.clone();
        updated.insert(name.into(), value);
        self.replace(updated)
    }
    pub fn remove_command(&mut self, name: &str) -> Result<bool> {
        let mut updated = self.commands.clone();
        if updated.remove(name).is_none() {
            return Ok(false);
        }
        self.replace(updated)?;
        Ok(true)
    }
    pub fn add_alias(&mut self, name: &str, target: &str) -> Result<()> {
        ensure!(!target.trim().is_empty(), "Missing alias target");
        ensure!(
            self.commands
                .get(name)
                .is_none_or(|v| v["command"].is_string()),
            "Name already used by a launch profile"
        );
        self.add_command(name, json!({"command":target.trim()}))
    }
    pub fn list_aliases(&self) -> BTreeMap<&str, &str> {
        self.commands
            .iter()
            .filter_map(|(k, v)| Some((k.as_str(), v["command"].as_str()?)))
            .collect()
    }
}
