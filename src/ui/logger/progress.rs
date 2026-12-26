use super::{
    ACCENT, LogLayout, MUTED, ModernLogger, ProgressGroups, Surface, cells, clip, groups::bar,
};
use std::{
    io::{self, Write},
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default)]
enum Clock {
    #[default]
    Idle,
    Running(Instant),
    Stopped(Duration),
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ProgressState {
    pub description: String,
    pub total: u64,
    pub completed: u64,
    pub transient: bool,
    #[serde(skip)]
    clock: Clock,
    elapsed_before: Duration,
    pub groups: Option<ProgressGroups>,
}
impl ProgressState {
    pub const REFRESH_INTERVAL: Duration = Duration::from_millis(100);
    pub(super) fn snapshot(&self) -> Self {
        let mut snapshot = self.clone();
        snapshot.elapsed_before = self.elapsed();
        snapshot.clock = Clock::Idle;
        snapshot
    }
    pub fn new(total: u64, description: &str, transient: bool) -> Self {
        Self {
            total,
            description: description.into(),
            completed: 0,
            transient,
            clock: Clock::Idle,
            elapsed_before: Duration::ZERO,
            groups: None,
        }
    }
    pub fn grouped(total: u64, groups: ProgressGroups) -> Result<Self, &'static str> {
        if total != groups.total() {
            return Err("Group sizes must add up to the task total");
        }
        let mut task = Self::new(total, &groups.title, false);
        task.groups = Some(groups);
        Ok(task)
    }
    pub fn start(&mut self) {
        if matches!(self.clock, Clock::Idle) {
            self.clock = Clock::Running(Instant::now())
        }
    }
    pub fn running(&self) -> bool {
        matches!(self.clock, Clock::Running(_))
    }
    pub fn stopped(&self) -> bool {
        matches!(self.clock, Clock::Stopped(_))
    }
    pub fn stop(&mut self) {
        self.clock = Clock::Stopped(self.elapsed())
    }
    fn elapsed(&self) -> Duration {
        match self.clock {
            Clock::Idle => self.elapsed_before,
            Clock::Running(start) => self.elapsed_before.saturating_add(start.elapsed()),
            Clock::Stopped(d) => d,
        }
    }
    pub fn update(&mut self, completed: Option<u64>, advance: u64) {
        if !self.stopped() {
            self.completed = completed
                .unwrap_or(self.completed)
                .saturating_add(advance)
                .min(self.total)
        }
    }
    pub fn render(&self, s: Surface) -> String {
        self.render_in(s, usize::MAX)
    }
    pub fn render_in(&self, s: Surface, height: usize) -> String {
        let layout = LogLayout::new(s);
        if let Some(groups) = &self.groups
            && layout.inner.width >= 32
            && height >= groups.len() + 9
        {
            return groups.render(layout, self.elapsed().as_secs_f64(), self.running());
        }
        layout.block(&self.line(layout.inner))
    }
    fn line(&self, s: Surface) -> String {
        let elapsed = self.elapsed();
        let pct = (100u128 * self.completed as u128)
            .checked_div(self.total as u128)
            .unwrap_or(100)
            .min(100) as usize;
        let mut stats = format!("{pct:>3}%");
        if s.width >= 26 {
            stats += &format!("  {}/{}", self.completed, self.total)
        }
        if s.width >= 44 {
            stats += &s.paint(&format!("  {}", clock(elapsed.as_secs())), MUTED)
        }
        if self.running() && s.width >= 58 && pct < 100 {
            let eta = if self.completed == 0 {
                "--:--".into()
            } else {
                clock(
                    (elapsed.as_secs_f64() * self.total.saturating_sub(self.completed) as f64
                        / self.completed as f64)
                        .ceil() as u64,
                )
            };
            stats += &s.paint(&format!("  ETA {eta}"), MUTED)
        }
        let spinner = if self.running() && pct < 100 && s.width > 32 {
            let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            format!("{} ", frames[(elapsed.as_millis() / 100 % 10) as usize])
        } else {
            String::new()
        };
        let remaining = s.width.saturating_sub(cells(&stats) + cells(&spinner) + 2);
        let desc = clip(
            &s.markup(&self.description.replace(['\n', '\r'], " ")),
            remaining.saturating_sub(if remaining >= 16 { 9 } else { 0 }),
        );
        let n = remaining.saturating_sub(cells(&desc) + 2);
        let bar = if n >= 5 {
            format!("  {}", bar(s, n, self.completed, self.total, ACCENT))
        } else {
            String::new()
        };
        if desc.is_empty() {
            return clip(stats.trim(), s.width);
        }
        format!("{}{bar}  {stats}", s.paint(&(spinner + &desc), ACCENT))
    }
}
pub(super) fn clock(t: u64) -> String {
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}

