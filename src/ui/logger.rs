//! Append-only terminal output for batch work, independent of the full-screen backend.
use super::mix;
use ratatui::style::Color;
use std::{
    io::{self, Write},
    path::Path,
    sync::Arc,
};
mod experiment;
mod file;
mod groups;
mod layout;
mod progress;
mod region;
mod section;
mod step;
mod stream;
mod surface;
mod table;
use crate::ui::clean;
pub use experiment::*;
pub use file::*;
pub use groups::*;
pub use layout::*;
pub use progress::*;
pub use region::*;
pub use section::SectionGraphics;
pub use step::*;
pub use stream::*;
pub use surface::*;
pub use table::*;

const START: Color = Color::Rgb(65, 184, 131);
const END: Color = Color::Rgb(101, 116, 205);
pub fn gradient(text: &str, start: Color, end: Color) -> Vec<(char, Color)> {
    let last = text.chars().count().saturating_sub(1).max(1) as f64;
    text.chars()
        .enumerate()
        .map(|(i, c)| (c, mix(start, end, i as f64 / last)))
        .collect()
}
pub fn banner_art(name: &str, font: &str) -> Result<String, String> {
    let font = match font {
        "slant" => figlet_rs::FIGlet::slant(),
        "standard" => figlet_rs::FIGlet::standard(),
        "small" => figlet_rs::FIGlet::small(),
        "big" => figlet_rs::FIGlet::big(),
        _ => return Err(format!("Unknown font: {font}")),
    }?;
    font.convert(name)
        .map(|s| s.to_string())
        .ok_or_else(|| "Unsupported text".to_string())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
pub enum Level {
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}
pub struct ModernLogger<W: Write> {
    output: W,
    follow_terminal: bool,
    step_number: usize,
    in_step: bool,
    section_title: String,
    pub level: Level,
    pub color: bool,
    pub section_graphics: SectionGraphics,
    pub width: usize,
    pub name: String,
    pub file: Option<Arc<LogFile>>,
}
impl<W: Write> ModernLogger<W> {
    pub fn new(output: W, level: Level) -> Self {
        Self {
            output,
            follow_terminal: false,
            step_number: 0,
            in_step: false,
            section_title: String::new(),
            level,
            color: false,
            section_graphics: SectionGraphics::Text,
            width: 80,
            name: "app".into(),
            file: None,
        }
    }
    pub fn into_inner(self) -> W {
        self.output
    }
    pub fn print(&mut self, text: &str) -> io::Result<()> {
        if let Some(file) = &self.file {
            file.transcript(&format!("{text}\n"))?;
        }
        writeln!(self.output, "{text}")
    }
    pub fn restore(&mut self, file: LogFile) {
        let (name, section, step) = file.context();
        if !name.is_empty() {
            self.name = name;
        }
        self.section_title = section;
        self.step_number = step;
        self.file = Some(Arc::new(file));
    }
    pub fn current_section(&self) -> &str {
        &self.section_title
    }
    pub fn step_number(&self) -> usize {
        self.step_number
    }
    fn save_outline(&self) -> io::Result<()> {
        if let Some(file) = &self.file {
            file.outline(&self.name, &self.section_title, self.step_number)?;
        }
        Ok(())
    }
    pub fn log(&mut self, level: Level, text: &str) -> io::Result<()> {
        if level < self.level {
            return Ok(());
        }

        let s = self.surface();
        let now = chrono::Local::now();
        let label = format!("{level:?}").to_uppercase();
        let body = s.markup(text);
        if let Some(file) = &self.file {
            file.append(&format!(
                "{} - {} - {label} - {}\n",
                now.format("%Y-%m-%d %H:%M:%S"),
                clean(&self.name),
                plain(&body)
            ))?;
        }
        let style = match level {
            Level::Debug => MUTED,
            Level::Info => MUTED,
            Level::Warning => "bold yellow",
            Level::Error => "red",
            Level::Critical => "bold red",
        };
        writeln!(
            self.output,
            "{}",
            LogLayout::new(s).record(&now.format("%H:%M:%S").to_string(), &label, style, &body,)
        )
    }
    pub fn debug(&mut self, text: &str) -> io::Result<()> {
        self.log(Level::Debug, text)
    }
    pub fn info(&mut self, text: &str) -> io::Result<()> {
        self.log(Level::Info, text)
    }
    pub fn warning(&mut self, text: &str) -> io::Result<()> {
        self.log(Level::Warning, text)
    }
    pub fn error(&mut self, text: &str) -> io::Result<()> {
        self.log(Level::Error, text)
    }
    pub fn critical(&mut self, text: &str) -> io::Result<()> {
        self.log(Level::Critical, text)
    }
    pub fn exception(&mut self, error: &dyn std::error::Error) -> io::Result<()> {
        self.error(&error.to_string())
    }

    pub fn surface(&self) -> Surface {
        let width = if self.follow_terminal {
            crossterm::terminal::size().map_or(self.width, |size| usize::from(size.0).max(1))
        } else {
            self.width
        };
        Surface {
            width,
            color: self.color,
        }
    }
    pub fn gradient_text(&mut self, text: &str) -> io::Result<()> {
        let layout = LogLayout::new(self.surface());
        self.print(&layout.block(&layout.inner.shade(text)))
    }
    pub fn highlight(&mut self, text: &str) -> io::Result<()> {
        self.gradient_text(&format!("◆ {text}"))
    }
    pub fn success(&mut self, text: &str) -> io::Result<()> {
        let layout = LogLayout::new(self.surface());
        let s = layout.inner;
        self.print(&layout.block(&s.wrap(&format!("{} {}", s.paint("✓", ACCENT), s.markup(text)))))
    }
    pub fn section(&mut self, text: &str) -> io::Result<()> {
        if self.in_step {
            return Err(io::Error::other(
                "Finish the running step before changing section",
            ));
        }
        let s = self.surface();
        if let Some(file) = &self.file {
            file.transcript(&format!("{}\n", s.markup(text)))?;
        }
        writeln!(
            self.output,
            "{}",
            LogLayout::new(s).section(text, self.section_graphics)
        )?;
        self.section_title = text.into();
        self.step_number = 0;
        self.save_outline()
    }
    /// Number steps independently within each section.
    pub fn step(&mut self, text: &str) -> io::Result<()> {
        let number = self.reserve_step(text)?;
        let s = self.surface();
        let layout = LogLayout::new(s);
        let line = if s.color {
            layout.step_line(number, text, StepStatus::Running)
        } else {
            layout.step(number, text)
        };
        writeln!(self.output, "{line}")
    }
    fn reserve_step(&mut self, text: &str) -> io::Result<usize> {
        if self.in_step {
            return Err(io::Error::other("Finish the running step first"));
        }
        let number = self
            .step_number
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Step counter overflow"))?;
        // Keep the section tab and each action distinct, including after a
        // completed live view. Visual spacing stays out of the transcript.
        if number > 1 || !self.section_title.is_empty() {
            writeln!(self.output)?;
        }
        if let Some(file) = &self.file {
            let line = LogLayout::new(self.surface()).step(number, text);
            file.transcript(&format!("{line}\n"))?;
        }
        self.step_number = number;
        self.save_outline()?;
        Ok(number)
    }
    pub fn stage(&mut self, text: &str) -> io::Result<()> {
        let layout = LogLayout::new(self.surface());
        let s = layout.inner;
        self.print(&layout.block(&s.paint(&s.wrap(&s.markup(text)), "bold green")))
    }
    fn panel(&mut self, title: &str, body: &str, edge: &str, center: bool) -> io::Result<()> {
        let layout = LogLayout::new(self.surface());
        let s = layout.inner;
        let title = s.paint(
            &s.markup(title),
            if edge == "red" {
                "bold red"
            } else {
                "bold green"
            },
        );
        self.print(&layout.block(&s.panel(
            &s.markup(body),
            PanelStyle {
                title: &title,
                edge,
                center,
                ..PanelStyle::default()
            },
        )))
    }
    pub fn info_panel(&mut self, title: &str, message: &str) -> io::Result<()> {
        self.panel(title, message, EDGE, false)
    }
    pub fn error_box(&mut self, message: &str) -> io::Result<()> {
        self.panel("ERROR", message, "red", false)
    }
    pub fn banner(
        &mut self,
        name: &str,
        title: &str,
        description: &str,
        font: &str,
    ) -> io::Result<()> {
        let layout = LogLayout::new(self.surface());
        if font == "compact" {
            return self.print(&layout.compact_banner(name, title, description));
        }
        let art = banner_art(&clean(name), font).map_err(io::Error::other)?;
        if art
            .lines()
            .any(|l| cells(l.trim_end()) > layout.inner.width)
            || art.trim().is_empty()
        {
            self.gradient_text(&clip(name, layout.inner.width))?;
        } else {
            for line in art.trim_end().lines() {
                self.gradient_text(line.trim_end())?
            }
            self.print("")?;
        }
        self.panel(title, description, EDGE, true)
    }
    /// Align configuration with the banner's body and wrap between fields.
    pub fn metadata(&mut self, fields: &[(String, String)]) -> io::Result<()> {
        let fields: Vec<_> = fields.iter().map(|(k, v)| Metric::new(k, v, "")).collect();
        let layout = LogLayout::new(self.surface()).panel_content();
        self.print(&experiment::metrics(layout, &fields))
    }
    pub fn table(&self, title: &str) -> LogTable {
        LogTable::report(title)
    }
    pub fn print_table(&mut self, table: &LogTable) -> io::Result<()> {
        self.print(&table.render(self.surface()))
    }
    pub fn file_saved(&mut self, path: &Path, name: Option<&str>) -> io::Result<()> {
        let label = name.map(|n| format!("({}) ", clean(n))).unwrap_or_default();
        let mut text = clean(&path.display().to_string());
        if self.color
            && let Ok(url) = url::Url::from_file_path(std::path::absolute(path)?)
        {
            text = format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
        }
        self.print(&LogLayout::new(self.surface()).block(&format!("{label}File saved: {text}")))
    }

    fn task(&mut self, total: u64, description: &str, transient: bool) -> Progress<'_, W> {
        self.start_task(ProgressState::new(total, description, transient))
    }
    pub fn resume_progress(&mut self) -> Option<Progress<'_, W>> {
        let state = self.file.as_ref()?.pending()?;
        Some(self.start_task(state))
    }
    fn start_task(&mut self, mut state: ProgressState) -> Progress<'_, W> {
        state.start();
        Progress {
            journal: ProgressJournal::new(self.file.clone(), &self.name),
            last_draw: None,
            logger: self,
            state,
        }
    }
    pub fn progress(&mut self, total: u64, description: &str) -> Progress<'_, W> {
        self.task(total, description, false)
    }
    pub fn tmp_progress(&mut self, total: u64, description: &str) -> Progress<'_, W> {
        self.task(total, description, true)
    }
}
impl ModernLogger<Vec<u8>> {
    /// Drain a rendered frame without discarding the logger's section state.
    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }
}
impl ModernLogger<io::Stdout> {
    pub fn terminal(level: Level) -> Self {
        use io::IsTerminal;
        let mut logger = Self::new(io::stdout(), level);
        logger.follow_terminal = logger.output.is_terminal();
        logger.color = logger.output.is_terminal()
            && ansi_terminal()
            && std::env::var_os("NO_COLOR").is_none();
        if logger.color {
            logger.section_graphics = SectionGraphics::detect();
        }
        logger.file = LogFile::default_run(5 * 1024 * 1024, 3);
        if let Ok((width, _)) = crossterm::terminal::size() {
            logger.width = width.into()
        }
        logger
    }
}

/// On Windows this enables virtual terminal processing before the first escape.
pub fn ansi_terminal() -> bool {
    if std::env::var_os("TERM").is_some_and(|v| v == "dumb") {
        return false;
    }
    #[cfg(windows)]
    return crossterm::ansi_support::supports_ansi();
    #[cfg(not(windows))]
    true
}
