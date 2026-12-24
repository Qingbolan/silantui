use super::*;
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEventKind,
};
use ratatui::{
    prelude::*,
    widgets::{Clear, Paragraph, Wrap},
};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

pub(super) fn run(w: Workspace, commands: Commands, opt: Options) -> Result<()> {
    let mut terminal = LiveDisplay::start(opt.locked)?;
    let mut live = Live {
        w,
        commands,
        opt,
        editor: InputField::default(),
        selected: 0,
        notice: None,
        document: None,
        stream: None,
        history: vec![],
        recall: None,
    };
    let start = Instant::now();
    loop {
        live.drain();
        terminal.draw(|f| live.draw(f, start.elapsed().as_millis() as u64 / 32))?;
        // Input and resize events wake an idle terminal without a periodic draw.
        if live.stream.is_some() && !event::poll(Duration::from_millis(32))? {
            continue;
        }
        if live.event(event::read()?)? {
            break;
        }
    }
    Ok(())
}
struct Live {
    w: Workspace,
    commands: Commands,
    opt: Options,
    editor: InputField,
    selected: usize,
    notice: Option<(String, bool)>,
    document: Option<(String, u16)>,
    stream: Option<Receiver<StreamEvent>>,
    history: Vec<String>,
    recall: Option<usize>,
}
fn suggestions<'a>(commands: &'a Commands, text: &str) -> Vec<&'a CommandInfo> {
    let Some(query) = text.strip_prefix('/') else {
        return vec![];
    };
    if query.contains(char::is_whitespace) {
        return vec![];
    }
    commands
        .list_commands()
        .filter(|cmd| cmd.name.starts_with(query) || cmd.aliases.iter().any(|a| a == query))
        .collect()
}
impl Live {
    fn draw(&mut self, f: &mut Frame, tick: u64) {
        let w = &mut self.w;
        let t = w.theme.palette();
        let choices = suggestions(&self.commands, self.editor.text())
            .iter()
            .map(|c| {
                let desc = w
                    .translator
                    .translations
                    .get(w.translator.language())
                    .and_then(|catalog| catalog.get(&format!("palette.{}", c.name)))
                    .unwrap_or(&c.description);
                (c.name.as_str(), desc.as_str())
            })
            .collect();
        let model = if w.demo {
            w.translator.get("chat.local")
        } else {
            &w.client.model
        };
        let hint = if self.opt.input_mode == InputMode::Prompt {
            w.translator.get("chat.keys_short")
        } else {
            w.translator.get("chat.keys")
        };
        let view = ChatView {
            theme: t,
            translator: &w.translator,
            model,
            label: &self.opt.input_label,
            tips: self.opt.input_tips.as_deref().unwrap_or(hint),
            subtitle: w
                .translator
                .get(if w.demo { "chat.demo" } else { "chat.intro" }),
            input: &self.editor,
            input_rows: self.opt.input_reserve_lines,
            footer_offset: self.opt.footer_offset,
            notice: self.notice.as_ref().map(|(s, e)| (s.as_str(), *e)),
            choices,
            selected: self.selected,
            tick,
        };
        view.render(f, &mut w.chat);
        if let Some((doc, scroll)) = &mut self.document {
            let area = f.area();
            let ui = UIBuilder { theme: t };
            let p = Paragraph::new(doc.as_str())
                .wrap(Wrap { trim: false })
                .fg(t.text)
                .block(ui.block("SilanTUI").title_bottom(" ↑↓ scroll   Esc close "));
            *scroll = (*scroll).min(
                p.line_count(area.width)
                    .saturating_sub(area.height as usize) as u16,
            );
            f.render_widget(Clear, area);
            f.render_widget(p.scroll((*scroll, 0)), area);
        }
    }
    fn cancel(&mut self) {
        self.stream = None;
        if let Some(prompt) = self.w.cancel() {
            self.editor.set(&prompt)
        }
    }
    fn drain(&mut self) {
        for _ in 0..128 {
            let Some(rx) = &self.stream else { break };
            let event = match rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(_) => StreamEvent::End(Err(anyhow::anyhow!("Connection closed"))),
            };
            match self.w.receive(event) {
                Ok(false) => (),
                Ok(true) => self.stream = None,
                Err(e) => {
                    self.cancel();
                    self.notice = Some((e.to_string(), true))
                }
            }
        }
    }
    fn event(&mut self, event: Event) -> Result<bool> {
        let key = match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => k,
            Event::Mouse(m) => {
                match m.kind {
                    MouseEventKind::ScrollUp => self.w.chat.scroll += 3,
                    MouseEventKind::ScrollDown => {
                        self.w.chat.scroll = self.w.chat.scroll.saturating_sub(3)
                    }
                    _ => (),
                }
                return Ok(false);
            }
            Event::Paste(s)
                if self.document.is_none() && matches!(self.w.chat.state, ChatState::Ready) =>
            {
                self.editor
                    .insert(&if self.opt.input_mode == InputMode::Prompt {
                        s.replace(['\r', '\n'], " ")
                    } else {
                        s
                    });
                self.selected = 0;
                return Ok(false);
            }
            _ => return Ok(false),
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        use KeyCode::*;
        if ctrl && key.code == Char('c') {
            if self.stream.is_some() {
                self.cancel();
                return Ok(false);
            }
            return Ok(true);
        }
        if let Some((_, offset)) = &mut self.document {
            match key.code {
                Up | PageUp => *offset = offset.saturating_sub(1),
                Down | PageDown => *offset = offset.saturating_add(1),
                _ => self.document = None,
            }
            return Ok(false);
        }
        if matches!(self.w.chat.state, ChatState::Confirm(_)) {
            return Ok(self.w.confirm(matches!(key.code, Char('y' | 'Y'))));
        }
        match key.code {
            PageUp => self.w.chat.scroll += 6,
            PageDown => self.w.chat.scroll = self.w.chat.scroll.saturating_sub(6),
            End if self.editor.text().is_empty() => self.w.chat.scroll = 0,
            Esc if self.stream.is_some() => self.cancel(),
            _ if self.stream.is_some() => (),
            Char('d') if ctrl && self.editor.text().is_empty() => return Ok(true),
            Esc => {
                self.editor.clear();
                self.notice = None;
                self.recall = None;
                self.selected = 0
            }
            _ => return self.edit(key),
        }
        Ok(false)
    }
    fn edit(&mut self, key: KeyEvent) -> Result<bool> {
        use KeyCode::*;
        self.notice = None;
        let matches = suggestions(&self.commands, self.editor.text());
        let n = matches.len();
        match key.code {
            Up | Down if n > 0 => {
                self.selected = (self.selected + if key.code == Up { n - 1 } else { 1 }) % n;
                return Ok(false);
            }
            Tab if n > 0 => self
                .editor
                .set(&format!("/{} ", matches[self.selected].name)),
            Up | Down if self.recall.is_some() || self.editor.text().is_empty() => {
                let end = self.history.len();
                let pos = self.recall.unwrap_or(end);
                let i = if key.code == Up {
                    pos.saturating_sub(1)
                } else {
                    (pos + 1).min(end)
                };
                self.editor
                    .set(self.history.get(i).map_or("", String::as_str));
                self.recall = (i < end).then_some(i);
                self.selected = 0;
                return Ok(false);
            }
            Char('j')
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && self.opt.input_mode == InputMode::Multiline =>
            {
                self.editor.insert("\n")
            }
            Enter if !key.modifiers.is_empty() && self.opt.input_mode == InputMode::Multiline => {
                self.editor.insert("\n")
            }
            Enter => {
                let mut line = self.editor.text().trim().to_owned();
                if let Some(cmd) = matches.get(self.selected)
                    && (self.selected != 0
                        || self.commands.get(line.trim_start_matches('/')).is_none())
                    && !self
                        .w
                        .aliases
                        .list_aliases()
                        .contains_key(line.trim_start_matches('/'))
                {
                    line = format!("/{}", cmd.name);
                    if cmd.requires_args {
                        self.editor.set(&format!("{line} "));
                        self.selected = 0;
                        return Ok(false);
                    }
                }
                if !line.is_empty() {
                    match self.w.dispatch(&self.commands, &line) {
                        Ok(action) => {
                            self.history.push(line);
                            self.editor.clear();
                            self.w.chat.scroll = 0;
                            match action {
                                Action::Quit => return Ok(true),
                                Action::ConfirmExit => {
                                    self.w.chat.state = ChatState::Confirm(Confirmation::Exit)
                                }
                                Action::ConfirmClear => {
                                    self.w.chat.state = ChatState::Confirm(Confirmation::Clear)
                                }
                                Action::Send => self.stream = Some(self.w.start_stream()),
                                Action::Notice(s) => self.notice = Some((s, false)),
                                Action::Document(s) | Action::Help(s) => {
                                    self.document = Some((ui::clean(&s), 0))
                                }
                            }
                        }
                        Err(e) => self.notice = Some((e.to_string(), true)),
                    }
                }
            }
            _ => self.editor.edit(key),
        }
        self.selected = 0;
        self.recall = None;
        Ok(false)
    }
}
