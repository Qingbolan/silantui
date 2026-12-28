//! Foreground questions borrow stdin from the experiment's shortcut listener.
//! Both transitions and reads are serialized, never the worker's redraw callback.
use crossterm::event::{self, Event};
use std::{io, sync::Mutex, time::Duration};

#[derive(Default)]
struct Focus {
    shortcuts: bool,
    question: bool,
    #[cfg(unix)]
    original: Option<rustix::termios::Termios>,
    #[cfg(windows)]
    raw: bool,
}

static FOCUS: Mutex<Focus> = Mutex::new(Focus {
    shortcuts: false,
    question: false,
    #[cfg(unix)]
    original: None,
    #[cfg(windows)]
    raw: false,
});

#[derive(Clone, Copy)]
pub(super) enum Keyboard {
    Shortcuts,
    Question,
}

impl Focus {
    fn set(&mut self, owner: Keyboard, active: bool) -> io::Result<()> {
        let (shortcuts, question) = match owner {
            Keyboard::Shortcuts => (active, self.question),
            Keyboard::Question => (self.shortcuts, active),
        };
        #[cfg(unix)]
        {
            use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
            let original = match &self.original {
                Some(mode) => mode.clone(),
                None => tcgetattr(io::stdin())?,
            };
            let mut mode = original.clone();
            if shortcuts || question {
                mode.local_modes
                    .remove(LocalModes::ICANON | LocalModes::ECHO);
            }
            // Read Ctrl+C as a key so that cancellation can restore the console.
            if question {
                mode.local_modes.remove(LocalModes::ISIG);
            }
            tcsetattr(io::stdin(), OptionalActions::Now, &mode)?;
            self.original = (shortcuts || question).then_some(original);
        }
        #[cfg(windows)]
        if question != self.question {
            use crossterm::terminal::{disable_raw_mode, enable_raw_mode, is_raw_mode_enabled};
            if question {
                self.raw = is_raw_mode_enabled()?;
                if !self.raw {
                    enable_raw_mode()?;
                }
            } else if !self.raw {
                disable_raw_mode()?;
            }
        }
        self.shortcuts = shortcuts;
        self.question = question;
        Ok(())
    }
}

pub(super) struct Lease(Keyboard);
impl Keyboard {
    pub(super) fn acquire(self) -> io::Result<Lease> {
        let mut focus = FOCUS.lock().unwrap();
        if focus.question || (matches!(self, Self::Shortcuts) && focus.shortcuts) {
            return Err(io::Error::other("Terminal input already claimed"));
        }
        focus.set(self, true)?;
        Ok(Lease(self))
    }

    pub(super) fn shortcut() -> io::Result<Option<Event>> {
        let focus = FOCUS.lock().unwrap();
        if focus.question || !focus.shortcuts || !event::poll(Duration::ZERO)? {
            return Ok(None);
        }
        event::read().map(Some)
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = FOCUS.lock().unwrap().set(self.0, false);
    }
}
