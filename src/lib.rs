//! Native terminal components and streaming conversations.
pub mod app;
pub mod cli;
pub mod client;
pub mod command;
pub mod config;
pub mod llm;
pub mod session;
pub mod ui;

pub use client::{AIClient, Provider};
pub use command::{CommandBuilder, CommandInfo, CommandManager, CommandRegistry};
pub use config::{ConfigManager, Translator};
pub use llm::{Llm, ModelOptions};
pub use ratatui;
pub use session::{ChatSession, Message, SessionManager};
pub use ui::*;

pub(crate) fn try_home() -> Option<std::path::PathBuf> {
    std::env::var_os("SILANTUI_HOME")
        .map(Into::into)
        .or_else(|| std::env::home_dir().map(|dir| dir.join(".silantui")))
}

pub fn home() -> std::path::PathBuf {
    try_home().expect("set SILANTUI_HOME")
}
