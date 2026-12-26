//! A running action owns one header and, optionally, a preview of its successor.
//! Only entering the action advances the persisted section counter.
use super::{LiveRegion, LogLayout, MUTED, ModernLogger, Surface, cells, clip};
use std::io::{self, Write};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Waiting,
    Running,
    Completed,
    Failed,
}
impl StepStatus {
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Waiting => ("○", MUTED),
            Self::Running => ("❯", "bold blue"),
            Self::Completed => ("✓", "bold green"),
            Self::Failed => ("×", "bold red"),
        }
    }
}
impl LogLayout {
    pub fn step_line(self, number: usize, text: &str, status: StepStatus) -> String {
        let s = self.inner;
        let (mark, style) = status.label();
        let label = format!("{mark} {number:02}  ");
        if cells(&label) >= s.width {
            return self.block(&s.paint(&clip(label.trim_end(), s.width), style));
        }
        let mut body = s.markup(text);
        if status == StepStatus::Waiting {
            body = s.paint(
                &clip(&body.replace('\n', " "), s.width - cells(&label)),
                MUTED,
            );
        }
        self.prefixed(&s.paint(&label, style), &body)
    }
}

pub(super) struct RunningStep {
    pub number: usize,
    pub title: String,
    next: Option<String>,
    pub live: bool,
    pub body: String,
    pub surface: Surface,
    pub height: usize,
    pub viewing: bool,
}

impl RunningStep {
    pub fn append(&mut self, text: &str) {
        if !self.body.is_empty() && !text.is_empty() {
            self.body.push('\n');
        }
        self.body.push_str(text);
    }
    pub fn compose(&self, status: StepStatus, view: &str, reserved: usize) -> String {
        let layout = LogLayout::new(self.surface);
        let mut output = layout.step_line(self.number, &self.title, status);
        let running = status == StepStatus::Running;
        if running && output.lines().count() >= self.height {
            output = clip(&output.replace('\n', " "), self.surface.width);
        }
        for part in [&self.body[..], view] {
            if !part.is_empty() {
                output.push('\n');
                output.push_str(part);
            }
        }
        if running
            && let Some(next) = &self.next
            && let Some(number) = self.number.checked_add(1)
            && output.lines().count() + 2 + reserved < self.height
        {
            output += "\n\n";
            output += &layout.step_line(number, next, StepStatus::Waiting);
        }
        output
    }
}

impl<W: Write> ModernLogger<W> {
    pub fn begin_step(
        &mut self,
        region: &mut LiveRegion,
        title: &str,
        next: Option<&str>,
        live: bool,
        height: usize,
    ) -> io::Result<()> {
        if region.is_active() || region.step.is_some() {
            return Err(io::Error::other("Finish the active step or view first"));
        }
        let number = self.reserve_step(title)?;
        let surface = self.surface();
        let step = RunningStep {
            number,
            title: title.to_owned(),
            next: next.map(str::to_owned),
            live,
            body: String::new(),
            surface,
            height: height.max(1),
            viewing: false,
        };
        if live {
            let frame = step.compose(StepStatus::Running, "", 0);
            write!(
                self.output,
                "{}",
                region.resize(surface.width, height, frame, 0)
            )?;
        } else {
            writeln!(
                self.output,
                "{}",
                LogLayout::new(surface).step(number, title)
            )?;
        }
        region.step = Some(step);
        self.in_step = true;
        Ok(())
    }
    pub fn end_step(&mut self, region: &mut LiveRegion, success: bool) -> io::Result<()> {
        if !self.in_step || region.is_active() {
            return Err(io::Error::other(
                "Expected a running step without an active view",
            ));
        }
        let step = region
            .step
            .take()
            .ok_or_else(|| io::Error::other("No running step"))?;
        self.in_step = false;
        let outcome = if success { "completed" } else { "failed" };
        let record = format!("Step {:02} {outcome}", step.number);
        if step.live {
            let status = if success {
                StepStatus::Completed
            } else {
                StepStatus::Failed
            };
            write!(
                self.output,
                "{}",
                region.finish(step.compose(status, "", 0))
            )?;
        } else if !success {
            writeln!(self.output, "{record}")?;
        }
        if let Some(file) = &self.file {
            file.transcript(&format!("{record}\n"))?;
        }
        Ok(())
    }
}
