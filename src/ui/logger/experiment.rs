//! Event-driven experiment output. All inputs are literal data, never terminal markup.
mod session;
use super::{
    ACCENT, Column, LogLayout, LogTable, MUTED, ModernLogger, Surface, cells, clip, groups::bar,
    surface::sequence,
};
use crate::ui::clean;
pub use session::*;
use std::{
    collections::HashMap,
    io::{self, Write},
    sync::Arc,
};

fn literal(text: &str) -> String {
    clean(text).replace('\n', " ")
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn validate(style: &str) -> io::Result<()> {
    if !style.is_empty() && sequence(style).is_empty() {
        return Err(invalid(&format!("Unknown terminal style: {style}")));
    }
    Ok(())
}

/// Default semantic styles. Application-specific labels can override these.
pub fn label_style(name: &str) -> &'static str {
    match name.to_ascii_lowercase().as_str() {
        "miss" | "missing" | "warning" | "retry" => "bold warning",
        "diff" | "changed" => "bold magenta",
        "extra" | "info" => "bold info",
        "match" | "correct" | "ok" | "success" | "pass" => "bold success",
        "error" | "failed" | "fail" => "bold error",
        _ => "bold",
    }
}

pub struct Metric {
    name: String,
    value: String,
    style: String,
}
impl Metric {
    pub fn new(name: &str, value: &str, style: &str) -> Self {
        Self {
            name: clean(name),
            value: clean(value),
            style: style.into(),
        }
    }
}

pub(super) fn metrics(layout: LogLayout, fields: &[Metric]) -> String {
    let s = layout.inner;
    let mut rows = Vec::new();
    let mut row = String::new();
    for field in fields {
        let pair = format!(
            "{}  {}",
            s.paint(&field.name, MUTED),
            s.paint(&field.value, &field.style)
        );
        if !row.is_empty() && cells(&row) + cells(&pair) + 4 > s.width {
            rows.push(std::mem::take(&mut row));
        }
        if !row.is_empty() {
            row += "    ";
        }
        row += &s.wrap(&pair);
    }
    rows.push(row);
    layout.block(&rows.join("\n"))
}

impl<W: Write> ModernLogger<W> {
    pub fn label(&mut self, name: &str, message: &str, style: Option<&str>) -> io::Result<()> {
        let style = style.unwrap_or_else(|| label_style(name));
        validate(style)?;
        let layout = LogLayout::new(self.surface());
        let s = layout.inner;
        let tag = s.paint(&literal(name), style);
        self.print(&layout.block(&s.wrap(&format!("{tag}  {}", clean(message)))))
    }
    pub fn metrics(&mut self, fields: &[Metric]) -> io::Result<()> {
        for field in fields {
            validate(&field.style)?;
        }
        self.print(&metrics(LogLayout::new(self.surface()), fields))
    }
}

struct Round {
    name: String,
    correct: u64,
    total: u64,
    fields: Vec<(String, String)>,
}
#[derive(Default)]
struct Comparison {
    rounds: Vec<Round>,
}
fn column(name: &str, right: bool) -> Column {
    Column {
        name: literal(name),
        justify: if right { "right" } else { "left" }.into(),
        ..Default::default()
    }
}

impl Comparison {
    fn render(&self, layout: LogLayout, limit: usize) -> Vec<String> {
        let s = layout.inner;
        let Some(current) = self.rounds.last() else {
            return vec![];
        };
        if limit == 0 {
            return vec![];
        }
        if limit == 1 || s.width < 22 {
            let line = format!("{}   {}/{}", current.name, current.correct, current.total);
            return vec![layout.block(&clip(&line, s.width))];
        }
        let width = s.width;
        let mut table = LogTable::experiment();
        table.columns = vec![column("Round", false), column("Correct", true)];
        let change = width >= 28;
        if change {
            table.columns.push(column("Change", true));
        }
        let mut room = width.saturating_sub(if change { 25 } else { 16 });
        let mut keys = vec![];
        for (key, _) in &current.fields {
            let need = cells(key).max(4) + 3;
            if need > room {
                break;
            }
            room -= need;
            keys.push(key);
            table.columns.push(column(key, true));
        }
        let accuracy = room >= 11;
        let show_bar = room >= 23 && s.color;
        if accuracy {
            table.columns.push(column("Accuracy", true));
        }
        let start = self.rounds.len().saturating_sub(limit - 1);
        for (index, r) in self.rounds.iter().enumerate().skip(start) {
            let mut row = vec![
                s.paint(
                    &r.name,
                    if index + 1 == self.rounds.len() {
                        "bold blue"
                    } else {
                        MUTED
                    },
                ),
                format!("{}/{}", r.correct, r.total),
            ];
            if change {
                let delta = index
                    .checked_sub(1)
                    .map(|i| &self.rounds[i])
                    .filter(|p| p.total == r.total)
                    .map(|p| i128::from(r.correct) - i128::from(p.correct));
                row.push(match delta {
                    Some(0) => s.paint("0", MUTED),
                    Some(d) => {
                        s.paint(&format!("{d:+}"), if d > 0 { "success" } else { "warning" })
                    }
                    None => s.paint("—", MUTED),
                });
            }
            for key in &keys {
                row.push(
                    r.fields
                        .iter()
                        .find(|(k, _)| k == *key)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_else(|| "—".into()),
                );
            }
            if accuracy {
                row.push(if r.total == 0 {
                    "—".into()
                } else {
                    let mut value = if show_bar {
                        bar(s, 12, r.correct, r.total, ACCENT) + "  "
                    } else {
                        String::new()
                    };
                    let pct = 100.0 * r.correct as f64 / r.total as f64;
                    value += &s.paint(
                        &format!("{pct:5.1}%"),
                        if r.correct == r.total {
                            "bold success"
                        } else {
                            ""
                        },
                    );
                    value
                });
            }
            table.rows.push(row);
        }
        table
            .render_in(layout)
            .lines()
            .map(str::trim_end)
            .map(String::from)
            .collect()
    }
}

