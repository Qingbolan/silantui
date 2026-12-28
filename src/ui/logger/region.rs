//! One live region per terminal. Single-line progress scrolls new records above
//! the bar. Grouped progress keeps a bounded activity tail below the counters.
use super::{LogLayout, ProgressState, StepStatus, Surface, step::RunningStep};
use std::collections::VecDeque;

#[derive(Default)]
pub struct LiveRegion {
    pub(super) step: Option<RunningStep>,
    frame: String,
    prompt: Option<Box<LiveRegion>>,
    prompt_row: usize,
    activity: VecDeque<String>,
    capacity: usize,
    size: Option<(usize, usize)>,
}
impl LiveRegion {
    /// Share live geometry, the activity tail and final erase across bindings.
    pub fn progress(&mut self, state: &ProgressState, s: Surface, height: usize) -> String {
        let height = self.view_height(s, height);
        let mut frame = state.render_in(s, height);
        let remaining = height.saturating_sub(frame.lines().count() + 2);
        let tail = if state.groups.is_some() && remaining >= 2 && frame.contains('\n') {
            frame += &format!("\n\n{}", LogLayout::new(s).heading("Activity"));
            remaining.min(6)
        } else {
            0
        };
        if state.stopped() {
            self.finish(if state.transient {
                String::new()
            } else {
                frame
            })
        } else {
            self.resize(s.width, height, frame, tail)
        }
    }
    pub fn is_active(&self) -> bool {
        self.step
            .as_ref()
            .map_or(!self.frame.is_empty(), |step| step.viewing)
    }
    pub(super) fn view_height(&mut self, s: Surface, height: usize) -> usize {
        height.saturating_sub(self.view_offset(s, height)).max(1)
    }
    pub(super) fn view_offset(&mut self, s: Surface, height: usize) -> usize {
        let Some(step) = self.step.as_mut().filter(|step| step.live) else {
            return 0;
        };
        step.surface = s;
        step.height = height.max(1);
        let header = LogLayout::new(s).step_line(step.number, &step.title, StepStatus::Running);
        header.lines().count() + step.body.lines().count()
    }
    // Keep the header in the same diff as the live body. Long completed
    // views scroll into history rather than growing a per-action transcript.
    fn draw_step(&mut self, view: &str, capacity: usize) -> String {
        let step = self.step.as_mut().unwrap();
        let mut history = String::new();
        if !step.body.is_empty()
            && step.body.lines().count() + view.lines().count() + 1 > step.height
        {
            history = std::mem::take(&mut step.body);
            history.push('\n');
        }
        let mut frame = step.compose(StepStatus::Running, view, capacity);
        if frame.lines().count() > step.height {
            frame = frame
                .lines()
                .take(step.height)
                .collect::<Vec<_>>()
                .join("\n");
        }
        let size = (step.surface.width, step.height);
        let changed = self.size.replace(size) != Some(size);
        if !history.is_empty() {
            let mut out = self.erase();
            self.frame.clear();
            out += &history;
            return out + &self.redraw(frame, capacity, true);
        }
        self.redraw(frame, capacity, changed)
    }
    // Keep the live model hot while a foreground dialog owns the visible rows.
    pub(super) fn show_prompt(
        &mut self,
        s: Surface,
        height: usize,
        draw: impl FnOnce(usize) -> String,
    ) -> String {
        let mut header = self
            .frame
            .lines()
            .next()
            .filter(|_| height >= 8)
            .map(|line| super::clip(line, s.width) + if height >= 10 { "\n\n" } else { "\n" })
            .unwrap_or_default();
        self.prompt_row = header.matches('\n').count();
        let room = height.saturating_sub(self.prompt_row);
        header += &draw(room);
        let prefix = if self.prompt.is_none() {
            self.erase() + "\x1b[?25l\x1b[?2004h"
        } else {
            String::new()
        };
        prefix
            + &self
                .prompt
                .get_or_insert_with(Default::default)
                .resize(s.width, height, header, 0)
    }
    // Idle ticks replace only the title. Keep the editor, rows and validation
    // message as rendered, even on long input lines and large option lists.
    pub(super) fn tick_prompt(
        &mut self,
        s: Surface,
        height: usize,
        header: impl FnOnce(usize) -> Option<String>,
    ) -> String {
        let Some(front) = self.prompt.as_mut() else {
            return String::new();
        };
        if !s.color || front.size != Some((s.width, height)) {
            return String::new();
        }
        let Some(line) = header(height.saturating_sub(self.prompt_row)) else {
            return String::new();
        };
        let line = LogLayout::new(s).block(&line);
        front.update_line(self.prompt_row, &line)
    }

    pub(super) fn tick_view(&mut self, row: usize, line: &str) -> String {
        if self.prompt.is_some() || !self.is_active() {
            return String::new();
        }
        self.update_line(row, line)
    }

    fn update_line(&mut self, row: usize, line: &str) -> String {
        let offset = self
            .frame
            .split_inclusive('\n')
            .take(row)
            .map(str::len)
            .sum::<usize>();
        let Some(old) = self.frame[offset..].lines().next() else {
            return String::new();
        };
        if old == line {
            return String::new();
        }
        let bottom = self.frame[offset..].matches('\n').count() + self.activity.len();
        self.frame.replace_range(offset..offset + old.len(), line);
        if bottom == 0 {
            format!("\r{line}\x1b[K")
        } else {
            format!("\r\x1b[{bottom}A{line}\x1b[K\r\x1b[{bottom}B")
        }
    }

