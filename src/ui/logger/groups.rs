//! Worker updates are independent of the scheduler's progress callback cadence.
use super::{ACCENT, EDGE, LogLayout, MUTED, Surface, cells, clip};
use crate::ui::clean;
use std::sync::{Arc, Mutex};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ProgressGroups {
    pub title: String,
    label: String,
    total: u64,
    unit: String,
    metric: String,
    rows: Arc<Mutex<Vec<Group>>>,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Group {
    name: String,
    total: u64,
    done: u64,
    metric: u64,
}

impl Group {
    fn counts(&self) -> (String, u64, u64) {
        (self.name.clone(), self.done, self.metric)
    }
}

fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(c)
    }
    out
}

pub(super) fn bar(s: Surface, width: usize, done: u64, total: u64, style: &str) -> String {
    let n = (width as u128 * done.min(total) as u128)
        .checked_div(total as u128)
        .unwrap_or(width as u128) as usize;
    // A panel's vertical strokes sit at cell centers. End the full-width
    // track at those same centers, including when it is empty or complete.
    if width == s.width && width >= 2 {
        let (left, left_style) = if n == 0 {
            ("╶", EDGE)
        } else {
            ("╺", style)
        };
        let (right, right_style) = if n == width {
            ("╸", style)
        } else {
            ("╴", EDGE)
        };
        let filled = n.saturating_sub(1).min(width - 2);
        return s.paint(left, left_style)
            + &s.paint(&"━".repeat(filled), style)
            + &s.paint(&"─".repeat(width - 2 - filled), EDGE)
            + &s.paint(right, right_style);
    }
    s.paint(&"━".repeat(n), style) + &s.paint(&"─".repeat(width - n), EDGE)
}
fn field(text: &str, width: usize, right: bool) -> String {
    let text = clip(&text.replace('\n', " "), width);
    let pad = " ".repeat(width.saturating_sub(cells(&text)));
    if right { pad + &text } else { text + &pad }
}
impl ProgressGroups {
    pub(super) fn validate(&self, expected: u64) -> bool {
        let rows = self.rows.lock().unwrap();
        let mut names = std::collections::HashSet::new();
        !rows.is_empty()
            && self.total == expected
            && rows.iter().all(|r| {
                !r.name.is_empty() && names.insert(&r.name) && r.total != 0 && r.done <= r.total
            })
            && rows.iter().try_fold(0u64, |n, r| n.checked_add(r.total)) == Some(expected)
    }
    pub fn count_at(&self, index: usize) -> Option<(String, u64, u64)> {
        self.rows.lock().unwrap().get(index).map(Group::counts)
    }
    pub fn counts(&self) -> Vec<(String, u64, u64)> {
        self.rows
            .lock()
            .unwrap()
            .iter()
            .map(Group::counts)
            .collect()
    }
    pub fn new(
        title: &str,
        groups: Vec<(String, u64)>,
        unit: &str,
        metric: &str,
    ) -> Result<Self, String> {
        let mut rows = vec![];
        let mut size = 0u64;
        for (name, total) in groups {
            if total == 0 || name.is_empty() || rows.iter().any(|r: &Group| r.name == name) {
                return Err("Expected unique named groups with positive totals".into());
            }
            size = size
                .checked_add(total)
                .ok_or("Combined group size is too large")?;
            rows.push(Group {
                name,
                total,
                done: 0,
                metric: 0,
            })
        }
        if rows.is_empty() {
            return Err("At least one group is required".into());
        }
        Ok(Self {
            total: size,
            title: clean(title).replace('\n', " "),
            rows: Arc::new(Mutex::new(rows)),
            label: "Group".into(),
            unit: clean(unit),
            metric: clean(metric),
        })
    }
    pub fn with_label(mut self, label: &str) -> Self {
        self.label = clean(label);
        self
    }
    pub fn advance(&self, name: &str, value: u64) -> Result<(), String> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|r| r.name == name)
            .ok_or_else(|| format!("Unknown group {name}"))?;
        if row.done == row.total {
            return Err(format!("Group {name} already completed"));
        }
        row.metric = row.metric.saturating_add(value);
        row.done += 1;
        Ok(())
    }
    pub fn total(&self) -> u64 {
        self.total
    }
    pub fn len(&self) -> usize {
        self.rows.lock().unwrap().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub(super) fn render(&self, layout: LogLayout, elapsed: f64, running: bool) -> String {
        let s = layout.inner;
        let rows = self.rows.lock().unwrap().clone();
        let done: u64 = rows.iter().map(|r| r.done).sum();
        let total = self.total;
        let pct = 100. * done as f64 / total as f64;
        let mut lines = vec![s.ends(
            &s.paint(&s.markup(&self.title), "bold"),
            &s.paint(&format!("{pct:.1}%"), "bold green"),
        )];
        lines.push(bar(s, s.width, done, total, ACCENT));
        let rate = done as f64 / elapsed.max(0.001);
        let count = format!("{} / {}", number(done), number(total));
        let mut totals = format!("{} {}", s.paint(&count, "bold"), s.paint(&self.unit, MUTED));
        if s.width >= 70 {
            totals += &s.paint(&format!("    {rate:.1}/s"), MUTED)
        }
        let mut timings = format!("Elapsed {}", super::progress::clock(elapsed as u64));
        if running && done < total && s.width >= 54 {
            let remaining = if done == 0 {
                "--:--".into()
            } else {
                super::progress::clock(((total - done) as f64 / rate).ceil() as u64)
            };
            timings += &format!("    ETA {remaining}")
        }
        lines.push(s.ends(&totals, &s.paint(&timings, MUTED)));
        lines.push(String::new());
        let label_w = rows
            .iter()
            .map(|r| cells(&r.name))
            .max()
            .unwrap_or(0)
            .clamp(12, 20)
            .min(s.width / 3);
        // Reserve room for the longest completed/total pair from the first frame.
        // Hide optional columns before truncating a counter or losing its gutter.
        let digits = rows
            .iter()
            .map(|row| row.total.ilog10() as usize + 1)
            .max()
            .unwrap_or(1);
        let count_width = (2 * digits + 3).max(12);
        let available = s.width.saturating_sub(label_w + 9 + 5);
        let counts_w = if s.width >= 42 && count_width <= available {
            count_width
        } else {
            0
        };
        let metric_width = cells(&self.metric).clamp(12, 16);
        let metric_w = if s.width >= 58 && counts_w > 0 && counts_w + metric_width <= available {
            metric_width
        } else {
            0
        };
        let bar_w = s.width.saturating_sub(label_w + counts_w + metric_w + 9);
        let line = |name: &str, graph: &str, pct: &str, count: &str, metric: &str| {
            let mut row = field(name, label_w, false);
            if bar_w > 0 {
                row += &field(graph, bar_w, false)
            }
            row += &field(pct, 9, true);
            if counts_w > 0 {
                row += &field(count, counts_w, true)
            }
            if metric_w > 0 {
                row += &field(metric, metric_w, true)
            }
            clip(&row, s.width)
        };
        lines.push(s.paint(
            &line(&self.label, "Progress", "", "Done", &self.metric),
            MUTED,
        ));
        for row in rows {
            let (name_style, tint, bar_style) = if row.done == 0 {
                (MUTED, MUTED, EDGE)
            } else if row.done == row.total {
                ("default", ACCENT, "#457969")
            } else {
                ("bold", "#a7c6ff", "#90b8fb")
            };
            let graph = bar(s, bar_w, row.done, row.total, bar_style);
            lines.push(line(
                &s.paint(&clean(&row.name), name_style),
                &graph,
                &s.paint(
                    &format!("{:.0}%", row.done as f64 * 100. / row.total as f64),
                    tint,
                ),
                &s.paint(&format!("{}/{}", row.done, row.total), name_style),
                &s.paint(&number(row.metric), name_style),
            ));
        }
        layout.block(&lines.join("\n"))
    }
}
