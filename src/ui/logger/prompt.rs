//! Synchronous questions. The caller owns sequencing and the policy for a declined answer.
mod render;
use super::{LiveRegion, ModernLogger, ansi_terminal, keyboard::Keyboard};
use crate::InputField;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::{
    collections::HashSet,
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Confirm(bool),
    Text(String),
    Selected(usize),
    Multiple(Vec<usize>),
}

enum Field {
    Confirm(bool),
    Text(InputField),
    Choices {
        labels: Vec<String>,
        focus: usize,
        multi: Option<Checks>,
    },
}

struct Checks {
    marked: Vec<bool>,
    min: usize,
    max: usize,
}

pub struct Question {
    title: String,
    hint: String,
    field: Field,
    default: Option<Answer>,
    notice: String,
    phase: Option<usize>,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn literal(value: &str) -> String {
    crate::clean(value).replace('\n', " ")
}
fn labels_valid(labels: &[String]) -> bool {
    let mut seen = HashSet::new();
    !labels.is_empty()
        && labels
            .iter()
            .all(|v| !v.trim().is_empty() && literal(v) == *v && seen.insert(v))
}

impl Question {
    fn new(title: &str, field: Field, default: Option<Answer>) -> io::Result<Self> {
        let title = literal(title);
        if title.trim().is_empty() {
            return Err(invalid("Question cannot be empty"));
        }
        Ok(Self {
            title,
            hint: String::new(),
            field,
            default,
            notice: String::new(),
            phase: None,
        })
    }
    pub fn with_hint(mut self, hint: &str) -> Self {
        self.hint = literal(hint);
        self
    }
    pub fn confirm(title: &str, default: Option<bool>) -> io::Result<Self> {
        Self::new(
            title,
            Field::Confirm(default.unwrap_or(false)),
            default.map(Answer::Confirm),
        )
    }
    pub fn text(title: &str, default: Option<String>) -> io::Result<Self> {
        if default.as_ref().is_some_and(|s| literal(s) != *s) {
            return Err(invalid("Expected a single-line default"));
        }
        Self::new(
            title,
            Field::Text(InputField::default()),
            default.map(Answer::Text),
        )
    }
    pub fn select(title: &str, labels: Vec<String>, default: Option<usize>) -> io::Result<Self> {
        if !labels_valid(&labels) || default.is_some_and(|n| n >= labels.len()) {
            return Err(invalid(
                "Expected unique nonempty choices and a valid default",
            ));
        }
        Self::new(
            title,
            Field::Choices {
                labels,
                focus: default.unwrap_or(0),
                multi: None,
            },
            default.map(Answer::Selected),
        )
    }
    pub fn multiselect(
        title: &str,
        labels: Vec<String>,
        mut default: Option<Vec<usize>>,
        min: usize,
        max: Option<usize>,
    ) -> io::Result<Self> {
        let max = max.unwrap_or(labels.len());
        if !labels_valid(&labels) || max > labels.len() || min > max {
            return Err(invalid(
                "Expected unique nonempty choices and valid selection limits",
            ));
        }
        let mut marked = vec![false; labels.len()];
        if let Some(picks) = &mut default {
            if !(min..=max).contains(&picks.len()) {
                return Err(invalid("Default outside selection limits"));
            }
            picks.sort_unstable();
            for &i in picks.iter() {
                if i >= labels.len() || marked[i] {
                    return Err(invalid("Invalid or duplicate default choice"));
                }
                marked[i] = true;
            }
        }
        Self::new(
            title,
            Field::Choices {
                labels,
                focus: 0,
                multi: Some(Checks { marked, min, max }),
            },
            default.map(Answer::Multiple),
        )
    }
    fn edit(&mut self, event: Event) -> io::Result<Option<Answer>> {
        if let Event::Paste(s) = event {
            if let Field::Text(input) = &mut self.field {
                input.insert(&literal(&s));
                self.notice.clear();
            }
            return Ok(None);
        }
        let Event::Key(key) = event else {
            return Ok(None);
        };
        if key.kind == KeyEventKind::Release {
            return Ok(None);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        use KeyCode::*;
        if key.code == Esc || (ctrl && matches!(key.code, Char('c' | 'd'))) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Question cancelled",
            ));
        }
        self.notice.clear();
        match &mut self.field {
            Field::Confirm(yes) => match key.code {
                Char('y' | 'Y') => return Ok(Some(Answer::Confirm(true))),
                Char('n' | 'N') => return Ok(Some(Answer::Confirm(false))),
                Left | Right | Up | Down | Tab | BackTab | Char(' ') => *yes = !*yes,
                Enter => return Ok(Some(Answer::Confirm(*yes))),
                _ => {}
            },
            Field::Text(input) => {
                if key.code == Enter {
                    if !input.text().trim().is_empty() {
                        return Ok(Some(Answer::Text(input.text().to_owned())));
                    }
                    if self.default.is_some() {
                        return Ok(self.default.clone());
                    }
                    self.notice = "Type an answer to continue".into();
                } else {
                    input.edit(key);
                }
            }
            Field::Choices {
                labels,
                focus,
                multi,
            } => {
                let len = labels.len();
                match key.code {
                    Up | BackTab => *focus = (*focus + len - 1) % len,
                    Down | Tab => *focus = (*focus + 1) % len,
                    Home => *focus = 0,
                    End => *focus = len - 1,
                    PageUp => *focus = focus.saturating_sub(6),
                    PageDown => *focus = (*focus + 6).min(len - 1),
                    Char(' ') if let Some(checks) = multi => {
                        if !checks.marked[*focus] && checks.count() >= checks.max {
                            self.notice = format!("Select at most {}", checks.max);
                        } else {
                            checks.marked[*focus] = !checks.marked[*focus];
                        }
                    }
                    Enter => {
                        let Some(checks) = multi else {
                            return Ok(Some(Answer::Selected(*focus)));
                        };
                        if checks.count() >= checks.min {
                            return Ok(Some(Answer::Multiple(
                                checks
                                    .marked
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(i, v)| v.then_some(i))
                                    .collect(),
                            )));
                        }
                        self.notice = format!("Select at least {}", checks.min);
                    }
                    _ => {}
                }
            }
        }
        Ok(None)
    }

    /// Poll in short intervals so language hosts can process pending signals.
    pub fn poll() -> io::Result<Option<Event>> {
        if event::poll(Duration::from_millis(100))? {
            event::read().map(Some)
        } else {
            Ok(None)
        }
    }

    /// The host takes its output lock only during a frame, never across input.
    pub fn run<E: From<io::Error>>(
        mut self,
        terminal: bool,
        mut display: impl FnMut(PromptFrame<'_>) -> Result<(), E>,
        mut wait: impl FnMut() -> Result<Option<Event>, E>,
    ) -> Result<Answer, E> {
        if !terminal || !io::stdin().is_terminal() || !ansi_terminal() {
            return self.default.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Question requires a terminal or an explicit default",
                )
                .into()
            });
        }
        let _lease = Keyboard::Question.acquire()?;
        let result: Result<Answer, E> = (|| {
            let started = Instant::now();
            self.phase = super::layout::motion_phase(started.elapsed());
            let mut size = crossterm::terminal::size().ok();
            display(PromptFrame::Show(&self))?;
            loop {
                let event = wait()?;
                let current = crossterm::terminal::size().ok();
                let last = self.phase;
                self.phase = super::layout::motion_phase(started.elapsed());
                if event.is_none() && current == size {
                    if self.phase != last {
                        display(PromptFrame::Tick(&self))?;
                    }
                    continue;
                }
                size = current;
                if let Some(event) = event
                    && let Some(answer) = self.edit(event)?
                {
                    return Ok(answer);
                }
                display(PromptFrame::Show(&self))?;
            }
        })();
        let close = display(PromptFrame::Close(&self, result.as_ref().ok()));
        let answer = result?;
        close?;
        Ok(answer)
    }
}
impl Checks {
    fn count(&self) -> usize {
        self.marked.iter().filter(|v| **v).count()
    }
}

