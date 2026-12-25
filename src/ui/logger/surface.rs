//! Formatting primitives shared by log records, widgets and live output.
//! Only this module turns user style names into terminal escape sequences.
use super::{END, START, gradient};
use crate::ui::clean;
pub use console::{measure_text_width as cells, strip_ansi_codes as plain};
use ratatui::style::Color;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy)]
pub struct Surface {
    pub width: usize,
    pub color: bool,
}
pub const EDGE: &str = "#47566b";
pub const MUTED: &str = "#91a1b6";
pub const ACCENT: &str = "#69c7a5";

fn rgb(name: &str) -> Option<(u8, u8, u8)> {
    let hex = match name {
        "vue_primary" | "vue_success" | "green" | "success" | "bright_green" => ACCENT,
        "dim" | "grey62" | "gray" | "grey70" | "grey" => MUTED,
        "vue_secondary" => EDGE,
        "info" | "cyan" | "bright_cyan" | "vue_inside" => "#81cbd7",
        "red" | "error" | "critical" | "bright_red" => "#f48a83",
        "yellow" | "bright_yellow" | "warning" | "vue_warning" => "#e8bc76",
        "blue" | "bright_blue" | "vue_info" => "#91affa",
        "magenta" | "bright_magenta" => "#b2a2ea",
        "white" | "bright_white" => "#e0e8f0",
        "black" => "#0c1119",
        other => other,
    }
    .strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}
pub(super) fn sequence(style: &str) -> String {
    let mut codes = vec![];
    let mut channel = 38;
    for s in style.split_whitespace() {
        match s {
            "bold" => codes.push("1".into()),
            "italic" => codes.push("3".into()),
            "underline" => codes.push("4".into()),
            "reverse" => codes.push("7".into()),
            "default" => codes.push("39".into()),
            "on" => channel = 48,
            _ => {
                if let Some((r, g, b)) = rgb(s) {
                    codes.push(format!("{channel};2;{r};{g};{b}"))
                } else {
                    return String::new();
                }
            }
        }
    }
    if codes.is_empty() {
        String::new()
    } else {
        format!("\x1b[{}m", codes.join(";"))
    }
}
pub fn clip(s: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    console::truncate_str(s, width, "…").into_owned()
}
impl Surface {
    pub fn paint(&self, s: &str, style: &str) -> String {
        if !self.color || style.is_empty() || s.is_empty() {
            return s.into();
        }
        let code = sequence(style);
        if code.is_empty() {
            return s.into();
        }
        format!(
            "{code}{}\x1b[0m",
            s.replace("\x1b[0m", &format!("\x1b[0m{code}"))
        )
    }
    pub fn shade(&self, s: &str) -> String {
        let s = clean(s);
        if !self.color {
            return s;
        }
        gradient(&s, START, END)
            .into_iter()
            .map(|(ch, c)| match c {
                Color::Rgb(r, g, b) if !ch.is_whitespace() => format!("\x1b[38;2;{r};{g};{b}m{ch}"),
                _ => ch.to_string(),
            })
            .collect::<String>()
            + "\x1b[0m"
    }
    pub fn markup(&self, s: &str) -> String {
        static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(/?)([#\w ]*)\]").unwrap());
        let text = clean(s);
        let mut stack = vec![];
        let mut out = String::new();
        let mut i = 0;
        for cap in TAG.captures_iter(&text) {
            let m = cap.get(0).unwrap();
            let name = cap.get(2).unwrap().as_str();
            if &cap[1] == "/" {
                if stack.is_empty() || (!name.is_empty() && stack.last() != Some(&name)) {
                    continue;
                }
                stack.pop();
            } else if !sequence(name).is_empty() {
                stack.push(name)
            } else {
                continue;
            }
            out.push_str(&text[i..m.start()]);
            if self.color {
                if &cap[1] == "/" {
                    out.push_str("\x1b[0m");
                    for t in &stack {
                        out.push_str(&sequence(t))
                    }
                } else {
                    out.push_str(&sequence(name))
                }
            }
            i = m.end();
        }
        out.push_str(&text[i..]);
        if self.color && !stack.is_empty() {
            out.push_str("\x1b[0m")
        }
        out
    }
    pub fn rule(&self, title: &str, style: &str, center: bool) -> String {
        if title.is_empty() || self.width < 5 {
            return self.paint(&"─".repeat(self.width), style);
        }
        let title = clip(title, self.width - 4);
        let n = self.width.saturating_sub(cells(&title) + 2);
        let a = if center { n / 2 } else { n.min(2) };
        format!(
            "{} {title} {}",
            self.paint(&"─".repeat(a), style),
            self.paint(&"─".repeat(n - a), style)
        )
    }
    pub fn panel(&self, body: &str, options: PanelStyle<'_>) -> String {
        let PanelStyle {
            title,
            subtitle,
            edge,
            padding: (v, h),
            expand,
            center,
            square,
        } = options;
        let natural = body.lines().map(cells).max().unwrap_or(0) + 2 + 2 * h;
        let w = if expand {
            self.width
        } else {
            natural
                .max(cells(title).max(cells(subtitle)) + 6)
                .min(self.width)
        };
        let inset = options.content_inset(w);
        if inset == 0 {
            return textwrap::fill(body, self.width.max(1));
        }
        let inner = w - 2 * inset;
        let mid = Surface {
            width: w - 2,
            ..*self
        };
        let border = |l: &str, s: &str, r: &str| {
            format!(
                "{}{}{}",
                self.paint(l, edge),
                mid.rule(s, edge, center),
                self.paint(r, edge)
            )
        };
        let (tl, tr, bl, br) = if square {
            ("┌", "┐", "└", "┘")
        } else {
            ("╭", "╮", "╰", "╯")
        };
        let mut lines = vec![border(tl, title, tr)];
        let bar = self.paint("│", edge);
        let pad = " ".repeat(inset - 1);
        let blank = format!("{bar}{}{bar}", " ".repeat(w - 2));
        lines.extend(vec![blank.clone(); v]);
        for row in textwrap::wrap(
            body,
            textwrap::Options::new(inner).wrap_algorithm(textwrap::WrapAlgorithm::FirstFit),
        ) {
            let rest = " ".repeat(inner.saturating_sub(cells(&row)));
            lines.push(format!("{bar}{pad}{row}{rest}{pad}{bar}"))
        }
        lines.extend(vec![blank; v]);
        lines.push(border(bl, subtitle, br));
        lines.join("\n")
    }
}
pub struct PanelStyle<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub edge: &'a str,
    pub padding: (usize, usize),
    pub expand: bool,
    pub center: bool,
    pub square: bool,
}
impl PanelStyle<'_> {
    /// Columns occupied by the border and padding on either side of the body.
    pub(super) fn content_inset(&self, width: usize) -> usize {
        if width < 5 {
            return 0;
        }
        1 + self.padding.1.min((width - 3) / 2)
    }
}
impl Default for PanelStyle<'_> {
    fn default() -> Self {
        Self {
            title: "",
            subtitle: "",
            edge: EDGE,
            padding: (0, 1),
            expand: true,
            center: false,
            square: false,
        }
    }
}
