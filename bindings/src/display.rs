use crate::{Catalog, err, runtime};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use pyo3::prelude::*;
use silantui::{
    ratatui::{backend::TestBackend, prelude::*},
    *,
};
use unicode_width::UnicodeWidthStr;

#[pyclass]
#[derive(Default)]
struct Editor(InputField);
#[pymethods]
impl Editor {
    #[new]
    fn new() -> Self {
        Self::default()
    }
    fn insert(&mut self, text: &str) {
        self.0.insert(text)
    }
    fn clear(&mut self) {
        self.0.clear()
    }
    #[getter]
    fn text(&self) -> &str {
        self.0.text()
    }
    #[getter]
    fn cursor(&self) -> usize {
        self.0.text()[..self.0.cursor()].chars().count()
    }
    fn edit(&mut self, action: &str) -> PyResult<()> {
        let key = match action {
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "backspace" => KeyCode::Backspace,
            "delete" => KeyCode::Delete,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            _ => return Err(err("Unknown editing action")),
        };
        self.0.edit(KeyEvent::new(key, KeyModifiers::NONE));
        Ok(())
    }
}

#[pyfunction]
fn read_key(py: Python<'_>) -> PyResult<(String, String)> {
    py.detach(|| {
        struct Raw;
        impl Drop for Raw {
            fn drop(&mut self) {
                let _ = crossterm::terminal::disable_raw_mode();
            }
        }
        crossterm::terminal::enable_raw_mode().map_err(runtime)?;
        let _guard = Raw;
        loop {
            let key = match event::read().map_err(runtime)? {
                Event::Key(k) if k.kind != KeyEventKind::Release => k,
                Event::Paste(s) => return Ok(("text".into(), s)),
                _ => continue,
            };
            use KeyCode::*;
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            let name = match key.code {
                Char('c') if ctrl => "interrupt",
                Char('d') if ctrl => "eof",
                Char('a') if ctrl => "home",
                Char('e') if ctrl => "end",
                Char(c) => return Ok(("text".into(), c.into())),
                Esc => "esc",
                Enter => "enter",
                Up => "up",
                Down => "down",
                Left => "left",
                Right => "right",
                Home => "home",
                End => "end",
                Backspace => "backspace",
                Delete => "delete",
                _ => continue,
            };
            return Ok((name.into(), String::new()));
        }
    })
}

fn color(c: Color) -> Option<String> {
    match c {
        Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        Color::Reset => None,
        Color::Indexed(i) => Some(format!("color({i})")),
        _ => Some(c.to_string().to_lowercase().replace("light", "bright_")),
    }
}
type Run = (String, Option<String>, Option<String>, bool);
#[pyclass]
#[derive(Default)]
struct Display(ChatDisplay);
#[pymethods]
impl Display {
    #[new]
    fn new() -> Self {
        Self::default()
    }
    fn user(&mut self, text: &str) {
        self.0.add_user_message(text)
    }
    fn start(&mut self) {
        self.0.start_assistant_message()
    }
    fn append(&mut self, text: &str) {
        self.0.append_streaming(text)
    }
    fn end(&mut self) {
        self.0.finish_assistant_message()
    }
    fn clear(&mut self) {
        self.0.clear_messages()
    }
    #[getter]
    fn partial(&self) -> &str {
        match &self.0.state {
            ChatState::Streaming(s) => s,
            _ => "",
        }
    }
    #[getter]
    fn messages(&self) -> Vec<(&str, &str)> {
        self.0
            .session
            .messages
            .iter()
            .map(|m| (m.role.as_str(), m.content.as_str()))
            .collect()
    }
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        width: u16,
        height: u16,
        catalog: &Catalog,
        model: &str,
        label: &str,
        tips: &str,
        input: &Editor,
        rows: u16,
        offset: u16,
        notice: Option<(String, bool)>,
        editing: bool,
    ) -> PyResult<crate::terminal::Text> {
        if width == 0 || height == 0 {
            return Ok(crate::terminal::Text::default());
        }
        if width as usize * height as usize > 500_000 {
            return Err(err("Terminal dimensions too large"));
        }
        let translator = &catalog.0;
        let view = ChatView {
            theme: UITheme::default(),
            translator,
            model,
            label,
            tips,
            subtitle: translator.get("chat.intro"),
            input: &input.0,
            input_rows: rows,
            footer_offset: offset,
            notice: notice.as_ref().map(|(s, b)| (s.as_str(), *b)),
            choices: vec![],
            selected: 0,
            tick: 0,
        };
        let mut term = Terminal::new(TestBackend::new(width, height)).map_err(runtime)?;
        term.draw(|f| view.render(f, &mut self.0))
            .map_err(runtime)?;
        let pos = term.get_cursor_position().map_err(runtime)?;
        let mut result = vec![];
        for (y, row) in term
            .backend()
            .buffer()
            .content
            .chunks(width as usize)
            .enumerate()
        {
            let mut runs: Vec<Run> = vec![];
            let mut prev = None;
            let mut skip = 0;
            for (x, cell) in row.iter().enumerate() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                skip = cell.symbol().width().saturating_sub(1);
                let mut style = (cell.fg, cell.bg, cell.modifier.contains(Modifier::BOLD));
                if editing && (x, y) == (pos.x as usize, pos.y as usize) {
                    style = (view.theme.background, view.theme.primary, true);
                }
                if prev == Some(style) {
                    runs.last_mut().unwrap().0.push_str(cell.symbol())
                } else {
                    runs.push((
                        cell.symbol().into(),
                        color(style.0),
                        color(style.1),
                        style.2,
                    ));
                    prev = Some(style)
                }
            }
            let surface = Surface {
                width: width as usize,
                color: true,
            };
            result.push(
                runs.into_iter()
                    .map(|(text, fg, bg, bold)| {
                        let mut style = fg.unwrap_or_else(|| "default".into());
                        if let Some(bg) = bg {
                            style += &format!(" on {bg}")
                        }
                        if bold {
                            style += " bold"
                        }
                        surface.paint(&text, &style)
                    })
                    .collect::<String>(),
            )
        }
        Ok(crate::terminal::Text(result.join("\n")))
    }
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(theme_colors, m)?)?;
    m.add_class::<Editor>()?;
    m.add_class::<Display>()?;
    m.add_function(wrap_pyfunction!(read_key, m)?)?;
    Ok(())
}

#[pyfunction]
fn theme_colors(name: &str) -> PyResult<std::collections::BTreeMap<&'static str, String>> {
    use clap::ValueEnum;
    let t = Theme::from_str(name, true).map_err(err)?.palette();
    Ok([
        ("primary", t.primary),
        ("secondary", t.secondary),
        ("success", t.success),
        ("warning", t.warning),
        ("error", t.error),
        ("dim", t.muted),
        ("info", t.primary),
    ]
    .into_iter()
    .map(|(k, v)| (k, color(v).unwrap()))
    .collect())
}
