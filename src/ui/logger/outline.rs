//! A logger owns one outline. Steps are local to its deepest heading.
use super::{LogLayout, ModernLogger};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};

#[derive(Clone, Copy)]
pub(super) enum Heading {
    Chapter,
    Section,
    Subsection,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Outline {
    // Keep section and step at their original checkpoint keys.
    #[serde(default)]
    chapter: String,
    section: String,
    #[serde(default)]
    subsection: String,
    #[serde(default)]
    indices: [usize; 3],
    pub(super) step: usize,
}

impl Outline {
    pub(super) fn valid(&self) -> bool {
        if self.step == usize::MAX || self.indices.contains(&usize::MAX) {
            return false;
        }
        match self.indices {
            [0, 0, 0] => self.chapter.is_empty() && self.subsection.is_empty(),
            [0, _, _] => false,
            [_, 0, 0] => self.section.is_empty() && self.subsection.is_empty(),
            [_, 0, _] => false,
            [_, _, 0] => self.subsection.is_empty(),
            _ => true,
        }
    }

    fn number(&self) -> String {
        match self.indices {
            [0, _, _] => String::new(),
            [c, 0, _] => c.to_string(),
            [c, s, 0] => format!("{c}.{s}"),
            [c, s, n] => format!("{c}.{s}.{n}"),
        }
    }

    fn next(&self, level: Heading, title: &str) -> io::Result<Self> {
        let mut next = Self::default();
        let [c, s, n] = self.indices;
        let increment = |i: usize| {
            i.checked_add(1)
                .filter(|&v| v != usize::MAX)
                .ok_or_else(|| io::Error::other("Heading counter overflow"))
        };
        match level {
            Heading::Chapter => {
                next.indices = [increment(c)?, 0, 0];
                next.chapter = title.into();
            }
            Heading::Section => {
                if c > 0 {
                    next.indices = [c, increment(s)?, 0];
                    next.chapter.clone_from(&self.chapter);
                }
                next.section = title.into();
            }
            Heading::Subsection => {
                if s == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Start a chapter and section before a subsection",
                    ));
                }
                next.indices = [c, s, increment(n)?];
                next.chapter.clone_from(&self.chapter);
                next.section.clone_from(&self.section);
                next.subsection = title.into();
            }
        }
        Ok(next)
    }

    pub(super) fn has_heading(&self) -> bool {
        self.indices[0] > 0 || !self.section.is_empty()
    }
}

impl<W: Write> ModernLogger<W> {
    pub fn current_chapter(&self) -> &str {
        &self.outline.chapter
    }
    pub fn current_section(&self) -> &str {
        &self.outline.section
    }
    pub fn current_subsection(&self) -> &str {
        &self.outline.subsection
    }
    /// Dotted heading path, or an empty string for a flat run.
    pub fn heading_number(&self) -> String {
        self.outline.number()
    }
    pub fn step_number(&self) -> usize {
        self.outline.step
    }

    /// Begin a numbered chapter, resetting its descendants.
    pub fn chapter(&mut self, title: &str) -> io::Result<()> {
        self.heading(Heading::Chapter, title)
    }
    /// A standalone section remains unnumbered until the first chapter.
    pub fn section(&mut self, title: &str) -> io::Result<()> {
        self.heading(Heading::Section, title)
    }
    pub fn subsection(&mut self, title: &str) -> io::Result<()> {
        self.heading(Heading::Subsection, title)
    }

    fn heading(&mut self, level: Heading, title: &str) -> io::Result<()> {
        if self.in_step {
            return Err(io::Error::other(
                "Finish the running step before changing headings",
            ));
        }
        let next = self.outline.next(level, title)?;
        let layout = LogLayout::new(self.surface());
        let number = next.number();
        let title = layout.inner.markup(title);
        let row = layout.outline_heading(level, &number, &title, self.section_graphics);
        if let Some(file) = &self.file {
            let prefix = if number.is_empty() {
                String::new()
            } else {
                format!("{number}  ")
            };
            file.transcript(&format!("{prefix}{title}\n"))?;
        }
        // A single gap separates sibling blocks. Keep a section and its
        // first subsection together; reserve_step spaces the first action.
        let separate = match level {
            Heading::Chapter => self.outline.has_heading() || self.outline.step > 0,
            Heading::Section => !number.is_empty(),
            Heading::Subsection => self.outline.step > 0 || self.outline.indices[2] > 0,
        };
        if separate {
            writeln!(self.output)?;
        }
        writeln!(self.output, "{row}")?;
        self.outline = next;
        self.save_outline()
    }
}
