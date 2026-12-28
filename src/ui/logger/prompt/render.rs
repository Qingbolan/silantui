use super::{Answer, Field, PromptFrame, Question};
use crate::{EDGE, LiveRegion, LogLayout, MUTED, Surface, cells, clip};
use unicode_segmentation::UnicodeSegmentation;

const ACTIVE: &str = "bold #a8efdb on #163c40";

impl PromptFrame<'_> {
    pub fn draw(self, region: &mut LiveRegion, s: Surface, height: usize) -> String {
        let height = height.max(1);
        match self {
            Self::Show(q) => region.show_prompt(s, height, |h| q.render(s, h)),
            Self::Tick(q) => region.tick_prompt(s, height, |h| q.header(LogLayout::new(s), h)),
            Self::Close(q, answer) => {
                let layout = LogLayout::new(s);
                let summary = match (&q.field, answer) {
                    (_, Some(Answer::Confirm(true))) => "Yes".into(),
                    (_, Some(Answer::Confirm(false))) => "No".into(),
                    (_, Some(Answer::Text(_))) => "Entered".into(),
                    (Field::Choices { labels, .. }, Some(Answer::Selected(i))) => {
                        labels[*i].clone()
                    }
                    (_, Some(Answer::Multiple(v))) => format!("{} selected", v.len()),
                    _ => "Cancelled".into(),
                };
                let color = if answer.is_some() { "green" } else { "warning" };
                let line = format!(
                    "{}  {}  {}",
                    s.paint("?", MUTED),
                    q.title,
                    s.paint(&summary, color)
                );
                region.close_prompt(&(layout.block(&clip(&line, layout.inner.width)) + "\n"))
            }
        }
    }
}

fn pad(text: &str, width: usize) -> String {
    let mut row = clip(text, width);
    row += &" ".repeat(width.saturating_sub(cells(&row)));
    row
}

impl Question {
    fn keys(&self, s: Surface, width: usize) -> String {
        if !self.notice.is_empty() {
            return s.paint(&self.notice, "warning");
        }
        let keys: &[(&str, &str)] = match &self.field {
            Field::Confirm(_) => &[("← →", "Move"), ("Y / N", "Answer")],
            Field::Text(_) => &[("← →", "Edit")],
            Field::Choices { multi: None, .. } => &[("↑ ↓", "Move")],
            Field::Choices { multi: Some(_), .. } => &[("↑ ↓", "Move"), ("Space", "Toggle")],
        };
        let help = keys
            .iter()
            .chain(&[("Enter", "Accept"), ("Esc", "Cancel")])
            .map(|(k, v)| format!("{} {}", s.paint(k, "blue"), s.paint(v, MUTED)))
            .collect::<Vec<_>>()
            .join("   ");
        if cells(&help) <= width {
            return help;
        }
        let short = keys
            .iter()
            .map(|(k, _)| k.replace(' ', ""))
            .chain(["↵".into(), "Esc".into()])
            .collect::<Vec<_>>()
            .join("  ");
        s.paint(&short, "blue")
    }

    fn header(&self, layout: LogLayout, height: usize) -> Option<String> {
        let s = layout.inner;
        let outer = s.width;
        if outer < 25 || height < 6 {
            return None;
        }
        let (name, count) = match &self.field {
            Field::Confirm(_) => ("Confirm", String::new()),
            Field::Text(_) => ("Input", String::new()),
            Field::Choices {
                labels,
                focus,
                multi: None,
            } => ("Choose one", format!("{} / {}", focus + 1, labels.len())),
            Field::Choices { multi: Some(m), .. } => {
                ("Choose multiple", format!("{} selected", m.count()))
            }
        };
        let edge = |t: &str| s.paint(t, EDGE);

        let left = format!(
            "{} {} ",
            edge("╭─"),
            s.paint(&format!("?  {name}"), "bold green")
        );
        let mut right = edge("─╮");
        if !count.is_empty() && cells(&left) + cells(&count) + 6 < outer {
            right = format!(" {} {right}", s.paint(&count, "cyan"));
        }
        Some(format!(
            "{left}{}{right}",
            s.activity_rule(outer - cells(&left) - cells(&right), self.phase)
        ))
    }

