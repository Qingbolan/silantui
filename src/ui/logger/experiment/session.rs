//! Terminal-only input and resize subscription. No stdin reader for pipes or
//! noninteractive callers. Preserve output processing and the host's Ctrl+C.
use super::ExperimentView;
use crate::{LiveRegion, Surface};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use std::{
    io::{self, IsTerminal},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static INPUT: AtomicBool = AtomicBool::new(false);
struct Keyboard {
    #[cfg(unix)]
    original: rustix::termios::Termios,
}
impl Keyboard {
    fn acquire() -> io::Result<Self> {
        if INPUT.swap(true, Ordering::AcqRel) {
            return Err(io::Error::other("Terminal input already claimed"));
        }
        let result = Self::open();
        if result.is_err() {
            INPUT.store(false, Ordering::Release);
        }
        result
    }
    #[cfg(unix)]
    fn open() -> io::Result<Self> {
        use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
        let original = tcgetattr(io::stdin())?;
        let mut mode = original.clone();
        mode.local_modes
            .remove(LocalModes::ICANON | LocalModes::ECHO);
        tcsetattr(io::stdin(), OptionalActions::Now, &mode)?;
        Ok(Self { original })
    }
    #[cfg(not(unix))]
    fn open() -> io::Result<Self> {
        Ok(Self {})
    }
}
impl Drop for Keyboard {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use rustix::termios::{OptionalActions, tcsetattr};
            let _ = tcsetattr(io::stdin(), OptionalActions::Now, &self.original);
        }
        INPUT.store(false, Ordering::Release);
    }
}
#[derive(Clone)]
pub struct ExperimentFrame {
    state: Arc<Mutex<ExperimentView>>,
    keys: bool,
    started: Instant,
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
        let height = region.view_height(s, height);
        if finished {
            let limit = if region.is_active() && state.expanded() {
                height.max(1)
            } else {
                usize::MAX
            };
            return Ok(region.finish(state.render(s, limit, false)));
        }
        let secs = self.started.elapsed().as_secs();
        let mut header = state.title.clone();
        let timer = format!("{:02}:{:02}", secs / 60, secs % 60);
        if super::cells(&header) + timer.len() + 8 < s.width {
            header += &format!("   {timer}");
        }
        let body = state.render_with_title(s, height.saturating_sub(1).max(1), self.keys, &header);
        Ok(region.resize(s.width, height, body, 0))
    }
    fn input(&self) -> io::Result<bool> {
        if !self.keys || !event::poll(Duration::ZERO)? {
            return Ok(false);
        }
        if let Event::Key(key) = event::read()?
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
    _keyboard: Option<Keyboard>,
}
impl ExperimentSession {
    pub fn start(
        view: ExperimentView,
        terminal: bool,
        interactive: bool,
        mut redraw: impl FnMut(&ExperimentFrame) -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let keyboard = if terminal && interactive && io::stdin().is_terminal() {
            Some(Keyboard::acquire()?)
        } else {
            None
        };
        let frame = ExperimentFrame {
            state: Arc::new(Mutex::new(view)),
            keys: keyboard.is_some(),
            started: Instant::now(),
        };
        let worker = if terminal {
            let snapshot = frame.clone();
            let mut size = crossterm::terminal::size().ok();
            let mut last = 0;
            Some(super::super::progress::RefreshLoop::start(
                "silantui-experiment",
                move || {
                    let now = snapshot.started.elapsed().as_secs();
                    let current = crossterm::terminal::size().ok();
                    if snapshot.input().unwrap_or(false) || current != size || now != last {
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
