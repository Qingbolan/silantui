use super::UITheme;
use anyhow::{Context, Result, ensure};
use ratatui::{prelude::*, widgets::*};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

#[derive(Default, Clone, Copy)]
pub struct UIBuilder {
    pub theme: UITheme,
}
impl UIBuilder {
    pub fn panel<'a>(&self, title: &'a str, content: impl Into<Text<'a>>) -> PanelBuilder<'a> {
        PanelBuilder(
            Paragraph::new(content)
                .fg(self.theme.text)
                .wrap(Wrap { trim: false }),
            self.block(title),
        )
    }
    pub fn table<'a>(&self, title: &'a str) -> TableBuilder<'a> {
        TableBuilder {
            block: self.block(title),
            columns: vec![],
            rows: vec![],
            widths: vec![],
            theme: self.theme,
        }
    }
    pub fn block<'a>(&self, title: &'a str) -> Block<'a> {
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(format!(" {title} ").fg(self.theme.primary).bold())
            .border_style(self.theme.line)
            .bg(self.theme.background)
            .padding(Padding::horizontal(1))
    }
    pub fn layout(&self, direction: Direction) -> LayoutBuilder {
        LayoutBuilder {
            direction,
            sections: vec![],
        }
    }
    pub fn menu<'a>(&self, title: &'a str) -> MenuBuilder<'a> {
        MenuBuilder {
            block: self.block(title),
            items: vec![],
            theme: self.theme,
        }
    }
    pub fn form(&self, title: &str) -> FormBuilder {
        FormBuilder {
            title: title.into(),
            fields: vec![],
        }
    }
    pub fn progress(&self, ratio: f64) -> Gauge<'static> {
        Gauge::default()
            .ratio(ratio.clamp(0., 1.))
            .gauge_style(Style::new().fg(self.theme.primary).bg(self.theme.surface))
            .use_unicode(true)
    }
}
pub struct PanelBuilder<'a>(Paragraph<'a>, Block<'a>);
impl<'a> PanelBuilder<'a> {
    pub fn border(mut self, color: Color) -> Self {
        self.1 = self.1.border_style(color);
        self
    }
    pub fn padding(mut self, padding: Padding) -> Self {
        self.1 = self.1.padding(padding);
        self
    }
    pub fn subtitle(mut self, title: &'a str) -> Self {
        self.1 = self.1.title_bottom(title);
        self
    }
    pub fn build(self) -> Paragraph<'a> {
        self.0.block(self.1)
    }
}
pub struct TableBuilder<'a> {
    block: Block<'a>,
    columns: Vec<Cell<'a>>,
    rows: Vec<Row<'a>>,
    widths: Vec<Constraint>,
    theme: UITheme,
}
impl<'a> TableBuilder<'a> {
    pub fn add_column(mut self, label: &'a str, width: Constraint) -> Self {
        self.columns.push(Cell::from(label));
        self.widths.push(width);
        self
    }
    pub fn add_row(mut self, row: impl IntoIterator<Item = impl Into<Cell<'a>>>) -> Self {
        let shade = if self.rows.len() % 2 == 1 {
            self.theme.surface
        } else {
            self.theme.background
        };
        self.rows.push(Row::new(row).bg(shade).fg(self.theme.text));
        self
    }
    pub fn build(self) -> Table<'a> {
        Table::new(self.rows, self.widths)
            .header(Row::new(self.columns).fg(self.theme.secondary).bold())
            .block(self.block)
    }
}
pub struct LayoutBuilder {
    direction: Direction,
    sections: Vec<(String, Constraint)>,
}
impl LayoutBuilder {
    pub fn section(mut self, name: &str, size: Constraint) -> Self {
        self.sections.push((name.into(), size));
        self
    }
    pub fn split(&self, area: Rect) -> BTreeMap<String, Rect> {
        let rects = Layout::new(self.direction, self.sections.iter().map(|s| s.1)).split(area);
        self.sections
            .iter()
            .zip(rects.iter())
            .map(|((name, _), r)| (name.clone(), *r))
            .collect()
    }
}
pub struct MenuBuilder<'a> {
    block: Block<'a>,
    pub(super) items: Vec<(&'a str, &'a str)>,
    theme: UITheme,
}
impl<'a> MenuBuilder<'a> {
    pub fn add_item(mut self, key: &'a str, label: &'a str) -> Self {
        self.items.push((key, label));
        self
    }
    pub fn selection(&self, state: &ListState) -> Option<&'a str> {
        self.items.get(state.selected()?).map(|i| i.0)
    }
    pub fn build(self) -> List<'a> {
        List::new(self.items.into_iter().map(|(_, label)| label))
            .block(self.block)
            .fg(self.theme.text)
            .highlight_symbol("▸ ")
            .highlight_style(
                Style::new()
                    .fg(self.theme.primary)
                    .bg(self.theme.surface)
                    .bold(),
            )
    }
}
#[derive(Clone)]
pub enum FieldType {
    Text,
    Integer,
    Boolean,
    Choice(Vec<String>),
}
pub struct FormBuilder {
    title: String,
    fields: Vec<(String, String, FieldType, bool)>,
}
impl FormBuilder {
    pub fn add_field(mut self, key: &str, label: &str, kind: FieldType, required: bool) -> Self {
        self.fields.push((key.into(), label.into(), kind, required));
        self
    }
    pub fn validate(&self, key: &str, input: &str) -> Result<Value> {
        let (_, label, kind, required) = self
            .fields
            .iter()
            .find(|f| f.0 == key)
            .context("Unknown field")?;
        if input.is_empty() {
            ensure!(!required, "{label} is required");
            return Ok(Value::Null);
        }
        Ok(match kind {
            FieldType::Text => json!(input),
            FieldType::Integer => json!(input.parse::<i64>()?),
            FieldType::Boolean => json!(input.parse::<bool>()?),
            FieldType::Choice(options) => {
                ensure!(
                    options.iter().any(|s| s == input),
                    "Expected one of {}",
                    options.join(", ")
                );
                json!(input)
            }
        })
    }
    pub fn prompt(&self, mut reader: impl io::BufRead, mut writer: impl Write) -> Result<Value> {
        writeln!(writer, "{}", self.title)?;
        let mut result = json!({});
        for (key, label, kind, _) in &self.fields {
            loop {
                let options = if let FieldType::Choice(v) = kind {
                    format!(" [{}]", v.join(" / "))
                } else {
                    String::new()
                };
                write!(writer, "{label}{options} › ")?;
                writer.flush()?;
                let mut s = String::new();
                ensure!(reader.read_line(&mut s)? > 0, "Input closed");
                match self.validate(key, s.trim()) {
                    Ok(value) => {
                        result[key] = value;
                        break;
                    }
                    Err(e) => writeln!(writer, "{e}")?,
                }
            }
        }
        Ok(result)
    }
}
