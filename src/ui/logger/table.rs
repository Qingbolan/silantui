use super::{EDGE, LogLayout, MUTED, Surface, cells, clip, plain};

#[derive(Default)]
pub struct Column {
    pub name: String,
    pub width: Option<usize>,
    pub style: String,
    pub justify: String,
}
pub struct LogTable {
    pub title: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<String>>,
    pub header_style: String,
    pub show_header: bool,
    pub expand: bool,
    pub framed: bool,
    pub padding: usize,
    report: bool,
    literal_headers: bool,
}
impl LogTable {
    pub fn new(title: &str) -> Self {
        Self {
            title: title.into(),
            columns: vec![],
            rows: vec![],
            show_header: true,
            expand: true,
            framed: true,
            padding: 1,
            report: false,
            literal_headers: false,
            header_style: "bold".into(),
        }
    }
    pub fn report(title: &str) -> Self {
        Self {
            report: true,
            framed: false,
            padding: 3,
            header_style: MUTED.into(),
            ..Self::new(title)
        }
    }
    pub(super) fn experiment() -> Self {
        Self {
            literal_headers: true,
            ..Self::report("")
        }
    }
    pub fn add_column(mut self, name: &str) -> Self {
        self.columns.push(Column {
            name: name.into(),
            ..Column::default()
        });
        self
    }
    pub fn add_row(mut self, cells: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.rows.push(cells.into_iter().map(Into::into).collect());
        self
    }
    pub fn render(&self, s: Surface) -> String {
        let layout = if self.report {
            LogLayout::new(s)
        } else {
            LogLayout::content(s)
        };
        self.render_in(layout)
    }
    pub fn render_in(&self, layout: LogLayout) -> String {
        let mut lines = vec![];
        if self.report && !self.title.is_empty() {
            let heading = layout.heading(&self.title);
            if self.columns.is_empty() {
                return heading;
            }
            lines.push(heading);
            lines.push(String::new());
        }
        lines.push(layout.block(&self.grid(layout.inner)));
        lines.join("\n")
    }
    fn grid(&self, s: Surface) -> String {
        let n = self.columns.len();
        if n == 0 {
            return s.markup(&self.title);
        }
        let header: Vec<_> = self
            .columns
            .iter()
            .map(|c| {
                if self.literal_headers {
                    c.name.clone()
                } else {
                    s.markup(&c.name)
                }
            })
            .collect();
        let mut widths: Vec<_> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, col)| {
                col.width
                    .unwrap_or_else(|| {
                        self.rows
                            .iter()
                            .filter_map(|r| r.get(i))
                            .map(|v| cells(v))
                            .fold(cells(&header[i]), usize::max)
                    })
                    .clamp(1, s.width.max(1))
            })
            .collect();
        let gap = if self.framed {
            3
        } else {
            self.padding.min(s.width)
        };
        let budget = s
            .width
            .saturating_sub(if self.framed { 4 } else { 0 } + gap * (n - 1));
        if budget < n {
            return self
                .rows
                .iter()
                .map(|row| clip(&plain(&row.join(" ")), s.width))
                .collect::<Vec<_>>()
                .join("\n");
        }
        let mut used = widths.iter().sum::<usize>();
        while used > budget {
            let longest = widths.iter_mut().max().unwrap();
            *longest -= 1;
            used -= 1;
        }
        let title = s.paint(&s.markup(&self.title), "bold green");
        let target = if self.expand {
            budget
        } else if self.framed {
            budget.min(
                cells(&title)
                    .saturating_add(4)
                    .saturating_sub(gap * (n - 1)),
            )
        } else {
            0
        };
        let free = target.saturating_sub(used);
        if self.report || self.expand {
            for (i, width) in widths.iter_mut().enumerate() {
                *width += free / n + usize::from(i < free % n);
            }
        } else {
            widths[n - 1] += free;
        }
        let sep = " ".repeat(gap);
        let numeric: Vec<bool> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, col)| {
                col.justify.is_empty()
                    && !self.rows.is_empty()
                    && self
                        .rows
                        .iter()
                        .all(|row| row.get(i).is_some_and(|v| plain(v).parse::<f64>().is_ok()))
            })
            .collect();
        let line = |row: &[String], head: bool| {
            self.columns
                .iter()
                .enumerate()
                .map(|(i, col)| {
                    let raw = row.get(i).map(String::as_str).unwrap_or("");
                    let text = if s.color {
                        clip(raw, widths[i])
                    } else {
                        clip(&plain(raw), widths[i])
                    };
                    let pad = widths[i].saturating_sub(cells(&text));
                    let left = match col.justify.as_str() {
                        "right" => pad,
                        "center" => pad / 2,
                        "" if self.report && n > 1 && i == 0 => 0,
                        "" if self.report && self.expand && n > 1 && i == n - 1 => pad,
                        "" if numeric[i] => pad,
                        _ => 0,
                    };
                    format!(
                        "{}{}{}",
                        " ".repeat(left),
                        s.paint(&text, if head { &self.header_style } else { &col.style }),
                        " ".repeat(pad - left)
                    )
                })
                .collect::<Vec<_>>()
                .join(&sep)
        };
        let w = widths.iter().sum::<usize>() + gap * (n - 1);
        let mut rows = vec![];
        let bar = s.paint("│", EDGE);
        let framed = |v: String| {
            if self.framed {
                format!("{bar} {v} {bar}")
            } else {
                v
            }
        };
        if self.framed {
            let top = Surface { width: w + 2, ..s }.rule(&title, EDGE, false);
            rows.push(format!("{}{top}{}", s.paint("╭", EDGE), s.paint("╮", EDGE)));
        }
        if self.show_header {
            rows.push(framed(line(&header, true)));
            if self.framed {
                rows.push(s.paint(&format!("├{}┤", "─".repeat(w + 2)), EDGE))
            }
        }
        rows.extend(self.rows.iter().map(|r| framed(line(r, false))));
        if self.framed {
            rows.push(s.paint(&format!("╰{}╯", "─".repeat(w + 2)), EDGE));
        }
        rows.join("\n")
    }
}