struct Details {
    title: String,
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    preview: usize,
    page: usize,
}
impl Details {
    fn visible_rows(&self, expanded: bool) -> usize {
        if expanded {
            self.rows.len()
        } else {
            self.preview.min(self.rows.len())
        }
    }

    fn desired_height(&self, expanded: bool) -> usize {
        let rows = self.visible_rows(expanded);
        // A closed or empty table only needs the disclosure line.
        if rows == 0 { 1 } else { 2 + rows }
    }

    fn render(
        &self,
        layout: LogLayout,
        limit: usize,
        view: &ExperimentView,
        keys: bool,
    ) -> Vec<String> {
        if limit == 0 {
            return vec![];
        }
        let s = layout.inner;
        let width = s.width;
        let n = self.rows.len();
        if n == 0 {
            let title = format!("{}   {}", self.title, s.paint("None remaining", "success"));
            return vec![layout.block(&clip(&title, width))];
        }
        let capacity = limit.saturating_sub(2);
        let count = self.visible_rows(view.expanded).min(capacity);
        let start = if view.expanded && count > 0 {
            (self.page % n.div_ceil(count)) * count
        } else {
            0
        };
        let end = (start + count).min(n);
        let marker = if view.expanded { "▾" } else { "▸" };
        let count_text = if start == 0 {
            format!("{end}/{n}")
        } else {
            format!("{}–{end}/{n}", start + 1)
        };
        let mut hint = String::new();
        if keys && (n > self.preview || count < n) {
            hint = if view.expanded {
                "d collapse"
            } else {
                "d expand"
            }
            .into();
            if view.expanded && count < n {
                hint += "   p/n page";
            }
        }
        let title = format!("{marker} {}   {count_text}", self.title);
        if !hint.is_empty() && cells(&title) + cells(&hint) + 3 > width {
            hint = if view.expanded && count < n {
                "d  p/n"
            } else {
                "d"
            }
            .into();
        }
        let head = if hint.is_empty() {
            clip(&title, width)
        } else {
            layout.inner.ends(&title, &s.paint(&hint, MUTED))
        };
        let mut lines = vec![layout.block(&s.paint(&head, "bold"))];
        if count == 0 {
            return lines;
        }
        let mut t = LogTable::experiment();
        let mut used = 0;
        for (i, name) in self.columns.iter().enumerate() {
            let natural = self.rows[start..end]
                .iter()
                .map(|r| cells(&r[i]))
                .fold(cells(name), usize::max);
            let need = natural + if i == 0 { 0 } else { 3 };
            if i >= 2 && used + need > width {
                break;
            }
            used += need;
            let mut c = column(name, false);
            if name.eq_ignore_ascii_case("id") {
                c.style = MUTED.into();
            }
            t.columns.push(c);
        }
        if t.columns.len() > 1 {
            t.columns.last_mut().unwrap().justify = "right".into();
        }
        for row in &self.rows[start..end] {
            let mut values = row[..t.columns.len()].to_vec();
            let tag = &values[0];
            let style = view
                .styles
                .get(tag)
                .map(String::as_str)
                .unwrap_or_else(|| label_style(tag));
            values[0] = s.paint(tag, style);
            t.rows.push(values);
        }
        lines.extend(
            t.render_in(layout)
                .lines()
                .map(str::trim_end)
                .map(String::from),
        );
        lines
    }
}