pub enum PromptFrame<'a> {
    Show(&'a Question),
    Tick(&'a Question),
    Close(&'a Question, Option<&'a Answer>),
}

impl<W: Write + IsTerminal> ModernLogger<W> {
    pub fn prompt(&mut self, question: Question) -> io::Result<Answer> {
        let mut region = LiveRegion::default();
        question.run(
            self.output.is_terminal(),
            |frame| {
                let height = crossterm::terminal::size().map_or(24, |s| usize::from(s.1));
                let text = frame.draw(&mut region, self.surface(), height);
                self.output.write_all(text.as_bytes())?;
                self.output.flush()
            },
            Question::poll,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Surface, cells, plain};
    use crossterm::event::KeyEvent;

    fn key(key: KeyCode) -> Event {
        Event::Key(KeyEvent::new(key, KeyModifiers::NONE))
    }

    #[test]
    fn prompt_preserves_unicode_and_never_exceeds_live_region() {
        let labels: Vec<String> = (1..=10).map(|n| format!("测试 {n} 🧑‍🔬")).collect();
        let mut fields = [
            Question::confirm("Apply?", None).unwrap(),
            Question::text("Name", None).unwrap(),
            Question::select("Select a long option from this list", labels.clone(), None).unwrap(),
            Question::multiselect("选择任务", labels, None, 0, None).unwrap(),
        ];
        fields[1].edit(Event::Paste("café\n数据🧑‍🔬".into())).unwrap();
        fields[1].edit(key(KeyCode::Left)).unwrap();
        fields[2].edit(key(KeyCode::End)).unwrap();
        fields[3].edit(key(KeyCode::Up)).unwrap();
        fields[3].edit(key(KeyCode::Char(' '))).unwrap();
        for width in [1, 5, 12, 24, 25, 26, 31, 33, 72, 120, 204] {
            for height in [1, 2, 4, 6, 7, 8, 9, 12, 22] {
                for color in [false, true] {
                    for q in &fields {
                        let text = PromptFrame::Show(q).draw(
                            &mut LiveRegion::default(),
                            Surface { width, color },
                            height,
                        );
                        assert!(text.lines().count() <= height, "{width} x {height}: {text}");
                        for line in text.lines() {
                            assert!(cells(line) <= width, "{width} x {height}: {line:?}");
                            if width >= 25 && height >= 6 {
                                let inner =
                                    crate::LogLayout::new(Surface { width, color }).inner.width;
                                let margin = (width - inner) / 2;
                                assert_eq!(cells(line), width - margin, "{line:?}");
                                let visible = plain(line);
                                assert_eq!(visible.len() - visible.trim_start().len(), margin);
                            }
                        }
                        if width >= 40 && height >= 8 && matches!(q.field, Field::Choices { .. }) {
                            assert!(plain(&text).contains("测试 10"));
                        }
                    }
                }
            }
        }
        assert_eq!(
            fields[1].edit(key(KeyCode::Enter)).unwrap(),
            Some(Answer::Text("café 数据🧑‍🔬".into()))
        );
        assert_eq!(
            fields[3].edit(key(KeyCode::Enter)).unwrap(),
            Some(Answer::Multiple(vec![9]))
        );
    }

    #[test]
    fn question_defers_live_redraw_and_restores_latest_state() {
        let mut region = LiveRegion::default();
        let s = Surface {
            width: 80,
            color: true,
        };
        region.resize(80, 24, "Round 1".into(), 0);
        let q = Question::confirm("Continue?", None).unwrap();
        let show = PromptFrame::Show(&q).draw(&mut region, s, 24);
        assert!(show.contains("Continue?"));
        assert!(region.resize(80, 24, "Round 2".into(), 0).is_empty());
        let record = region.insert("Worker finished\n");
        assert!(record.contains("Worker finished") && record.contains("Continue?"));
        let end = PromptFrame::Close(&q, None).draw(&mut region, s, 24);
        assert!(end.contains("Round 2") && end.contains("Cancelled"));
        assert!(!end.contains("Round 1"));
    }
}