    pub(super) fn close_prompt(&mut self, receipt: &str) -> String {
        let Some(front) = self.prompt.take() else {
            return String::new();
        };
        let mut out = front.erase() + "\x1b[?2004l\x1b[?25h";
        out += &self.output();
        out + &self.insert(receipt)
    }
    fn erase(&self) -> String {
        if let Some(front) = &self.prompt {
            return front.erase();
        }
        let mut n = self.frame.matches('\n').count() + self.activity.len();
        if let Some((_, height)) = self.size {
            n = n.min(height.saturating_sub(1));
        }
        if self.frame.is_empty() {
            String::new()
        } else if n == 0 {
            "\r\x1b[2K".into()
        } else {
            format!("\r\x1b[{n}A\x1b[J")
        }
    }
    fn output(&self) -> String {
        if let Some(front) = &self.prompt {
            return front.output();
        }
        let mut value = self.frame.clone();
        for line in &self.activity {
            value.push('\n');
            if let Some((width, _)) = self.size {
                value.push_str(&super::clip(line, width));
            } else {
                value.push_str(line)
            }
        }
        value
    }
    pub fn replace(&mut self, frame: String) -> String {
        self.refresh(frame, 0)
    }
    pub fn refresh(&mut self, frame: String, capacity: usize) -> String {
        if let Some(step) = self.step.as_mut().filter(|step| step.live) {
            step.viewing = !frame.is_empty();
            return self.draw_step(&frame, capacity);
        }
        self.redraw(frame, capacity, false)
    }
    pub fn resize(
        &mut self,
        width: usize,
        height: usize,
        frame: String,
        capacity: usize,
    ) -> String {
        if let Some(step) = self.step.as_mut().filter(|step| step.live) {
            step.viewing = true;
            return self.draw_step(&frame, capacity);
        }
        let changed = self.size.replace((width, height)) != Some((width, height));
        self.redraw(frame, capacity, changed)
    }
    fn redraw(&mut self, frame: String, capacity: usize, resized: bool) -> String {
        if !resized && self.frame == frame && self.capacity == capacity {
            return String::new();
        }
        if self.prompt.is_some() && self.activity.len() <= capacity && !self.frame.is_empty() {
            self.frame = frame;
            self.capacity = capacity;
            return String::new();
        }
        // With fixed geometry, replace only changed rows. This keeps the activity
        // tail and completed groups still on slower terminals and over SSH.
        if self.prompt.is_none()
            && !resized
            && (capacity > 0 || (self.size.is_some() && self.frame.contains('\n')))
            && self.capacity == capacity
            && self.frame.lines().count() == frame.lines().count()
        {
            let bottom = self.frame.matches('\n').count() + self.activity.len();
            let mut current = bottom;
            let mut delta = String::new();
            for (i, (old, new)) in self.frame.split('\n').zip(frame.split('\n')).enumerate() {
                if old == new {
                    continue;
                }
                delta.push('\r');
                if current > i {
                    delta += &format!("\x1b[{}A", current - i)
                }
                if current < i {
                    delta += &format!("\x1b[{}B", i - current)
                }
                delta += new;
                delta += "\x1b[K";
                current = i;
            }
            if current < bottom {
                delta += &format!("\r\x1b[{}B", bottom - current)
            }
            self.frame = frame;
            return delta;
        }
        let mut out = self.erase();
        self.capacity = capacity;
        self.frame = frame;
        self.drain(&mut out);
        out + &self.output()
    }
    fn drain(&mut self, out: &mut String) {
        while self.activity.len() > self.capacity {
            let line = self.activity.pop_front().unwrap();
            if let Some((width, _)) = self.size
                && super::cells(&line) > width
            {
                out.push_str(&super::Surface { width, color: true }.wrap(&line));
            } else {
                out.push_str(&line);
            }
            out.push('\n')
        }
    }
    pub fn finish(&mut self, frame: String) -> String {
        if let Some(step) = self.step.as_mut().filter(|step| step.live) {
            step.viewing = false;
            step.append(&frame);
            if !self.activity.is_empty() {
                let clear = self.erase();
                self.frame.clear();
                let step = self.step.as_mut().unwrap();
                for line in self.activity.drain(..) {
                    step.append(&line);
                }
                return clear + &self.draw_step("", 0);
            }
            return self.draw_step("", 0);
        }
        let mut out = self.erase();
        if !frame.is_empty() {
            out += &frame;
            out.push('\n')
        }
        self.capacity = 0;
        self.drain(&mut out);
        self.frame.clear();
        self.size = None;
        out + &self.output()
    }
    pub fn insert(&mut self, record: &str) -> String {
        if let Some(front) = &mut self.prompt {
            return front.insert(record);
        }
        if self.frame.is_empty() {
            return record.into();
        }
        if let Some(step) = self.step.as_mut().filter(|step| step.live && !step.viewing) {
            step.append(record.strip_suffix('\n').unwrap_or(record));
            return self.draw_step("", 0);
        }
        if self.capacity >= self.activity.len() + record.lines().count() {
            let mut out = String::new();
            for line in record.lines() {
                self.activity.push_back(line.to_owned());
                out += "\n";
                out += line;
            }
            return out;
        }
        let mut out = self.erase();
        self.activity.extend(record.lines().map(str::to_owned));
        self.drain(&mut out);
        out + &self.output()
    }
}
