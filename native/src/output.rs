//! One serialized writer per logger. Tasks retain it independently of the C handle.
use silantui::{
    LiveRegion, ModernLogger, ProgressJournal, ProgressState, ProgressTicker, ProgressUpdate,
    SectionGraphics, StreamView, Surface, ansi_terminal,
};
use std::{
    io::{self, IsTerminal, Write},
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

pub type Core = ModernLogger<Vec<u8>>;
#[derive(Clone)]
pub struct Output(Arc<Mutex<Console>>);
pub struct Console {
    pub log: Core,
    terminal: bool,
    stderr: bool,
    region: LiveRegion,
    active: bool,
}
impl Output {
    pub fn new(log: Core, stderr: bool) -> Self {
        let terminal = if stderr {
            io::stderr().is_terminal()
        } else {
            io::stdout().is_terminal()
        } && ansi_terminal();
        Self(Arc::new(Mutex::new(Console {
            log,
            terminal,
            stderr,
            region: LiveRegion::default(),
            active: false,
        })))
    }
    pub fn lock(&self) -> io::Result<MutexGuard<'_, Console>> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("Console unavailable"))
    }
    pub fn prompt(&self, question: silantui::Question) -> io::Result<silantui::Answer> {
        let terminal = self.lock()?.terminal;
        question.run(
            terminal,
            |frame| {
                let mut console = self.lock()?;
                let height = console.resize();
                let surface = console.log.surface();
                let text = frame.draw(&mut console.region, surface, height);
                console.write(&text)
            },
            silantui::Question::poll,
        )
    }
    pub fn render(&self, f: impl FnOnce(&mut Core) -> io::Result<()>) -> io::Result<()> {
        let mut c = self.lock()?;
        c.resize();
        let result = f(&mut c.log);
        let frame = c.log.take_output();
        result?;
        let out = c
            .region
            .insert(std::str::from_utf8(&frame).map_err(io::Error::other)?);
        c.write(&out)
    }
    fn claim(&self) -> io::Result<Lease> {
        let mut console = self.lock()?;
        if console.active {
            return Err(io::Error::other("Finish the active live view first"));
        }
        console.active = true;
        Ok(Lease(self.clone()))
    }
}
struct Lease(Output);
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut c) = self.0.lock() {
            c.active = false;
            if c.region.is_active() {
                let clear = c.region.finish(String::new());
                let _ = c.write(&clear);
            }
        }
    }
}
impl Console {
    pub fn step(&mut self, start: Option<(&str, Option<&str>)>, success: bool) -> io::Result<()> {
        if self.active {
            return Err(io::Error::other("Finish the active view first"));
        }
        let height = self.resize();
        let result = match start {
            Some((title, next)) => {
                self.log
                    .begin_step(&mut self.region, title, next, self.terminal, height)
            }
            None => self.log.end_step(&mut self.region, success),
        };
        let frame = self.log.take_output();
        result?;
        self.write(std::str::from_utf8(&frame).map_err(io::Error::other)?)
    }
    fn resize(&mut self) -> usize {
        let (w, h) = crossterm::terminal::size().unwrap_or((80, 24));
        self.log.width = usize::from(w.max(1));
        self.log.color = self.terminal && std::env::var_os("NO_COLOR").is_none();
        self.log.section_graphics = if self.log.color && !self.region.is_active() {
            SectionGraphics::detect()
        } else {
            SectionGraphics::Text
        };
        usize::from(h.max(1))
    }
    fn write(&self, text: &str) -> io::Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        fn send(mut sink: impl Write, text: &str) -> io::Result<()> {
            sink.write_all(text.as_bytes())?;
            sink.flush()
        }
        if self.stderr {
            send(io::stderr().lock(), text)
        } else {
            send(io::stdout().lock(), text)
        }
    }
    fn draw(&mut self, state: &ProgressState) -> io::Result<()> {
        let height = self.resize();
        let s = self.log.surface();
        let frame = if self.terminal {
            self.region.progress(state, s, height)
        } else if state.stopped() && !state.transient {
            state.render(s) + "\n"
        } else {
            return Ok(());
        };
        self.write(&frame)
    }
}

