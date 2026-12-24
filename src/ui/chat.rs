use super::{InputField, UITheme, clean, landscape};
use crate::{ChatSession, Translator};
use ratatui::{
    prelude::*,
    widgets::{Block, Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Debug)]
pub enum Confirmation {
    Clear,
    Exit,
}
#[derive(Clone, Debug, Default)]
pub enum ChatState {
    #[default]
    Ready,
    Streaming(String),
    Confirm(Confirmation),
}

#[derive(Default, Clone, Debug)]
pub struct ChatDisplay {
    pub session: ChatSession,
    pub state: ChatState,
    pub scroll: usize,
}

impl ChatDisplay {
    pub fn add_user_message(&mut self, text: &str) {
        self.session.add_message("user", text);
        self.scroll = 0
    }
    pub fn start_assistant_message(&mut self) {
        self.state = ChatState::Streaming(String::new())
    }
    pub fn append_streaming(&mut self, chunk: &str) {
        if let ChatState::Streaming(content) = &mut self.state {
            content.push_str(chunk)
        }
    }
    pub fn finish_assistant_message(&mut self) {
        if let ChatState::Streaming(content) = std::mem::take(&mut self.state)
            && !content.is_empty()
        {
            self.session.add_message("assistant", content);
        }
    }
    pub fn clear_messages(&mut self) {
        *self = Self::default()
    }
}
pub struct ChatView<'a> {
    pub theme: UITheme,
    pub translator: &'a Translator,
    pub model: &'a str,
    pub label: &'a str,
    pub tips: &'a str,
    pub subtitle: &'a str,
    pub input: &'a InputField,
    pub input_rows: u16,
    pub footer_offset: u16,
    pub notice: Option<(&'a str, bool)>,
    pub choices: Vec<(&'a str, &'a str)>,
    pub selected: usize,
    pub tick: u64,
}
impl<'a> ChatView<'a> {
    pub fn new(translator: &'a Translator, input: &'a InputField) -> Self {
        Self {
            theme: UITheme::default(),
            translator,
            model: "",
            label: "chat",
            tips: translator.get("chat.keys"),
            subtitle: translator.get("chat.intro"),
            input,
            input_rows: 1,
            footer_offset: 1,
            notice: None,
            choices: vec![],
            selected: 0,
            tick: 0,
        }
    }
    pub fn render(&self, f: &mut Frame, chat: &mut ChatDisplay) {
        let area = f.area();
        let t = self.theme;
        f.render_widget(Block::default().bg(t.background).fg(t.text), area);
        if area.width < 15 || area.height < 6 {
            f.render_widget(Paragraph::new("Silan · resize").fg(t.primary), area);
            return;
        }
        let width = (area.width - 2).min(122);
        let x = area.x + (area.width - width) / 2;
        let header = Rect::new(x, area.y, width, 1);
        let brand = Line::from(vec![
            "Silan".fg(t.text).bold(),
            "TUI".fg(t.primary).bold(),
            "  /  ".fg(t.line),
            self.label.fg(t.muted),
        ]);
        f.render_widget(brand, header);
        let status = if matches!(chat.state, ChatState::Streaming(_)) {
            ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][(self.tick / 3 % 10) as usize]
        } else {
            "●"
        };
        let info = Line::from(vec![
            status.fg(t.primary),
            "  ".into(),
            self.model.fg(t.muted),
        ])
        .right_aligned();
        if info.width() + self.label.width() + 14 < width as usize {
            f.render_widget(info, header)
        }
        let lines = self.input.lines(width - 4);
        let rows = (lines.rows.len().min(8) as u16)
            .max(self.input_rows)
            .clamp(1, (area.height / 3).max(1));
        let footer_h = self.footer_offset.clamp(1, (area.height / 5).max(1));
        let composer = Rect::new(x, area.bottom() - footer_h - rows, width, rows);
        let top = header.bottom() + u16::from(area.height >= 16);
        if top > header.bottom() {
            f.render_widget(
                "─".repeat(width as usize).fg(t.line),
                Rect::new(x, header.bottom(), width, 1),
            );
        }
        let mut body = Rect::new(x, top, width, composer.y.saturating_sub(top));
        let notice = match &chat.state {
            ChatState::Confirm(Confirmation::Exit) => {
                Some((self.translator.get("chat.exit"), false))
            }
            ChatState::Confirm(Confirmation::Clear) => {
                Some((self.translator.get("chat.clear"), false))
            }
            _ => self.notice,
        };
        if let Some((msg, error)) = notice
            && body.height > 0
        {
            body.height -= 1;
            f.render_widget(
                Paragraph::new(clean(msg)).fg(if error { t.error } else { t.primary }),
                Rect::new(x, body.bottom(), width, 1),
            );
        }
        let visible = self.choices.len().min(6).min(body.height as usize);
        if visible > 0 {
            body.height -= visible as u16;
            let start = self.selected.saturating_sub(visible - 1);
            for (i, (name, desc)) in self.choices.iter().enumerate().skip(start).take(visible) {
                let active = i == self.selected;
                let line = Line::from(vec![
                    if active {
                        "  ▸ ".fg(t.primary)
                    } else {
                        "    ".into()
                    },
                    format!("/{name:<12}").fg(t.primary).bold(),
                    (*desc).fg(if active { t.text } else { t.muted }),
                ]);
                f.render_widget(
                    Paragraph::new(line).bg(if active { t.surface } else { t.background }),
                    Rect::new(x, body.bottom() + (i - start) as u16, width, 1),
                );
            }
        }
        if chat.session.messages.is_empty() && !matches!(chat.state, ChatState::Streaming(_)) {
            landscape::welcome(
                f,
                body,
                t,
                self.subtitle,
                [
                    ("/help", self.translator.get("chat.help")),
                    ("/list", self.translator.get("chat.sessions")),
                    ("/theme", self.translator.get("chat.themes")),
                ],
            )
        } else if !body.is_empty() {
            self.transcript(f, body, chat)
        }
        let busy = matches!(chat.state, ChatState::Streaming(_));
        let border = if busy { t.secondary } else { t.primary };
        f.render_widget(Block::default().bg(t.surface), composer);
        f.render_widget("›".fg(border).bold(), Rect::new(x + 1, composer.y, 1, 1));
        let start = lines.row.saturating_sub(rows as usize - 1);
        let writing = Rect::new(x + 3, composer.y, width - 4, rows);
        if self.input.text().is_empty() {
            f.render_widget(
                Paragraph::new(self.translator.get("chat.placeholder")).fg(t.muted),
                writing,
            );
        } else {
            let text = lines.rows[start..]
                .iter()
                .map(|s| Line::raw(s.as_str()))
                .collect::<Vec<_>>();
            f.render_widget(Paragraph::new(text), writing)
        }
        if !matches!(chat.state, ChatState::Confirm(_)) {
            f.set_cursor_position((
                writing.x + lines.col.min(writing.width - 1),
                writing.y + (lines.row - start) as u16,
            ))
        }
        let footer = Rect::new(x + 1, composer.bottom(), width - 2, 1);
        let hint = if busy {
            self.translator.get("chat.stop")
        } else if visible > 0 {
            self.translator.get("chat.select")
        } else if chat.scroll > 0 {
            "PgUp / PgDn   End latest"
        } else {
            self.tips
        };
        let count = chat.session.messages.len();
        if count > 1
            && footer.width as usize
                > hint.width() + self.translator.get("chat.messages").width() + 12
        {
            f.render_widget(
                format!("{count} {}", self.translator.get("chat.messages")).fg(t.muted),
                footer,
            );
        }
        if hint.width() + 2 <= footer.width as usize {
            f.render_widget(Line::from(hint.fg(t.muted)).right_aligned(), footer);
        }
    }

    fn transcript(&self, f: &mut Frame, area: Rect, chat: &mut ChatDisplay) {
        let t = self.theme;
        // Work backwards from the viewport so older Markdown is off the hot path.
        let mut blocks = Vec::new();
        let mut height = 0;
        let wrap = Wrap { trim: false };
        if let ChatState::Streaming(partial) = &chat.state {
            let mut text = Text::default();
            text.push_line(self.translator.get("chat.assistant").fg(t.primary).bold());
            text.extend(Text::raw(format!("{}▌", clean(partial))).lines);
            let p = Paragraph::new(text).wrap(wrap);
            let n = p.line_count(area.width);
            blocks.push((p, n));
            height += n;
        }
        let required = chat.scroll.saturating_add(area.height as usize);
        for m in chat.session.messages.iter().rev() {
            if height >= required {
                break;
            }
            let mut text = Text::default();
            let user = m.role == "user";
            let name = if user {
                self.translator.get("chat.user")
            } else {
                self.translator.get("chat.assistant")
            };
            let time = m.timestamp.get(11..16).unwrap_or("");
            let color = if user { t.secondary } else { t.primary };
            text.push_line(Line::from(vec![
                name.fg(color).bold(),
                format!("   {time}").fg(t.muted),
            ]));
            if user {
                text.extend(Text::raw(clean(&m.content)).lines)
            } else {
                text.extend(tui_markdown::from_str(&m.content).lines)
            }
            text.push_line("");
            let p = Paragraph::new(text).wrap(wrap);
            let n = p.line_count(area.width);
            blocks.push((p, n));
            height += n;
        }
        chat.scroll = chat.scroll.min(height.saturating_sub(area.height as usize));
        let mut skip = chat.scroll;
        let mut bottom = area.bottom();
        for (p, n) in blocks {
            if skip >= n {
                skip -= n;
                continue;
            }
            let available = n - skip;
            skip = 0;
            let visible = available.min((bottom - area.y) as usize) as u16;
            let offset = (available - visible as usize).min(u16::MAX as usize) as u16;
            bottom -= visible;
            f.render_widget(
                p.scroll((offset, 0)),
                Rect::new(area.x, bottom, area.width, visible),
            );
            if bottom == area.y {
                break;
            }
        }
    }
}
