//! Terminal-only input and resize subscription. No stdin reader for pipes or
//! noninteractive callers. Preserve output processing and the host's Ctrl+C.
use super::super::keyboard::{Keyboard, Lease};
use super::super::layout::motion_phase;
use super::ExperimentView;
use crate::{LiveRegion, LogLayout, Surface};
use crossterm::event::{Event, KeyCode, KeyEventKind};
use std::{
    io::{self, IsTerminal},
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Clone)]
pub struct ExperimentFrame {
    state: Arc<Mutex<ExperimentView>>,
    keys: bool,
    started: Instant,
    tick_only: bool,
}
impl ExperimentFrame {
    pub fn update(
        &self,
        change: impl FnOnce(&mut ExperimentView) -> io::Result<()>,
    ) -> io::Result<()> {
        change(
            &mut *self
                .state
                .lock()
                .map_err(|_| io::Error::other("Experiment unavailable"))?,
        )
    }
    pub fn draw(
        &self,
        region: &mut LiveRegion,
        s: Surface,
        height: usize,
        finished: bool,
    ) -> io::Result<String> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Experiment unavailable"))?;
        let row = region.view_offset(s, height);
        let height = height.saturating_sub(row).max(1);
        if finished {
            let limit = if region.is_active() && state.expanded() {
                height.max(1)
            } else {
                usize::MAX
            };
            return Ok(region.finish(state.render(s, limit, false)));
        }
        let elapsed = self.started.elapsed();
        let secs = elapsed.as_secs();
        let mut header = state.title.clone();
        let timer = format!("{:02}:{:02}", secs / 60, secs % 60);
        if super::cells(&header) + timer.len() + 8 < s.width {
            header += &format!("   {timer}");
        }
        let header = LogLayout::new(s).live_heading(&header, motion_phase(elapsed));
        if self.tick_only {
            return Ok(region.tick_view(row, &header));
        }
        let body = state.render_with_title(s, height.saturating_sub(1).max(1), self.keys, header);
        Ok(region.resize(s.width, height, body, 0))
    }
    fn input(&self) -> io::Result<bool> {
        if !self.keys {
            return Ok(false);
        }
        if let Some(Event::Key(key)) = Keyboard::shortcut()?
            && key.kind == KeyEventKind::Press
        {
            self.update(|v| {
                match key.code {
                    KeyCode::Char('d' | ' ') => v.expand(!v.expanded()),
                    KeyCode::Char('n') | KeyCode::PageDown => v.page(1),
                    KeyCode::Char('p') | KeyCode::PageUp => v.page(-1),
                    _ => {}
                }
                Ok(())
            })?;
            return Ok(true);
        }
        Ok(false)
    }
}

pub struct ExperimentSession {
    pub frame: ExperimentFrame,
    worker: Option<super::super::progress::RefreshLoop>,
    _keyboard: Option<Lease>,
}
impl ExperimentSession {
    pub fn start(
        view: ExperimentView,
        terminal: bool,
        interactive: bool,
        mut redraw: impl FnMut(&ExperimentFrame) -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let keyboard = if terminal && interactive && io::stdin().is_terminal() {
            Some(Keyboard::Shortcuts.acquire()?)
        } else {
            None
        };
        let frame = ExperimentFrame {
            state: Arc::new(Mutex::new(view)),
            keys: keyboard.is_some(),
            started: Instant::now(),
            tick_only: false,
        };
        let worker = if terminal {
            let mut snapshot = frame.clone();
            let mut size = crossterm::terminal::size().ok();
            let mut last = 0;
            Some(super::super::progress::RefreshLoop::start(
                "silantui-experiment",
                move || {
                    let elapsed = snapshot.started.elapsed();
                    let now = elapsed.as_secs();
                    let current = crossterm::terminal::size().ok();
                    snapshot.tick_only =
                        !(snapshot.input().unwrap_or(false) || current != size || now != last);
                    if !snapshot.tick_only || motion_phase(elapsed).is_some() {
                        size = current;
                        last = now;
                        return redraw(&snapshot);
                    }
                    true
                },
            )?)
        } else {
            None
        };
        Ok(Self {
            frame,
            worker,
            _keyboard: keyboard,
        })
    }
    pub fn stop(mut self) -> ExperimentFrame {
        if let Some(worker) = self.worker.take() {
            worker.stop()
        }
        self.frame
    }
}
