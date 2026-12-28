//! Python stream checks and conversion between option labels and native indices.
use crate::{err, terminal::Console};
use pyo3::{
    exceptions::{PyEOFError, PyInterruptedError, PyKeyboardInterrupt},
    prelude::*,
};
use silantui::{Answer, Question};
use std::io::{self, IsTerminal};

pub fn index(labels: &[String], value: &str) -> PyResult<usize> {
    labels
        .iter()
        .position(|label| label == value)
        .ok_or_else(|| err("Default is not a choice"))
}

pub fn run(
    console: Bound<'_, Console>,
    question: io::Result<Question>,
    hint: &str,
) -> PyResult<Answer> {
    let py = console.py();
    let question = question.map_err(err)?.with_hint(hint);
    let c = console.borrow();
    let input = py.import("sys")?.getattr("stdin")?;
    let terminal = c.is_terminal(py)?
        && io::stdin().is_terminal()
        && input
            .call_method0("isatty")
            .and_then(|r| r.is_truthy())
            .unwrap_or(false)
        && input
            .call_method0("fileno")
            .and_then(|r| r.extract::<i32>())
            .ok()
            == Some(0);
    let result: PyResult<Answer> = question.run(
        terminal,
        |frame| {
            let surface = c.surface(py)?;
            let text = frame.draw(&mut *c.region.lock().map_err(err)?, surface, c.height());
            c.write(py, &text)
        },
        || {
            let event = py.detach(Question::poll);
            py.check_signals()?;
            Ok(event?)
        },
    );
    match result {
        Err(e) if e.is_instance_of::<PyInterruptedError>(py) => {
            Err(PyKeyboardInterrupt::new_err("Question cancelled"))
        }
        Err(e) if e.is_instance_of::<pyo3::exceptions::PyOSError>(py) && !terminal => {
            Err(PyEOFError::new_err(e.to_string()))
        }
        other => other,
    }
}