pub struct Task {
    output: Output,
    lease: Option<Lease>,
    pub state: ProgressState,
    journal: ProgressJournal,
    ticker: Option<ProgressTicker>,
}
impl Task {
    pub fn new(output: &Output, state: ProgressState) -> io::Result<Self> {
        let c = output.lock()?;
        Ok(Self {
            output: output.clone(),
            lease: None,
            state,
            journal: ProgressJournal::new(c.log.file.clone(), &c.log.name),
            ticker: None,
        })
    }
    pub fn start(&mut self) -> io::Result<()> {
        if self.state.running() || self.state.stopped() {
            return Ok(());
        }
        let lease = self.output.claim()?;
        let mut initial = self.state.clone();
        initial.start();
        self.journal.update(&initial, true)?;
        let mut c = self.output.lock()?;
        if c.terminal {
            c.draw(&initial)?;
            let output = self.output.clone();
            self.ticker = Some(ProgressTicker::start(initial.clone(), move |snapshot| {
                let state = snapshot.lock().unwrap().clone();
                output.lock().and_then(|mut c| c.draw(&state)).is_ok()
            })?);
        }
        self.state = initial;
        self.lease = Some(lease);
        Ok(())
    }
    pub fn update(
        &mut self,
        completed: Option<u64>,
        advance: u64,
        total: Option<u64>,
        description: Option<&str>,
        refresh: bool,
    ) -> io::Result<()> {
        let change = ProgressUpdate {
            completed,
            advance,
            total,
            description: description.map(String::from),
        };
        let ticker = if refresh { self.ticker.as_ref() } else { None };
        change.apply(&mut self.state, &mut self.journal, ticker)
    }
    pub fn checkpoint(&mut self) -> io::Result<()> {
        self.journal.update(&self.state, true)
    }
    pub fn refresh(&self) -> io::Result<()> {
        if let Some(t) = &self.ticker {
            t.update(&self.state);
            self.output.lock()?.draw(&self.state)?;
        }
        Ok(())
    }
    pub fn stop(&mut self) -> io::Result<()> {
        if self.state.stopped() {
            return Ok(());
        }
        let _lease = match self.lease.take() {
            Some(l) => l,
            None => self.output.claim()?,
        };
        self.state.stop();
        if let Some(t) = self.ticker.take() {
            t.stop()
        }
        let saved = self.checkpoint();
        self.output.lock()?.draw(&self.state)?;
        saved
    }
}
impl Drop for Task {
    fn drop(&mut self) {
        if self.state.running() {
            let _ = self.stop();
        }
    }
}

pub struct Stream {
    lease: Option<Lease>,
    view: StreamView,
    width: usize,
    interval: f64,
    last: Option<Instant>,
    text: String,
    elapsed: f64,
}
impl Stream {
    pub fn new(output: &Output, view: StreamView, width: usize, interval: f64) -> io::Result<Self> {
        Ok(Self {
            lease: Some(output.claim()?),
            view,
            width,
            interval,
            last: None,
            text: String::new(),
            elapsed: 0.,
        })
    }
    fn frame(&self, mut s: Surface) -> String {
        if self.width > 0 {
            s.width = s.width.min(self.width)
        }
        self.view.render(s, &self.text, self.elapsed)
    }
    pub fn update(&mut self, text: &str, elapsed: f64) -> io::Result<()> {
        let lease = self
            .lease
            .as_ref()
            .ok_or_else(|| io::Error::other("Stream closed"))?;
        self.text.clear();
        self.text.push_str(text);
        self.elapsed = elapsed;
        let mut c = lease.0.lock()?;
        if c.terminal
            && self
                .last
                .is_none_or(|t| t.elapsed().as_secs_f64() >= self.interval)
        {
            let height = c.resize();
            let frame = self.frame(c.log.surface());
            let skip = frame.lines().count().saturating_sub(height);
            let draw = c
                .region
                .replace(frame.lines().skip(skip).collect::<Vec<_>>().join("\n"));
            c.write(&draw)?;
            self.last = Some(Instant::now());
        }
        Ok(())
    }
    pub fn stop(&mut self) -> io::Result<()> {
        if let Some(lease) = self.lease.take() {
            let mut c = lease.0.lock()?;
            c.resize();
            let final_frame = self.frame(c.log.surface());
            let out = c.region.finish(final_frame);
            c.write(&out)?;
        }
        Ok(())
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

use silantui::{ExperimentFrame, ExperimentSession, ExperimentView};
impl Console {
    fn experiment(&mut self, frame: &ExperimentFrame, finished: bool) -> io::Result<()> {
        if !finished && !self.terminal {
            return Ok(());
        }
        let height = self.resize();
        let text = frame.draw(&mut self.region, self.log.surface(), height, finished)?;
        self.write(&text)
    }
}

pub struct Experiment {
    output: Output,
    running: Option<(ExperimentSession, Lease)>,
}
impl Experiment {
    pub fn open(output: &Output, title: &str, interactive: bool) -> io::Result<Self> {
        let lease = output.claim()?;
        let (terminal, file) = {
            let c = output.lock()?;
            (c.terminal, c.log.file.clone())
        };
        let sink = output.clone();
        let session = ExperimentSession::start(
            ExperimentView::new(title, file),
            terminal,
            interactive,
            move |frame| {
                sink.lock()
                    .and_then(|mut c| c.experiment(frame, false))
                    .is_ok()
            },
        )?;
        let result = Self {
            output: output.clone(),
            running: Some((session, lease)),
        };
        result.change(|_| Ok(()))?;
        Ok(result)
    }
    fn frame(&self) -> io::Result<&silantui::ExperimentFrame> {
        let (session, _) = self
            .running
            .as_ref()
            .ok_or_else(|| io::Error::other("Experiment closed"))?;
        Ok(&session.frame)
    }
    pub fn record(&self, text: &str) -> io::Result<()> {
        self.frame()?.update(|view| view.record(text))
    }
    pub fn change(&self, f: impl FnOnce(&mut ExperimentView) -> io::Result<()>) -> io::Result<()> {
        let frame = self.frame()?;
        frame.update(f)?;
        self.output.lock()?.experiment(frame, false)
    }
    pub fn stop(&mut self) -> io::Result<()> {
        if let Some((session, _lease)) = self.running.take() {
            let frame = session.stop();
            self.output.lock()?.experiment(&frame, true)?;
        }
        Ok(())
    }
}
impl Drop for Experiment {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