/// The language bindings share the same partial-update and checkpoint rules.
#[derive(Default)]
pub struct ProgressUpdate {
    pub completed: Option<u64>,
    pub advance: u64,
    pub total: Option<u64>,
    pub description: Option<String>,
}
impl ProgressUpdate {
    pub fn apply(
        self,
        state: &mut ProgressState,
        journal: &mut super::ProgressJournal,
        ticker: Option<&ProgressTicker>,
    ) -> io::Result<()> {
        if state.stopped() {
            return Ok(());
        }
        if let Some(total) = self.total {
            state.total = total
        }
        if let Some(name) = self.description {
            state.description = name
        }
        state.update(self.completed, self.advance);
        if state.running() {
            journal.update(state, false)?
        }
        if let Some(ticker) = ticker {
            ticker.update(state)
        }
        Ok(())
    }
}

pub struct Progress<'a, W: Write> {
    pub(super) logger: &'a mut ModernLogger<W>,
    pub(super) state: ProgressState,
    pub(super) last_draw: Option<Instant>,
    pub(super) journal: super::ProgressJournal,
}
impl<W: Write> Progress<'_, W> {
    pub fn completed(&self) -> u64 {
        self.state.completed
    }
    pub fn checkpoint(&mut self) -> io::Result<()> {
        self.journal.update(&self.state, true)
    }
    pub fn advance(&mut self, count: u64) -> io::Result<()> {
        if self.state.stopped() {
            return Ok(());
        }
        self.state.update(None, count);
        if self.state.completed == self.state.total {
            return self.finish();
        }
        self.journal.update(&self.state, false)?;
        if self.logger.color
            && self
                .last_draw
                .is_none_or(|last| last.elapsed() >= ProgressState::REFRESH_INTERVAL)
        {
            self.draw()?;
            self.last_draw = Some(Instant::now());
        }
        Ok(())
    }
    fn draw(&mut self) -> io::Result<()> {
        let line = self.state.render(self.logger.surface());
        if self.logger.color {
            write!(self.logger.output, "\r\x1b[2K")?
        }
        write!(self.logger.output, "{line}")?;
        self.logger.output.flush()
    }
    pub fn finish(&mut self) -> io::Result<()> {
        if self.state.stopped() {
            return Ok(());
        }
        self.state.stop();
        self.checkpoint()?;
        if !self.state.transient {
            self.draw()?;
            writeln!(self.logger.output)?
        } else if self.logger.color {
            write!(self.logger.output, "\r\x1b[2K")?
        }
        self.logger.output.flush()
    }
}
impl<W: Write> Drop for Progress<'_, W> {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

/// A terminal-only refresh loop. Stop it before committing the final frame.
pub struct ProgressTicker {
    state: Arc<std::sync::Mutex<ProgressState>>,
    worker: RefreshLoop,
}
pub(super) struct RefreshLoop {
    cancel: std::sync::mpsc::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}
impl RefreshLoop {
    pub(super) fn start(
        name: &str,
        mut tick: impl FnMut() -> bool + Send + 'static,
    ) -> std::io::Result<Self> {
        use std::sync::mpsc;
        let (cancel, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(ProgressState::REFRESH_INTERVAL)
                {
                    if !tick() {
                        break;
                    }
                }
            })?;
        Ok(Self { cancel, thread })
    }
    pub(super) fn stop(self) {
        drop(self.cancel);
        let _ = self.thread.join();
    }
}
impl ProgressTicker {
    pub fn start(
        initial: ProgressState,
        mut draw: impl FnMut(&std::sync::Mutex<ProgressState>) -> bool + Send + 'static,
    ) -> std::io::Result<Self> {
        let state = Arc::new(std::sync::Mutex::new(initial));
        let snapshot = state.clone();
        let worker = RefreshLoop::start("silantui-progress", move || draw(&snapshot))?;
        Ok(Self { state, worker })
    }
    pub fn update(&self, state: &ProgressState) {
        let mut snapshot = self.state.lock().unwrap();
        snapshot.completed = state.completed;
        snapshot.total = state.total;
        snapshot.description.clone_from(&state.description);
    }
    pub fn stop(self) {
        self.worker.stop();
    }
}
