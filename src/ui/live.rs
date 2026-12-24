//! Shared terminal lifetime for applications, menus and full-screen examples.
use super::MenuBuilder;
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEventKind, KeyModifiers,
    },
    execute,
};
use ratatui::{DefaultTerminal, Frame, widgets::ListState};
use std::io;

/// Owns the alternate screen. Dropping the display restores the shell on early returns.
pub struct LiveDisplay {
    terminal: DefaultTerminal,
    capture_mouse: bool,
}
impl LiveDisplay {
    pub fn start(capture_mouse: bool) -> io::Result<Self> {
        let display = Self {
            terminal: ratatui::try_init()?,
            capture_mouse,
        };
        execute!(io::stdout(), EnableBracketedPaste)?;
        if capture_mouse {
            execute!(io::stdout(), EnableMouseCapture)?
        }
        Ok(display)
    }
    pub fn draw(&mut self, draw: impl FnOnce(&mut Frame)) -> io::Result<()> {
        self.terminal.draw(draw)?;
        Ok(())
    }
}
impl Drop for LiveDisplay {
    fn drop(&mut self) {
        if self.capture_mouse {
            let _ = execute!(io::stdout(), DisableMouseCapture);
        }
        let _ = execute!(io::stdout(), DisableBracketedPaste);
        ratatui::restore();
    }
}
impl<'a> MenuBuilder<'a> {
    /// Choose a value using the arrow keys, or cancel with Esc.
    pub fn prompt(self) -> io::Result<Option<&'a str>> {
        let keys: Vec<_> = self.items.iter().map(|item| item.0).collect();
        if keys.is_empty() {
            return Ok(None);
        }
        let list = self.build();
        let mut state = ListState::default().with_selected(Some(0));
        let mut screen = LiveDisplay::start(false)?;
        loop {
            screen.draw(|frame| frame.render_stateful_widget(&list, frame.area(), &mut state))?;
            if let Event::Key(key) = event::read()?
                && key.kind != KeyEventKind::Release
            {
                match key.code {
                    KeyCode::Up => state.select_previous(),
                    KeyCode::Down => state.select_next(),
                    KeyCode::Enter => {
                        return Ok(state.selected().and_then(|i| keys.get(i).copied()));
                    }
                    KeyCode::Esc | KeyCode::Char('q') => return Ok(None),
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        return Ok(None);
                    }
                    _ => (),
                }
            }
        }
    }
}