    fn render(&self, s: Surface, height: usize) -> String {
        let layout = LogLayout::new(s);
        let outer = layout.inner.width.max(1);
        let header = self.header(layout, height);
        let framed = header.is_some();
        let width = outer - if framed { 4 } else { 0 };
        let mut lines = Vec::new();
        let edge = |t: &str| s.paint(t, EDGE);
        if let Some(header) = header {
            lines.push(header);
        }
        let mut row = |t: String| {
            lines.push(if framed {
                format!("{} {} {}", edge("│"), pad(&t, width), edge("│"))
            } else {
                clip(&t, width)
            })
        };
        let footer = height >= 4;
        let mut room = height - usize::from(framed) * 2 - usize::from(footer);
        if room > 1 {
            let mut titles = textwrap::wrap(
                &self.title,
                textwrap::Options::new(width).wrap_algorithm(textwrap::WrapAlgorithm::FirstFit),
            );
            let n = titles.len().min(3).min(room - 1);
            if titles.len() > n {
                titles[n - 1] =
                    format!("{}…", clip(&titles[n - 1], width.saturating_sub(1))).into();
            }
            for title in titles.iter().take(n) {
                row(s.paint(title, "bold"));
                room -= 1;
            }
        }
        if !self.hint.is_empty() && room > 1 {
            row(s.paint(&clip(&self.hint, width), MUTED));
            room -= 1;
        }
        if room >= 3 && height >= 8 {
            row(String::new());
            room -= 1;
        }
        let space = room >= 3 && height >= 9;
        room -= usize::from(space);
        match &self.field {
            Field::Confirm(yes) => {
                let button = |name: &str, on: bool| {
                    if on {
                        s.paint(&format!(" ❯ {name} "), ACTIVE)
                    } else {
                        s.paint(&format!("   {name} "), MUTED)
                    }
                };
                row(if width >= 15 {
                    format!("{}  {}", button("Yes", *yes), button("No", !*yes))
                } else {
                    button(if *yes { "Yes" } else { "No" }, true)
                });
            }
            Field::Text(input) => {
                let (left, right) = input.text().split_at(input.cursor());
                let mut chars = right.graphemes(true);
                let caret = chars.next().unwrap_or(" ");
                let mut remaining = width.saturating_sub(2 + cells(caret));
                let mut start = left.len();
                for part in left.graphemes(true).rev() {
                    if cells(part) > remaining {
                        break;
                    }
                    remaining -= cells(part);
                    start -= part.len();
                }
                let tail = if input.text().is_empty()
                    && let Some(Answer::Text(value)) = &self.default
                {
                    s.paint(&clip(value, remaining), MUTED)
                } else {
                    clip(chars.as_str(), remaining)
                };
                let mark = if s.color {
                    s.paint(caret, "black on green")
                } else {
                    format!("▏{}", caret.trim_end())
                };
                row(s.paint(
                    &pad(&format!("❯ {}{mark}{tail}", &left[start..]), width),
                    "white on #172635",
                ));
            }
            Field::Choices {
                labels,
                focus,
                multi,
            } => {
                let n = room.min(labels.len()).min(7);
                let first = focus.saturating_sub(n / 2).min(labels.len() - n);
                for (i, label) in labels.iter().enumerate().skip(first).take(n) {
                    let on = i == *focus;
                    let pointer = if on { "❯" } else { " " };
                    let mark = match multi {
                        Some(m) if m.marked[i] => " [✓]",
                        Some(_) => " [ ]",
                        None => "",
                    };
                    let text = format!("{pointer}{mark} {label}");
                    row(if on {
                        s.paint(&pad(&text, width), ACTIVE)
                    } else {
                        clip(&text, width)
                    });
                }
            }
        }
        if footer {
            if space {
                row(String::new());
            }
            row(self.keys(s, width));
        }
        if framed {
            lines.push(edge(&format!("╰{}╯", "─".repeat(outer - 2))));
        }
        layout.block(&lines.join("\n"))
    }
}