/// A live dashboard owns its latest metrics and detail page, plus round history.
pub struct ExperimentView {
    title: String,
    metrics: Vec<Metric>,
    comparison: Comparison,
    details: Option<Details>,
    styles: HashMap<String, String>,
    expanded: bool,
    file: Option<Arc<super::LogFile>>,
}
impl ExperimentView {
    pub fn new(title: &str, file: Option<Arc<super::LogFile>>) -> Self {
        Self {
            title: literal(title),
            metrics: vec![],
            comparison: Comparison::default(),
            details: None,
            styles: HashMap::new(),
            expanded: false,
            file,
        }
    }
    /// Preserve diagnostic payloads without drawing them in the terminal.
    pub fn record(&self, text: &str) -> io::Result<()> {
        if let Some(file) = &self.file {
            file.transcript(&(clean(text) + "\n"))?;
        }
        Ok(())
    }
    pub fn style(&mut self, label: &str, style: &str) -> io::Result<()> {
        validate(style)?;
        self.styles.insert(literal(label), style.into());
        Ok(())
    }
    pub fn metrics(&mut self, fields: Vec<Metric>) -> io::Result<()> {
        for field in &fields {
            validate(&field.style)?;
        }
        if let Some(file) = &self.file {
            let line = fields
                .iter()
                .map(|m| format!("{}={}", m.name, m.value))
                .collect::<Vec<_>>()
                .join("  ");
            file.transcript(&format!("{line}\n"))?;
        }
        self.metrics = fields;
        Ok(())
    }
    pub fn round(
        &mut self,
        name: &str,
        correct: u64,
        total: u64,
        fields: Vec<(String, String)>,
    ) -> io::Result<()> {
        if name.trim().is_empty() {
            return Err(invalid("Round name is required"));
        }
        if correct > total {
            return Err(invalid("Correct cannot exceed total"));
        }
        let name = literal(name);
        let fields: Vec<_> = fields
            .into_iter()
            .map(|(k, v)| (literal(&k), literal(&v)))
            .collect();
        let mut names = std::collections::HashSet::new();
        if fields
            .iter()
            .any(|(key, _)| key.trim().is_empty() || !names.insert(key))
        {
            return Err(invalid("Round fields need distinct nonempty names"));
        }
        if let Some(file) = &self.file {
            let extra = fields
                .iter()
                .map(|(k, v)| format!("  {k}={v}"))
                .collect::<String>();
            file.transcript(&format!("{name}  {correct}/{total}{extra}\n"))?;
        }
        let rows = &mut self.comparison.rounds;
        if rows.last().is_some_and(|r| r.name == name) {
            rows.pop();
        } else {
            self.details = None;
        }
        rows.push(Round {
            name,
            correct,
            total,
            fields,
        });
        Ok(())
    }
    pub fn details(
        &mut self,
        title: &str,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        preview: usize,
    ) -> io::Result<()> {
        if columns.is_empty() || rows.iter().any(|r| r.len() != columns.len()) {
            return Err(invalid(
                "Each detail row must match the nonempty column list",
            ));
        }
        let title = literal(title);
        let columns: Vec<_> = columns.into_iter().map(|v| literal(&v)).collect();
        let rows: Vec<Vec<_>> = rows
            .into_iter()
            .map(|r| r.into_iter().map(|v| literal(&v)).collect())
            .collect();
        if let Some(file) = &self.file {
            let mut text = format!("{title}\n{}\n", columns.join("  "));
            for row in &rows {
                text += &row.join("  ");
                text.push('\n');
            }
            file.transcript(&text)?;
        }
        self.details = Some(Details {
            title,
            columns,
            rows,
            preview,
            page: 0,
        });
        Ok(())
    }
    pub fn expanded(&self) -> bool {
        self.expanded
    }
    pub fn expand(&mut self, expanded: bool) {
        self.expanded = expanded;
        if let Some(d) = &mut self.details {
            d.page = 0
        }
    }
    pub fn page(&mut self, delta: i32) {
        self.expanded = true;
        if let Some(d) = &mut self.details {
            d.page = d.page.saturating_add_signed(delta as isize)
        }
    }
    pub fn render(&self, s: Surface, height: usize, keys: bool) -> String {
        self.render_with_title(s, height, keys, LogLayout::new(s).heading_text(&self.title))
    }
    fn render_with_title(&self, s: Surface, height: usize, keys: bool, title: String) -> String {
        let layout = LogLayout::new(s);
        let mut lines = vec![title];
        if !self.metrics.is_empty() {
            lines.extend(metrics(layout, &self.metrics).lines().map(String::from));
        }
        let available = height.saturating_sub(lines.len());
        let reserve = if self.details.is_some() {
            available.saturating_sub(2).min(6)
        } else {
            0
        };
        lines.extend(self.comparison.render(layout, available - reserve));
        // Allocate separators only from spare rows. Expanding a long table
        // must preserve its page capacity, even on a very short terminal.
        let details_height = self
            .details
            .as_ref()
            .map_or(0, |d| d.desired_height(self.expanded));
        let spare = height.saturating_sub(lines.len() + details_height);
        let has_body = lines.len() > 1;
        if spare > 0 && (has_body || self.details.is_some()) {
            lines.insert(1, String::new());
        }
        if let Some(details) = &self.details {
            if spare > 1 && has_body {
                lines.push(String::new());
            }
            lines.extend(details.render(layout, height.saturating_sub(lines.len()), self, keys));
        }
        lines.truncate(height);
        lines.join("\n")
    }
}
