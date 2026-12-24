//! Python protocol adapters. The core owns all formatting, log sinks and task state.
use crate::{
    err,
    terminal::{Console, Kw, Table, Text, option},
};
use pyo3::{
    exceptions::PyKeyError,
    prelude::*,
    types::{PyDict, PyTuple},
};
use silantui::{
    Level, LogFile, ModernLogger, ProgressGroups, ProgressJournal, ProgressState, StreamView,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

#[pyclass(module = "silantui._native", name = "ProgressGroups")]
#[derive(Clone)]
struct Groups(ProgressGroups);
#[pymethods]
impl Groups {
    #[getter]
    fn counts(&self) -> Vec<(String, u64, u64)> {
        self.0.counts()
    }
    #[new]
    #[pyo3(signature=(title,groups,unit="items",metric="Count",label="Group"))]
    fn new(
        title: &str,
        groups: Vec<(String, u64)>,
        unit: &str,
        metric: &str,
        label: &str,
    ) -> PyResult<Self> {
        Ok(Self(
            ProgressGroups::new(title, groups, unit, metric)
                .map_err(err)?
                .with_label(label),
        ))
    }
    #[pyo3(signature=(name,value=1))]
    fn advance(&self, name: &str, value: u64) -> PyResult<()> {
        self.0.advance(name, value).map_err(err)
    }
}
#[derive(FromPyObject)]
enum Description {
    Label(String),
    Groups(Groups),
}

#[pyclass(module = "silantui._native", name = "ModernLogger", subclass)]
struct Logger {
    #[pyo3(get, set)]
    console: Py<Console>,
    core: Mutex<ModernLogger<Vec<u8>>>,
    show_path: bool,
    rich_tracebacks: bool,
}
impl Logger {
    fn core(&self) -> PyResult<MutexGuard<'_, ModernLogger<Vec<u8>>>> {
        self.core.lock().map_err(err)
    }
    fn render(
        &self,
        py: Python<'_>,
        render: impl FnOnce(&mut ModernLogger<Vec<u8>>) -> std::io::Result<()>,
    ) -> PyResult<()> {
        let console = self.console.borrow(py);
        let s = console.surface(py)?;
        // Release the native lock before invoking a Python output stream.
        let frame = {
            let mut log = self.core()?;
            log.width = s.width;
            log.color = s.color;
            let result = render(&mut log);
            let frame = log.take_output();
            result?;
            frame
        };
        console.emit(py, &String::from_utf8(frame).map_err(err)?)
    }
    fn record(
        &self,
        py: Python<'_>,
        level: Level,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Kw<'_, '_>,
        exception: bool,
    ) -> PyResult<()> {
        if level < self.core()?.level {
            return Ok(());
        }
        let mut text = message.str()?.to_string();
        if !args.is_empty() {
            let value = if args.len() == 1 && args.get_item(0)?.is_instance_of::<PyDict>() {
                args.get_item(0)?
            } else {
                args.clone().into_any()
            };
            text = message
                .str()?
                .call_method1("__mod__", (value,))?
                .extract()?;
        }
        let sys = py.import("sys")?;
        if self.show_path {
            let depth: usize = option(kwargs, "stacklevel", 1)?;
            let frame = sys.call_method1("_getframe", (depth.saturating_sub(1),))?;
            let path: PathBuf = frame.getattr("f_code")?.getattr("co_filename")?.extract()?;
            let line = frame.getattr("f_lineno")?;
            text += &format!(
                "  [dim]{}:{line}[/dim]",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
        }
        let exc = kwargs
            .map(|d| d.get_item("exc_info"))
            .transpose()?
            .flatten();
        if exc.as_ref().map_or(Ok(exception), |v| v.is_truthy())? {
            let trace = py.import("traceback")?;
            let lines = match exc {
                Some(tuple) if tuple.is_instance_of::<PyTuple>() => trace
                    .getattr("format_exception")?
                    .call1(tuple.cast::<PyTuple>()?)?
                    .extract::<Vec<String>>()?
                    .concat(),
                _ => trace.call_method0("format_exc")?.extract::<String>()?,
            };
            let lines = lines.trim_end();
            if self.rich_tracebacks {
                let (body, last) = lines.rsplit_once('\n').unwrap_or(("", lines));
                text += &format!("\n[dim]{body}[/dim]\n[bold red]{last}[/bold red]");
            } else {
                text += &format!("\n{lines}")
            }
        }
        if option(kwargs, "stack_info", false)? {
            text += &py
                .import("traceback")?
                .call_method0("format_stack")?
                .extract::<Vec<String>>()?
                .concat();
        }
        self.render(py, |log| log.log(level, &text))
    }
    fn task(&self, py: Python<'_>, state: ProgressState) -> PyResult<TaskProgress> {
        let log = self.core()?;
        Ok(TaskProgress {
            console: self.console.clone_ref(py),
            state,
            journal: ProgressJournal::new(log.file.clone(), &log.name),
            ticker: None,
        })
    }
}
#[pymethods]
impl Logger {
    #[classattr]
    const GRADIENT_START: &str = "#41B883";
    #[classattr]
    const GRADIENT_END: &str = "#6574CD";
    // A subclass may have an arbitrary __init__, including GEM-Bench's worker pool.
    #[new]
    #[pyo3(signature=(*_args,**_kwargs))]
    fn new(
        py: Python<'_>,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        Ok(Self {
            console: Py::new(py, Console::default())?,
            core: Mutex::new(ModernLogger::new(vec![], Level::Info)),
            show_path: false,
            rich_tracebacks: true,
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn _configure(
        &mut self,
        name: String,
        level: &str,
        log_file: Option<PathBuf>,
        show_path: bool,
        rich_tracebacks: bool,
        max_bytes: u64,
        backup_count: usize,
        persist: bool,
    ) -> PyResult<()> {
        use clap::ValueEnum;
        let mut core =
            ModernLogger::new(vec![], Level::from_str(level, true).unwrap_or(Level::Info));
        core.file = match (persist, log_file) {
            (false, _) => None,
            (true, Some(path)) => Some(Arc::new(LogFile::new(path, max_bytes, backup_count)?)),
            (true, None) => LogFile::default_run(max_bytes, backup_count),
        };
        core.name = name;
        self.core = Mutex::new(core);
        self.show_path = show_path;
        self.rich_tracebacks = rich_tracebacks;
        Ok(())
    }
    #[getter]
    fn log_path(&self) -> PyResult<Option<PathBuf>> {
        Ok(self.core()?.file.as_ref().map(|f| f.path().to_owned()))
    }
    fn _restore(&self, path: PathBuf, max_bytes: u64, backup_count: usize) -> PyResult<()> {
        self.core()?
            .restore(LogFile::resume(&path, max_bytes, backup_count)?);
        Ok(())
    }
    #[getter]
    fn current_section(&self) -> PyResult<String> {
        Ok(self.core()?.current_section().into())
    }
    #[getter]
    fn step_number(&self) -> PyResult<usize> {
        Ok(self.core()?.step_number())
    }
    fn resume_progress(&self, py: Python<'_>) -> PyResult<Option<(TaskProgress, usize)>> {
        let pending = self.core()?.file.as_ref().and_then(|f| f.pending());
        pending
            .map(|state| Ok((self.task(py, state)?, 0)))
            .transpose()
    }
    #[getter]
    fn name(&self) -> PyResult<String> {
        Ok(self.core()?.name.clone())
    }
    #[setter]
    fn set_name(&self, name: String) -> PyResult<()> {
        self.core()?.name = name;
        Ok(())
    }
    /// GEM-Bench assigns self.logger.name when it selects the embedding model.
    #[getter]
    fn get_logger(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }
    fn metadata(&self, py: Python<'_>, fields: Vec<(String, String)>) -> PyResult<()> {
        self.render(py, |log| log.metadata(&fields))
    }
    fn _create_gradient_text(&self, text: &str) -> Text {
        Text::gradient(text)
    }
    #[pyo3(signature=(*args,**kwargs))]
    fn print(
        &self,
        py: Python<'_>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let console = self.console.borrow(py);
        let text = console.format(py, args, kwargs)?;
        if let Some(file) = &self.core()?.file {
            file.transcript(&text)?;
        }
        console.emit(py, &text)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn debug(
        &self,
        py: Python<'_>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.record(py, Level::Debug, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn info(
        &self,
        py: Python<'_>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.record(py, Level::Info, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn warning(
        &self,
        py: Python<'_>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.record(py, Level::Warning, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn error(
        &self,
        py: Python<'_>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.record(py, Level::Error, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn critical(
        &self,
        py: Python<'_>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.record(py, Level::Critical, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn exception(
        &self,
        py: Python<'_>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.record(py, Level::Error, message, args, kwargs, true)
    }
    fn highlight(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        self.render(py, |l| l.highlight(message))
    }
    fn success(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        self.render(py, |l| l.success(message))
    }
    fn stage(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        self.render(py, |l| l.stage(message))
    }
    fn section(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        let graphics = if self.console.borrow(py).has_live_output() {
            silantui::SectionGraphics::Text
        } else {
            silantui::SectionGraphics::detect()
        };
        self.render(py, |l| {
            l.section_graphics = graphics;
            l.section(message)
        })
    }
    fn step(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        self.render(py, |l| l.step(message))
    }
    fn error_box(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        self.render(py, |l| l.error_box(message))
    }
    fn gradient_text(&self, py: Python<'_>, message: &str) -> PyResult<()> {
        self.render(py, |l| l.gradient_text(message))
    }
    fn info_panel(&self, py: Python<'_>, title: &str, message: &str) -> PyResult<()> {
        self.render(py, |l| l.info_panel(title, message))
    }
    #[pyo3(signature=(file_path,file_name=None))]
    fn file_saved(
        &self,
        py: Python<'_>,
        file_path: PathBuf,
        file_name: Option<&str>,
    ) -> PyResult<()> {
        self.render(py, |l| l.file_saved(&file_path, file_name))
    }
    #[pyo3(signature=(project_name,title,description,font="slant"))]
    fn banner(
        &self,
        py: Python<'_>,
        project_name: &str,
        title: &str,
        description: &str,
        font: &str,
    ) -> PyResult<()> {
        self.render(py, |l| l.banner(project_name, title, description, font))
    }
    #[pyo3(signature=(title=None))]
    fn table(&self, title: Option<&str>) -> Table {
        Table(silantui::LogTable::report(title.unwrap_or_default()))
    }
    #[pyo3(signature=(total=100,description=Description::Label("Processing".into())),text_signature="($self, total=100, description='Processing')")]
    fn progress(
        &self,
        py: Python<'_>,
        total: u64,
        description: Description,
    ) -> PyResult<(TaskProgress, usize)> {
        let state = match description {
            Description::Label(label) => ProgressState::new(total, &label, false),
            Description::Groups(Groups(groups)) => {
                if total != groups.total() {
                    return Err(err("Group sizes must add up to the task total"));
                }
                let mut task = ProgressState::new(total, &groups.title, false);
                task.groups = Some(groups);
                task
            }
        };
        Ok((self.task(py, state)?, 0))
    }
    #[pyo3(signature=(total=100,description="Processing"))]
    fn tmp_progress(
        &self,
        py: Python<'_>,
        total: u64,
        description: &str,
    ) -> PyResult<(TaskProgress, usize)> {
        Ok((
            self.task(py, ProgressState::new(total, description, true))?,
            0,
        ))
    }
    #[pyo3(signature=(total,description="Processing",transient=false))]
    fn progress_bar(
        &self,
        py: Python<'_>,
        total: u64,
        description: &str,
        transient: bool,
    ) -> PyResult<TaskScope> {
        Ok(TaskScope(Py::new(
            py,
            self.task(py, ProgressState::new(total, description, transient))?,
        )?))
    }
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(title="Streaming",width=None,min_interval_s=0.25,annotated_tags=Some(vec!["product".to_string()]),annotated_inside_tags=None,xml_gray_style="grey62",vue_styles=None))]
    fn stream(
        &self,
        py: Python<'_>,
        title: &str,
        width: Option<usize>,
        min_interval_s: f64,
        annotated_tags: Option<Vec<String>>,
        annotated_inside_tags: Option<Vec<String>>,
        xml_gray_style: &str,
        vue_styles: Option<HashMap<String, String>>,
    ) -> Stream {
        let tags = annotated_tags.unwrap_or_default();
        let view = StreamView {
            title: title.into(),
            inside: annotated_inside_tags.unwrap_or_else(|| tags.clone()),
            tags,
            gray: xml_gray_style.into(),
            styles: vue_styles.unwrap_or_default(),
        };
        Stream {
            console: self.console.clone_ref(py),
            view,
            width,
            min_interval_s,
            last: None,
            text: String::new(),
            elapsed: 0.,
        }
    }
}

#[pyclass(module = "silantui._native", get_all)]
struct Task {
    id: usize,
    completed: u64,
    total: u64,
    finished: bool,
    description: String,
}
#[pyclass(module = "silantui._native", name = "Progress")]
struct TaskProgress {
    console: Py<Console>,
    state: ProgressState,
    ticker: Option<Ticker>,
    journal: ProgressJournal,
}
#[pymethods]
impl TaskProgress {
    #[getter]
    fn groups(&self) -> Option<Groups> {
        self.state.groups.clone().map(Groups)
    }
    fn checkpoint(&mut self) -> PyResult<()> {
        self.journal.update(&self.state, true)?;
        Ok(())
    }
    #[getter]
    fn transient(&self) -> bool {
        self.state.transient
    }
    #[getter]
    fn finished(&self) -> bool {
        self.state.completed >= self.state.total
    }
    #[getter]
    fn tasks(&self) -> Vec<Task> {
        vec![Task {
            id: 0,
            completed: self.state.completed,
            total: self.state.total,
            finished: self.finished(),
            description: self.state.description.clone(),
        }]
    }
    fn __enter__(mut slf: PyRefMut<'_, Self>) -> PyResult<PyRefMut<'_, Self>> {
        let py = slf.py();
        slf.start(py)?;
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
    fn start(&mut self, py: Python<'_>) -> PyResult<()> {
        if self.state.running() || self.state.stopped() {
            return Ok(());
        }
        self.state.start();
        self.checkpoint()?;
        self.refresh(py)?;
        if self.console.borrow(py).is_terminal(py)? {
            self.ticker = Some(Ticker::start(
                self.console.clone_ref(py),
                self.state.clone(),
            )?);
        }
        Ok(())
    }
    fn refresh(&self, py: Python<'_>) -> PyResult<()> {
        let c = self.console.borrow(py);
        if self.state.running() && c.is_terminal(py)? {
            if let Some(t) = &self.ticker {
                t.update(&self.state)
            }
            c.progress(py, &self.state)?
        }
        Ok(())
    }
    fn stop(&mut self, py: Python<'_>) -> PyResult<()> {
        if self.state.stopped() {
            return Ok(());
        }
        self.state.stop();
        if let Some(t) = self.ticker.take() {
            py.detach(move || t.stop());
        }
        self.checkpoint()?;
        let c = self.console.borrow(py);
        if c.is_terminal(py)? {
            return c.progress(py, &self.state);
        }
        if !self.transient() {
            c.emit(py, &(self.state.render(c.surface(py)?) + "\n"))?
        }
        Ok(())
    }
    #[pyo3(signature=(task_id,advance=1))]
    fn advance(&mut self, py: Python<'_>, task_id: usize, advance: u64) -> PyResult<()> {
        self.update(py, task_id, None, Some(advance), None, None, true)
    }
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(task_id,*,completed=None,advance=None,total=None,description=None,refresh=true))]
    fn update(
        &mut self,
        _py: Python<'_>,
        task_id: usize,
        completed: Option<u64>,
        advance: Option<u64>,
        total: Option<u64>,
        description: Option<String>,
        refresh: bool,
    ) -> PyResult<()> {
        if task_id != 0 {
            return Err(PyKeyError::new_err(task_id));
        }
        if self.state.stopped() {
            return Ok(());
        }
        if let Some(total) = total {
            self.state.total = total
        }
        if let Some(d) = description {
            self.state.description = d
        }
        self.state.update(completed, advance.unwrap_or_default());
        if self.state.running() {
            self.journal.update(&self.state, false)?;
        }
        if refresh && let Some(t) = &self.ticker {
            t.update(&self.state);
        }
        Ok(())
    }
}
#[pyclass]
struct TaskScope(Py<TaskProgress>);
#[pymethods]
impl TaskScope {
    fn __enter__(&self, py: Python<'_>) -> PyResult<(Py<TaskProgress>, usize)> {
        self.0.borrow_mut(py).start(py)?;
        Ok((self.0.clone_ref(py), 0))
    }
    fn __exit__(
        &self,
        py: Python<'_>,
        _ty: &Bound<'_, PyAny>,
        _val: &Bound<'_, PyAny>,
        _tb: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.0.borrow_mut(py).stop(py)
    }
}

#[pyclass(module = "silantui._native")]
struct Stream {
    console: Py<Console>,
    view: StreamView,
    width: Option<usize>,
    min_interval_s: f64,
    last: Option<Instant>,
    text: String,
    elapsed: f64,
}
impl Stream {
    fn frame(&self, py: Python<'_>) -> PyResult<String> {
        let mut s = self.console.borrow(py).surface(py)?;
        if let Some(w) = self.width {
            s.width = s.width.min(w)
        }
        Ok(self.view.render(s, &self.text, self.elapsed))
    }
}
#[pymethods]
impl Stream {
    fn __enter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }
    fn __exit__(
        &mut self,
        py: Python<'_>,
        _ty: &Bound<'_, PyAny>,
        _val: &Bound<'_, PyAny>,
        _tb: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let c = self.console.borrow(py);
        if c.is_terminal(py)? {
            c.live(py, String::new())?
        }
        c.emit(py, &(self.frame(py)? + "\n"))
    }
    fn update_text(&mut self, py: Python<'_>, full_text: String, elapsed_s: f64) -> PyResult<()> {
        self.text = full_text;
        self.elapsed = elapsed_s;
        let c = self.console.borrow(py);
        if c.is_terminal(py)?
            && self
                .last
                .is_none_or(|t| t.elapsed().as_secs_f64() >= self.min_interval_s)
        {
            let frame = self.frame(py)?;
            let skip = frame.lines().count().saturating_sub(c.height());
            c.live(py, frame.lines().skip(skip).collect::<Vec<_>>().join("\n"))?;
            self.last = Some(Instant::now());
        }
        Ok(())
    }
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Groups>()?;
    m.add_class::<Logger>()?;
    m.add_class::<TaskProgress>()?;
    m.add_class::<Stream>()
}

// Only a live terminal needs animation. Wait without holding the GIL and stop
// before committing the final line, including on exceptional context exits.
struct Ticker {
    state: Arc<std::sync::Mutex<ProgressState>>,
    cancel: std::sync::mpsc::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}
impl Ticker {
    fn start(console: Py<Console>, initial: ProgressState) -> std::io::Result<Self> {
        use std::sync::mpsc;
        let state = Arc::new(std::sync::Mutex::new(initial));
        let snapshot = state.clone();
        let (cancel, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("silantui-progress".into())
            .spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(ProgressState::REFRESH_INTERVAL)
                {
                    let drawn = Python::try_attach(|py| -> PyResult<bool> {
                        let task = snapshot.lock().unwrap().clone();
                        let c = console.borrow(py);
                        c.progress(py, &task)?;
                        Ok(true)
                    });
                    if !matches!(drawn, Some(Ok(true))) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            state,
            cancel,
            thread,
        })
    }
    fn update(&self, state: &ProgressState) {
        let mut snapshot = self.state.lock().unwrap();
        snapshot.completed = state.completed;
        snapshot.total = state.total;
        snapshot.description.clone_from(&state.description);
    }
    fn stop(self) {
        drop(self.cancel);
        let _ = self.thread.join();
    }
}
