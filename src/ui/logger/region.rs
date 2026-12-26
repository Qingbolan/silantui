//! One live region per terminal. Single-line progress scrolls new records above
//! the bar. Grouped progress keeps a bounded activity tail below the counters.
use super::{LogLayout, ProgressState, StepStatus, Surface, step::RunningStep};
use std::collections::VecDeque;

#[derive(Default)]
pub struct LiveRegion {
    pub(super) step: Option<RunningStep>,
    frame: String,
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
        let Some(step) = self.step.as_mut().filter(|step| step.live) else {
            return height;
        };
        step.surface = s;
        step.height = height.max(1);
        let header = LogLayout::new(s).step_line(step.number, &step.title, StepStatus::Running);
        height
            .saturating_sub(header.lines().count() + step.body.lines().count())
            .max(1)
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
    fn erase(&self) -> String {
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
        // With fixed geometry, replace only changed rows. This keeps the activity
        // tail and completed groups still on slower terminals and over SSH.
        if !resized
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
        out
    }
    pub fn insert(&mut self, record: &str) -> String {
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
