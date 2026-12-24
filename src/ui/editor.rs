use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Cursor offsets are byte indices on extended grapheme boundaries.
#[derive(Debug, Default, Clone)]
pub struct InputField {
    text: String,
    cursor: usize,
}
pub struct InputLines {
    pub rows: Vec<String>,
    pub col: u16,
    pub row: usize,
}
impl InputField {
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0
    }
    pub fn set(&mut self, value: &str) {
        self.clear();
        self.insert(value)
    }
    pub fn insert(&mut self, value: &str) {
        let s = clean(value);
        self.text.insert_str(self.cursor, &s);
        self.cursor += s.len();
        self.snap();
    }
    fn snap(&mut self) {
        if self.cursor == self.text.len() {
            return;
        }
        self.cursor = self
            .text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i >= self.cursor)
            .unwrap_or(self.text.len());
    }
    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    pub fn edit(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('a') if ctrl => self.cursor = 0,
            KeyCode::Char('e') if ctrl => self.cursor = self.text.len(),
            KeyCode::Char('u') if ctrl => self.clear(),
            KeyCode::Char(c) if !ctrl => self.insert(&c.to_string()),
            KeyCode::Left => self.cursor = self.previous(),
            KeyCode::Right => self.cursor = self.next(),
            KeyCode::Home => {
                self.cursor = self.text[..self.cursor].rfind('\n').map_or(0, |p| p + 1)
            }
            KeyCode::End => {
                self.cursor += self.text[self.cursor..]
                    .find('\n')
                    .unwrap_or(self.text.len() - self.cursor)
            }
            KeyCode::Backspace => {
                let pos = self.previous();
                self.text.drain(pos..self.cursor);
                self.cursor = pos;
                self.snap()
            }
            KeyCode::Delete => {
                self.text.drain(self.cursor..self.next());
                self.snap()
            }
            KeyCode::Up | KeyCode::Down => {
                let (left, right) = self.text.split_at(self.cursor);
                let col = left.rsplit('\n').next().unwrap().width();
                let offset = if key.code == KeyCode::Up {
                    let Some((prior, _)) = left.rsplit_once('\n') else {
                        return;
                    };
                    prior.rfind('\n').map_or(0, |p| p + 1)
                } else {
                    let Some(i) = right.find('\n') else { return };
                    self.cursor + i + 1
                };
                self.cursor = offset;
                let mut width = 0;
                for g in self.text[offset..].graphemes(true) {
                    width += g.width();
                    if g == "\n" || width > col {
                        break;
                    }
                    self.cursor += g.len();
                }
            }
            _ => (),
        }
    }
    pub fn lines(&self, width: u16) -> InputLines {
        let width = width.max(1) as usize;
        let mut rows = vec![String::new()];
        let (mut col, mut cursor) = (0, (0, 0));
        for (idx, g) in self.text.grapheme_indices(true) {
            if col > 0 && col + g.width() > width {
                rows.push(String::new());
                col = 0
            }
            if idx == self.cursor {
                cursor = (rows.len() - 1, col)
            }
            if g == "\n" {
                rows.push(String::new());
                col = 0
            } else {
                rows.last_mut().unwrap().push_str(g);
                col += g.width()
            }
        }
        if self.cursor == self.text.len() {
            if col >= width {
                rows.push(String::new());
                col = 0
            }
            cursor = (rows.len() - 1, col)
        }
        InputLines {
            rows,
            col: cursor.1 as u16,
            row: cursor.0,
        }
    }
}
pub fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}
