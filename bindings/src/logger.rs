//! Python protocol adapters. The core owns all formatting, log sinks and task state.
use crate::{
    err,
    experiment::{self, Experiment},
    prompt,
    terminal::{Console, Kw, Table, Text, option},
};
use pyo3::{
    PyTraverseError,
    exceptions::{PyKeyError, PyTypeError},
    gc::PyVisit,
    prelude::*,
    types::{PyDict, PyTuple, PyType},
};
use silantui::{
    Answer, Level, LogFile, ModernLogger, ProgressGroups, ProgressJournal, ProgressState,
    ProgressTicker, ProgressUpdate, Question, StreamView,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

#[pyclass(module = "silantui._native", name = "ProgressGroups", from_py_object)]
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

#[pyclass(module = "silantui._native", name = "_LoggerBase", subclass)]
struct Logger {
    core: Mutex<ModernLogger<Vec<u8>>>,
    show_path: bool,
    rich_tracebacks: bool,
}
impl Logger {
    fn core(&self) -> PyResult<MutexGuard<'_, ModernLogger<Vec<u8>>>> {
        self.core.lock().map_err(err)
    }
    fn render(
        slf: &Bound<'_, Self>,
        render: impl FnOnce(&mut ModernLogger<Vec<u8>>) -> std::io::Result<()>,
    ) -> PyResult<()> {
        let py = slf.py();
        let console = Self::console(slf)?;
        let console = console.borrow();
        let s = console.surface(py)?;
        // Release the native lock before invoking a Python output stream.
        let frame = {
            let logger = slf.borrow();
            let mut log = logger.core()?;
            log.width = s.width;
            log.color = s.color;
            let result = render(&mut log);
            let frame = log.take_output();
            result.map_err(experiment::io_error)?;
            frame
        };
        console.emit(py, &String::from_utf8(frame).map_err(err)?)
    }
    fn render_heading(
        slf: &Bound<'_, Self>,
        render: impl FnOnce(&mut ModernLogger<Vec<u8>>) -> std::io::Result<()>,
    ) -> PyResult<()> {
        let graphics = if Self::console(slf)?.borrow().has_live_output() {
            silantui::SectionGraphics::Text
        } else {
            silantui::SectionGraphics::detect()
        };
        Self::render(slf, |l| {
            l.section_graphics = graphics;
            render(l)
        })
    }
    fn record(
        slf: &Bound<'_, Self>,
        level: Level,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Kw<'_, '_>,
        exception: bool,
    ) -> PyResult<()> {
        let py = slf.py();
        let logger = slf.borrow();
        if level < logger.core()?.level {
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
        if logger.show_path {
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
            if logger.rich_tracebacks {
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
        Self::render(slf, |log| log.log(level, &text))
    }
    fn task(slf: &Bound<'_, Self>, state: ProgressState) -> PyResult<TaskProgress> {
        let console = Self::console(slf)?.unbind();
        let logger = slf.borrow();
        let log = logger.core()?;
        Ok(TaskProgress {
            console,
            state,
            journal: ProgressJournal::new(log.file.clone(), &log.name),
            ticker: None,
        })
    }
}
#[pyclass]
struct Action {
    logger: Py<Logger>,
    console: Option<Py<Console>>,
    title: String,
    next: Option<String>,
}

#[pymethods]
impl Action {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.logger)?;
        visit.call(&self.console)
    }
    fn __enter__(&mut self, py: Python<'_>) -> PyResult<()> {
        let logger = self.logger.bind(py);
        let target = Logger::console(logger)?;
        let console = target.borrow();
        console.check_experiment()?;
        let surface = console.surface(py)?;
        let live = console.is_terminal(py)?;
        let height = console.height();
        let frame = {
            let owner = logger.borrow();
            let mut log = owner.core()?;
            log.width = surface.width;
            log.color = surface.color;
            let mut region = console.region.lock().map_err(err)?;
            let result =
                log.begin_step(&mut region, &self.title, self.next.as_deref(), live, height);
            let frame = log.take_output();
            result?;
            frame
        };
        self.console = Some(target.clone().unbind());
        if let Err(error) = console.write(py, std::str::from_utf8(&frame).map_err(err)?) {
            let _ = self.close(py, false);
            return Err(error);
        }
        Ok(())
    }

    fn __exit__(
        &mut self,
        py: Python<'_>,
        ty: &Bound<'_, PyAny>,
        _value: &Bound<'_, PyAny>,
        _tb: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let result = self.close(py, ty.is_none());
        if ty.is_none() { result } else { Ok(()) }
    }
}
impl Action {
    fn close(&mut self, py: Python<'_>, success: bool) -> PyResult<()> {
        let target = self
            .console
            .as_ref()
            .ok_or_else(|| err("Step has not started"))?;
        let console = target.borrow(py);
        let frame = {
            let owner = self.logger.borrow(py);
            let mut log = owner.core()?;
            let mut region = console.region.lock().map_err(err)?;
            let result = log.end_step(&mut region, success);
            let frame = log.take_output();
            result?;
            frame
        };
        let result = console.write(py, std::str::from_utf8(&frame).map_err(err)?);
        drop(console);
        self.console = None;
        result
    }
}

#[pymethods]
impl Logger {
    /// Ask a yes/no question. Y or N answers directly. Enter accepts the focus.
    #[pyo3(signature=(question, *, default=None, hint=""))]
    fn confirm(
        slf: &Bound<'_, Self>,
        question: &str,
        default: Option<bool>,
        hint: &str,
    ) -> PyResult<bool> {
        let Answer::Confirm(answer) = prompt::run(
            Self::console(slf)?,
            Question::confirm(question, default),
            hint,
        )?
        else {
            unreachable!()
        };
        Ok(answer)
    }

    /// Read a single line. Blank input accepts an explicit default.
    #[pyo3(signature=(question, *, default=None, hint=""))]
    fn ask(
        slf: &Bound<'_, Self>,
        question: &str,
        default: Option<String>,
        hint: &str,
    ) -> PyResult<String> {
        let Answer::Text(answer) =
            prompt::run(Self::console(slf)?, Question::text(question, default), hint)?
        else {
            unreachable!()
        };
        Ok(answer)
    }

    /// Choose one label with the arrow keys and Enter.
    #[pyo3(signature=(question, choices, *, default=None, hint=""))]
    fn select(
        slf: &Bound<'_, Self>,
        question: &str,
        choices: Vec<String>,
        default: Option<&str>,
        hint: &str,
    ) -> PyResult<String> {
        let default = default.map(|s| prompt::index(&choices, s)).transpose()?;
        let Answer::Selected(i) = prompt::run(
            Self::console(slf)?,
            Question::select(question, choices.clone(), default),
            hint,
        )?
        else {
            unreachable!()
        };
        Ok(choices[i].clone())
    }

    /// Toggle labels with Space and return the selected labels in display order.
    #[pyo3(signature=(question, choices, *, default=None, min_selected=1, max_selected=None, hint=""))]
    fn multiselect(
        slf: &Bound<'_, Self>,
        question: &str,
        choices: Vec<String>,
        default: Option<Vec<String>>,
        min_selected: usize,
        max_selected: Option<usize>,
        hint: &str,
    ) -> PyResult<Vec<String>> {
        let default = default
            .map(|items| {
                items
                    .iter()
                    .map(|s| prompt::index(&choices, s))
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let Answer::Multiple(indices) = prompt::run(
            Self::console(slf)?,
            Question::multiselect(
                question,
                choices.clone(),
                default,
                min_selected,
                max_selected,
            ),
            hint,
        )?
        else {
            unreachable!()
        };
        Ok(indices.into_iter().map(|i| choices[i].clone()).collect())
    }
    // The Python subclass owns the console. This keeps both the instance's
    // type edge and a custom stream's back references visible to CPython.
    #[getter]
    fn console<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, Console>> {
        if let Some(value) = slf.getattr_opt("_silantui_console")? {
            return Ok(value.cast_into()?);
        }
        let console = Bound::new(slf.py(), Console::default())?;
        Self::set_console(slf, &console)?;
        Ok(console)
    }
    #[setter]
    fn set_console(slf: &Bound<'_, Self>, console: &Bound<'_, Console>) -> PyResult<()> {
        slf.setattr("_silantui_console", console)
    }
    #[classattr]
    const GRADIENT_START: &str = "#41B883";
    #[classattr]
    const GRADIENT_END: &str = "#6574CD";
    // A subclass may have an arbitrary __init__, including GEM-Bench's worker pool.
    #[new]
    #[classmethod]
    #[pyo3(signature=(*_args,**_kwargs))]
    fn new(
        cls: &Bound<'_, PyType>,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        // PyO3 allocates extension subclasses without calling object.__new__,
        // which normally enforces ABCMeta's abstract method set.
        if let Some(methods) = cls.getattr_opt("__abstractmethods__")?
            && methods.is_truthy()?
        {
            let mut names = methods
                .try_iter()?
                .map(|item| item?.extract::<String>())
                .collect::<PyResult<Vec<_>>>()?;
            names.sort_unstable();
            let plural = if names.len() == 1 { "" } else { "s" };
            return Err(PyTypeError::new_err(format!(
                "Can't instantiate abstract class {} without an implementation for abstract method{plural} '{}'",
                cls.name()?,
                names.join("', '")
            )));
        }
        Ok(Self {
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
    fn current_chapter(&self) -> PyResult<String> {
        Ok(self.core()?.current_chapter().into())
    }
    #[getter]
    fn current_subsection(&self) -> PyResult<String> {
        Ok(self.core()?.current_subsection().into())
    }
    #[getter]
    fn heading_number(&self) -> PyResult<String> {
        Ok(self.core()?.heading_number())
    }
    #[getter]
    fn current_section(&self) -> PyResult<String> {
        Ok(self.core()?.current_section().into())
    }
    #[getter]
    fn step_number(&self) -> PyResult<usize> {
        Ok(self.core()?.step_number())
    }
    fn resume_progress(slf: &Bound<'_, Self>) -> PyResult<Option<(TaskProgress, usize)>> {
        let pending = slf.borrow().core()?.file.as_ref().and_then(|f| f.pending());
        pending
            .map(|state| Ok((Self::task(slf, state)?, 0)))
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
    #[pyo3(signature=(label,message,style=None))]
    fn label(
        slf: &Bound<'_, Self>,
        label: &str,
        message: &str,
        style: Option<&str>,
    ) -> PyResult<()> {
        Self::render(slf, |log| log.label(label, message, style))
    }
    fn metrics(slf: &Bound<'_, Self>, fields: &Bound<'_, PyAny>) -> PyResult<()> {
        let values = experiment::metrics(fields)?;
        Self::render(slf, |log| log.metrics(&values))
    }
    #[pyo3(signature=(title="Experiment",*,interactive=false))]
    fn experiment(slf: &Bound<'_, Self>, title: &str, interactive: bool) -> PyResult<Experiment> {
        let file = slf.borrow().core()?.file.clone();
        Experiment::open(
            slf.py(),
            Self::console(slf)?.unbind(),
            title,
            interactive,
            file,
        )
    }
    fn metadata(slf: &Bound<'_, Self>, fields: Vec<(String, String)>) -> PyResult<()> {
        Self::render(slf, |log| log.metadata(&fields))
    }
    fn _create_gradient_text(&self, text: &str) -> Text {
        Text::gradient(text)
    }
    #[pyo3(signature=(*args,**kwargs))]
    fn print(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let py = slf.py();
        let console = Self::console(slf)?;
        let console = console.borrow();
        let text = console.format(py, args, kwargs, true)?;
        if let Some(file) = &slf.borrow().core()?.file {
            file.transcript(&text)?;
        }
        console.emit(py, &text)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn debug(
        slf: &Bound<'_, Self>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Self::record(slf, Level::Debug, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn info(
        slf: &Bound<'_, Self>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Self::record(slf, Level::Info, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn warning(
        slf: &Bound<'_, Self>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Self::record(slf, Level::Warning, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn error(
        slf: &Bound<'_, Self>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Self::record(slf, Level::Error, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn critical(
        slf: &Bound<'_, Self>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Self::record(slf, Level::Critical, message, args, kwargs, false)
    }
    #[pyo3(signature=(message,*args,**kwargs))]
    fn exception(
        slf: &Bound<'_, Self>,
        message: &Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Self::record(slf, Level::Error, message, args, kwargs, true)
    }
    fn highlight(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.highlight(message))
    }
    fn success(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.success(message))
    }
    fn stage(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.stage(message))
    }
    /// Start a numbered chapter. The first section inside it is 1.1.
    fn chapter(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render_heading(slf, |l| l.chapter(message))
    }
    /// Advance the third level inside a chapter and section.
    fn subsection(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.subsection(message))
    }
    /// Start a section and restart steps. Numbered after chapter().
    fn section(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render_heading(slf, |l| l.section(message))
    }
    /// Run one action and mark its outcome on context exit.
    #[pyo3(signature=(message, *, next_step=None))]
    fn action(slf: &Bound<'_, Self>, message: String, next_step: Option<String>) -> Action {
        Action {
            logger: slf.clone().unbind(),
            console: None,
            title: message,
            next: next_step,
        }
    }
    fn step(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.step(message))
    }
    fn error_box(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.error_box(message))
    }
    fn gradient_text(slf: &Bound<'_, Self>, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.gradient_text(message))
    }
    fn info_panel(slf: &Bound<'_, Self>, title: &str, message: &str) -> PyResult<()> {
        Self::render(slf, |l| l.info_panel(title, message))
    }
    #[pyo3(signature=(file_path,file_name=None))]
    fn file_saved(
        slf: &Bound<'_, Self>,
        file_path: PathBuf,
        file_name: Option<&str>,
    ) -> PyResult<()> {
        Self::render(slf, |l| l.file_saved(&file_path, file_name))
    }
    #[pyo3(signature=(project_name,title,description,font="slant"))]
    fn banner(
        slf: &Bound<'_, Self>,
        project_name: &str,
        title: &str,
        description: &str,
        font: &str,
    ) -> PyResult<()> {
        Self::render(slf, |l| l.banner(project_name, title, description, font))
    }
    #[pyo3(signature=(title=None))]
    fn table(&self, title: Option<&str>) -> Table {
        Table(silantui::LogTable::report(title.unwrap_or_default()))
    }
    #[pyo3(signature=(total=100,description=Description::Label("Processing".into())),text_signature="($self, total=100, description='Processing')")]
    fn progress(
        slf: &Bound<'_, Self>,
        total: u64,
        description: Description,
    ) -> PyResult<(TaskProgress, usize)> {
        let state = match description {
            Description::Label(label) => ProgressState::new(total, &label, false),
            Description::Groups(Groups(groups)) => {
                ProgressState::grouped(total, groups).map_err(err)?
            }
        };
        Ok((Self::task(slf, state)?, 0))
    }
    #[pyo3(signature=(total=100,description="Processing"))]
    fn tmp_progress(
        slf: &Bound<'_, Self>,
        total: u64,
        description: &str,
    ) -> PyResult<(TaskProgress, usize)> {
        Ok((
            Self::task(slf, ProgressState::new(total, description, true))?,
            0,
        ))
    }
    #[pyo3(signature=(total,description="Processing",transient=false))]
    fn progress_bar(
        slf: &Bound<'_, Self>,
        total: u64,
        description: &str,
        transient: bool,
    ) -> PyResult<TaskScope> {
        Ok(TaskScope(Py::new(
            slf.py(),
            Self::task(slf, ProgressState::new(total, description, transient))?,
        )?))
    }
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(title="Streaming",width=None,min_interval_s=0.25,annotated_tags=Some(vec!["product".to_string()]),annotated_inside_tags=None,xml_gray_style="grey62",vue_styles=None))]
    fn stream(
        slf: &Bound<'_, Self>,
        title: &str,
        width: Option<usize>,
        min_interval_s: f64,
        annotated_tags: Option<Vec<String>>,
        annotated_inside_tags: Option<Vec<String>>,
        xml_gray_style: &str,
        vue_styles: Option<HashMap<String, String>>,
    ) -> PyResult<Stream> {
        Self::console(slf)?.borrow().check_experiment()?;
        let tags = annotated_tags.unwrap_or_default();
        let view = StreamView {
            title: title.into(),
            inside: annotated_inside_tags.unwrap_or_else(|| tags.clone()),
            tags,
            gray: xml_gray_style.into(),
            styles: vue_styles.unwrap_or_default(),
        };
        Ok(Stream {
            console: Self::console(slf)?.unbind(),
            view,
            width,
            min_interval_s,
            last: None,
            text: String::new(),
            elapsed: 0.,
        })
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
    ticker: Option<ProgressTicker>,
    journal: ProgressJournal,
}
#[pymethods]
impl TaskProgress {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.console)
    }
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
        self.console.borrow(py).check_experiment()?;
        self.state.start();
        self.checkpoint()?;
        self.refresh(py)?;
        if self.console.borrow(py).is_terminal(py)? {
            let console = self.console.clone_ref(py);
            self.ticker = Some(ProgressTicker::start(
                self.state.clone(),
                move |snapshot| {
                    Python::try_attach(|py| {
                        let task = snapshot.lock().unwrap().clone();
                        console.borrow(py).progress(py, &task)
                    })
                    .is_some_and(|result| result.is_ok())
                },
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
        let change = ProgressUpdate {
            completed,
            advance: advance.unwrap_or_default(),
            total,
            description,
        };
        let ticker = if refresh { self.ticker.as_ref() } else { None };
        change.apply(&mut self.state, &mut self.journal, ticker)?;
        Ok(())
    }
}
#[pyclass]
struct TaskScope(Py<TaskProgress>);
#[pymethods]
impl TaskScope {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.0)
    }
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
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.console)
    }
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
    // Let CPython own the console slot and traverse the actual subclass type.
    // The abi3-py38 build cannot add a native instance dictionary.
    let py = m.py();
    let namespace = PyDict::new(py);
    namespace.set_item("__module__", m.name()?)?;
    namespace.set_item("__slots__", ("_silantui_console",))?;
    let logger =
        py.get_type::<PyType>()
            .call1(("ModernLogger", (py.get_type::<Logger>(),), namespace))?;
    m.add("ModernLogger", logger)?;
    m.add_class::<TaskProgress>()?;
    m.add_class::<Stream>()
}
