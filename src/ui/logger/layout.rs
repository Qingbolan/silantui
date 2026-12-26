//! Shared column geometry for records, progress, headings and result tables.
use super::outline::Heading;
use super::{EDGE, MUTED, PanelStyle, Surface, cells, clip};

#[derive(Clone, Copy)]
pub struct LogLayout {
    pub inner: Surface,
    inset: usize,
}

impl LogLayout {
    pub fn new(surface: Surface) -> Self {
        // Frames and progress bars share the same outer columns.
        let inset = match surface.width {
            0..=31 => 0,
            32..=71 => 1,
            _ => 2,
        };
        Self {
            inner: Surface {
                width: surface.width - 2 * inset,
                ..surface
            },
            inset,
        }
    }

    pub(super) fn panel_content(mut self) -> Self {
        let inset = PanelStyle::default().content_inset(self.inner.width);
        self.inset += inset;
        self.inner.width -= 2 * inset;
        self
    }

    pub fn block(self, body: &str) -> String {
        let margin = " ".repeat(self.inset);
        body.split('\n')
            .map(|line| {
                if line.is_empty() {
                    String::new()
                } else {
                    format!("{margin}{line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn heading(self, title: &str) -> String {
        self.heading_text(&self.inner.markup(title))
    }

    pub(super) fn heading_text(self, title: &str) -> String {
        let s = self.inner;
        let mut row = s.paint(&clip(title, s.width), "bold");
        let space = s.width.saturating_sub(cells(&row) + 2);
        if space > 2 {
            row += &s.paint(&format!("  {}", "─".repeat(space)), EDGE)
        }
        self.block(&row)
    }

    /// Top-level headings share the tab. Inner headings keep their numbers
    /// on the outer margin, with no tab padding or duplicated graphics.
    pub(super) fn outline_heading(
        self,
        level: Heading,
        number: &str,
        title: &str,
        graphics: super::SectionGraphics,
    ) -> String {
        let s = self.inner;
        match level {
            Heading::Chapter => self.tab(&format!("{number}  {title}"), graphics),
            Heading::Section if number.is_empty() => self.tab(title, graphics),
            Heading::Section => {
                self.heading_text(&format!("{}  {title}", s.paint(number, "green")))
            }
            Heading::Subsection => {
                let row = format!("{}  {title}", s.paint(number, MUTED));
                self.block(&clip(&row, s.width))
            }
        }
    }

    fn tab(self, text: &str, graphics: super::SectionGraphics) -> String {
        let s = self.inner;
        let offset = 1 + cells(text);
        let tab_cols = offset + 2;
        if !s.color || tab_cols > s.width || text.contains('\n') {
            return self.heading_text(text);
        }
        if graphics == super::SectionGraphics::Kitty && s.width <= 512 {
            let title = s.paint(text, "bold #b5f1e2");
            let plate = super::section::backplate(s.width, tab_cols);
            return self.block(&format!(" {title}\x1b[{offset}D{plate}\x1b[{offset}C"));
        }

        let mut band = s.paint(&format!(" {text} "), "bold #b5f1e2 on #15313a");
        let rest = s.width - tab_cols;
        if rest > 0 {
            band += &s.paint(&format!(" {}", "─".repeat(rest)), EDGE);
        }
        self.block(&band)
    }

    pub fn compact_banner(self, project: &str, title: &str, description: &str) -> String {
        let s = self.inner;
        let project = s.paint(&s.markup(project), "bold green");
        let title = s.paint(&s.markup(title), "bold");
        let divider = s.paint("  /  ", EDGE);
        let top = if cells(&project) + cells(&title) + 5 > s.width {
            format!("{project}\n{title}")
        } else {
            format!("{project}{divider}{title}")
        };
        let mut rows = vec![s.wrap(&top)];
        if !description.is_empty() {
            let text = s.paint(&s.markup(description), MUTED);
            if !text.contains('\n') && cells(&text) + cells(&top) + 5 <= s.width {
                rows[0] = s.ends(&top, &text)
            } else {
                rows.push(s.wrap(&text))
            }
        }
        rows.push(s.paint(&"─".repeat(s.width), EDGE));
        self.block(&rows.join("\n"))
    }

    pub(super) fn step(self, number: usize, text: &str) -> String {
        let s = self.inner;
        let label = if s.width >= 24 {
            format!("Step {number:02}   ")
        } else {
            format!("{number:02}  ")
        };
        self.prefixed(&s.paint(&label, "bold blue"), &s.markup(text))
    }

    pub fn record(self, time: &str, label: &str, style: &str, body: &str) -> String {
        let s = self.inner;
        let tag = s.paint(&format!("{label:<8}"), style);
        let prefix = if s.width >= 56 {
            format!("{} {tag} ", s.paint(time, "#7f90a5"))
        } else if s.width >= 24 {
            format!("{tag} ")
        } else {
            String::new()
        };
        if prefix.is_empty() {
            return self.block(&s.wrap(&format!("{} {body}", s.paint(label, style))));
        }
        self.prefixed(&prefix, body)
    }

    pub(super) fn prefixed(self, prefix: &str, body: &str) -> String {
        let s = self.inner;
        let offset = cells(prefix);
        if offset >= s.width {
            return self.block(&s.wrap(body));
        }
        let content = Surface {
            width: s.width - offset,
            ..s
        }
        .wrap(body);
        let content = content.replace('\n', &format!("\n{}", " ".repeat(offset)));
        self.block(&format!("{prefix}{content}"))
    }
}
impl Surface {
    pub fn wrap(self, text: &str) -> String {
        let opts = textwrap::Options::new(self.width.max(1))
            .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit);
        text.split('\n')
            .map(|line| {
                if cells(line) <= self.width {
                    line.to_owned()
                } else {
                    // A double-width grapheme can exceed a one-cell viewport
                    // even after wrapping. Clip only the indivisible overflow.
                    textwrap::wrap(line, &opts)
                        .into_iter()
                        .map(|part| {
                            if cells(&part) > self.width {
                                clip(&part, self.width)
                            } else {
                                part.into_owned()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn ends(self, left: &str, right: &str) -> String {
        if cells(right) + 4 > self.width {
            return clip(left, self.width);
        }
        let left = clip(left, self.width - cells(right) - 2);
        format!(
            "{left}{}{right}",
            " ".repeat(self.width.saturating_sub(cells(&left) + cells(right)))
        )
    }
}
