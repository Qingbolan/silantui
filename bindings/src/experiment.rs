//! Conversions and Python stream ownership for the Rust experiment view.
use crate::terminal::Console;
use pyo3::types::PyDict;
use pyo3::{PyTraverseError, exceptions::PyRuntimeError, gc::PyVisit, prelude::*};
use silantui::{ExperimentSession, ExperimentView, LogFile, Metric};
use std::{io, sync::Arc};

pub fn io_error(error: io::Error) -> PyErr {
    if error.kind() == io::ErrorKind::InvalidInput {
        crate::err(error)
    } else {
        error.into()
    }
}

#[derive(FromPyObject)]
enum Field<'py> {
    Styled(String, Bound<'py, PyAny>, String),
    Plain(String, Bound<'py, PyAny>),
}

fn pairs(fields: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    let pairs = if let Ok(dict) = fields.cast::<PyDict>() {
        dict.items().into_any()
    } else {
        fields.clone()
    };
    pairs
        .extract::<Vec<(String, Bound<'_, PyAny>)>>()?
        .into_iter()
        .map(|(name, value)| Ok((name, value.str()?.to_string())))
        .collect()
}

pub fn metrics(fields: &Bound<'_, PyAny>) -> PyResult<Vec<Metric>> {
    if fields.is_instance_of::<PyDict>() {
        return Ok(pairs(fields)?
            .into_iter()
            .map(|(k, v)| Metric::new(&k, &v, ""))
            .collect());
    }
    fields
        .extract::<Vec<Field<'_>>>()?
        .into_iter()
        .map(|field| {
            let (k, v, style) = match field {
                Field::Plain(k, v) => (k, v, String::new()),
                Field::Styled(k, v, style) => (k, v, style),
            };
            Ok(Metric::new(&k, &v.str()?.to_string(), &style))
        })
        .collect()
}

#[pyclass(module = "silantui._native")]
pub struct Experiment {
    console: Arc<Py<Console>>,
    session: Option<ExperimentSession>,
}
impl Experiment {
    pub fn open(
        py: Python<'_>,
        console: Py<Console>,
        title: &str,
        interactive: bool,
        file: Option<Arc<LogFile>>,
    ) -> PyResult<Self> {
        let terminal = console.borrow(py).is_terminal(py)?;
        let console = Arc::new(console);
        let weak = Arc::downgrade(&console);
        let mut handle = Self {
            console,
            session: None,
        };
        let c = handle.console.borrow(py);
        c.claim_experiment()?;
        let session = ExperimentSession::start(
            ExperimentView::new(title, file),
            terminal,
            interactive,
            move |frame| {
                Python::try_attach(|py| {
                    weak.upgrade().is_some_and(|c| {
                        c.try_borrow(py)
                            .is_ok_and(|c| c.draw_experiment(py, frame, false).is_ok())
                    })
                })
                .unwrap_or(false)
            },
        );
        let session = match session {
            Ok(s) => s,
            Err(e) => {
                c.release_experiment();
                return Err(e.into());
            }
        };
        handle.session = Some(session);
        drop(c);
        if let Err(e) = handle.refresh(py) {
            let _ = handle.stop(py);
            return Err(e);
        }
        Ok(handle)
    }
    fn active(&self) -> PyResult<&ExperimentSession> {
        self.session
            .as_ref()
            .ok_or_else(|| PyRuntimeError::new_err("Experiment closed"))
    }
    fn change(
        &self,
        py: Python<'_>,
        f: impl FnOnce(&mut ExperimentView) -> io::Result<()>,
    ) -> PyResult<()> {
        self.active()?.frame.update(f).map_err(io_error)?;
        self.refresh(py)
    }
}
#[pymethods]
impl Experiment {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(self.console.as_ref())
    }
    fn __enter__(slf: PyRef<'_, Self>) -> PyResult<PyRef<'_, Self>> {
        slf.active()?;
        Ok(slf)
    }
    fn __exit__(
        &mut self,
        py: Python<'_>,
        _ty: &Bound<'_, PyAny>,
        _val: &Bound<'_, PyAny>,
        _tb: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.stop(py)
    }
    fn record(&self, text: &str) -> PyResult<()> {
        self.active()?.frame.update(|v| v.record(text))?;
        Ok(())
    }
    fn style(&self, py: Python<'_>, label: &str, style: &str) -> PyResult<()> {
        self.change(py, |v| v.style(label, style))
    }
    fn metrics(&self, py: Python<'_>, fields: &Bound<'_, PyAny>) -> PyResult<()> {
        let values = metrics(fields)?;
        self.change(py, |v| v.metrics(values))
    }
    #[pyo3(signature=(name,correct,total,fields=None))]
    fn round(
        &self,
        py: Python<'_>,
        name: &str,
        correct: u64,
        total: u64,
        fields: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let fields = fields.map(pairs).transpose()?.unwrap_or_default();
        self.change(py, |v| v.round(name, correct, total, fields))
    }
    #[pyo3(signature=(title,columns,rows,preview=5))]
    fn details(
        &self,
        py: Python<'_>,
        title: &str,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        preview: usize,
    ) -> PyResult<()> {
        self.change(py, |v| v.details(title, columns, rows, preview))
    }
    fn expand(&self, py: Python<'_>, expanded: bool) -> PyResult<()> {
        self.change(py, |v| {
            v.expand(expanded);
            Ok(())
        })
    }
    fn toggle(&self, py: Python<'_>) -> PyResult<()> {
        self.change(py, |v| {
            v.expand(!v.expanded());
            Ok(())
        })
    }
    fn page(&self, py: Python<'_>, delta: i32) -> PyResult<()> {
        self.change(py, |v| {
            v.page(delta);
            Ok(())
        })
    }
    fn refresh(&self, py: Python<'_>) -> PyResult<()> {
        self.console
            .borrow(py)
            .draw_experiment(py, &self.active()?.frame, false)
    }
    fn stop(&mut self, py: Python<'_>) -> PyResult<()> {
        if let Some(session) = self.session.take() {
            let frame = py.detach(move || session.stop());
            let c = self.console.borrow(py);
            let result = c.draw_experiment(py, &frame, true);
            c.release_experiment();
            result?;
        }
        Ok(())
    }
}
impl Drop for Experiment {
    fn drop(&mut self) {
        if self.session.is_some() {
            let _ = Python::try_attach(|py| self.stop(py));
        }
    }
}
