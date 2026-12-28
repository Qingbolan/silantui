use pyo3::{
    PyTraverseError,
    gc::PyVisit,
    prelude::*,
    types::{PyDict, PyTuple},
};
use silantui::*;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

pub type Kw<'a, 'py> = Option<&'a Bound<'py, PyDict>>;
pub fn option<'py, T: FromPyObjectOwned<'py>>(
    kwargs: Kw<'_, 'py>,
    key: &str,
    default: T,
) -> PyResult<T> {
    match kwargs.map(|d| d.get_item(key)).transpose()?.flatten() {
        Some(v) if !v.is_none() => v.extract().map_err(Into::into),
        _ => Ok(default),
    }
}

#[pyclass(module = "silantui._native")]
#[derive(Default)]
pub struct Text(pub String);
#[pymethods]
impl Text {
    #[new]
    #[pyo3(signature=(text="",style=None))]
    fn new(text: &str, style: Option<&str>) -> Self {
        Self(styled().paint(&clean(text), style.unwrap_or_default()))
    }
    #[staticmethod]
    fn from_markup(text: &str) -> Self {
        Self(styled().markup(text))
    }
    #[staticmethod]
    pub fn gradient(text: &str) -> Self {
        Self(styled().shade(text))
    }
    #[staticmethod]
    fn markdown(text: &str) -> Self {
        let text = clean(text);
        let content = tui_markdown::from_str(&text);
        Self(
            content
                .lines
                .into_iter()
                .map(|l| {
                    l.spans
                        .into_iter()
                        .map(|span| {
                            use ratatui::style::Modifier;
                            let m = span.style.add_modifier;
                            let mut styles = vec![];
                            if m.contains(Modifier::BOLD) {
                                styles.push("bold")
                            }
                            if m.contains(Modifier::ITALIC) {
                                styles.push("italic")
                            }
                            if m.contains(Modifier::UNDERLINED) {
                                styles.push("underline")
                            }
                            if span.style.fg.is_some() {
                                styles.push("cyan")
                            }
                            styled().paint(&span.content, &styles.join(" "))
                        })
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    #[pyo3(signature=(text,style=None))]
    fn append(&mut self, text: &Bound<'_, PyAny>, style: Option<&str>) -> PyResult<()> {
        self.0 += &styled().paint(&render(text, styled(), false)?, style.unwrap_or_default());
        Ok(())
    }
    #[getter]
    fn plain(&self) -> String {
        plain(&self.0).into_owned()
    }
    fn __str__(&self) -> String {
        self.plain()
    }
}
fn styled() -> Surface {
    Surface {
        width: 80,
        color: true,
    }
}
fn render(v: &Bound<'_, PyAny>, s: Surface, markup: bool) -> PyResult<String> {
    if let Ok(text) = v.extract::<PyRef<Text>>() {
        return Ok(if s.color {
            text.0.clone()
        } else {
            text.plain()
        });
    }
    if let Ok(table) = v.extract::<PyRef<Table>>() {
        return Ok(table.0.render_in(LogLayout::content(s)));
    }
    if v.hasattr("__terminal__")? {
        return v
            .call_method1("__terminal__", (s.width, s.color))?
            .extract();
    }
    let t = v.str()?.to_string();
    Ok(if markup { s.markup(&t) } else { clean(&t) })
}
#[pyfunction]
fn render_item(value: &Bound<'_, PyAny>, width: usize, color: bool) -> PyResult<String> {
    render(value, Surface { width, color }, true)
}
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn panel(
    value: &Bound<'_, PyAny>,
    width: usize,
    color: bool,
    title: &Bound<'_, PyAny>,
    subtitle: &Bound<'_, PyAny>,
    edge: &str,
    padding: (usize, usize),
    expand: bool,
    square: bool,
) -> PyResult<String> {
    let s = Surface { width, color };
    let body = render(
        value,
        Surface {
            width: width.saturating_sub(2 + 2 * padding.1).max(1),
            color,
        },
        true,
    )?;
    Ok(s.panel(
        &body,
        PanelStyle {
            title: &render(title, s, true)?,
            subtitle: &render(subtitle, s, true)?,
            edge,
            padding,
            expand,
            square,
            center: false,
        },
    ))
}
#[pyfunction]
fn rule(width: usize, color: bool, title: &str, style: &str) -> String {
    let s = Surface { width, color };
    s.rule(&s.markup(title), style, true)
}

#[pyclass(module = "silantui._native")]
pub struct Table(pub LogTable);
#[pymethods]
impl Table {
    #[new]
    #[pyo3(signature=(title=None,**kwargs))]
    fn new(title: Option<&str>, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let mut t = LogTable::new(title.unwrap_or_default());
        t.show_header = option(kwargs, "show_header", true)?;
        t.header_style = option(kwargs, "header_style", t.header_style)?;
        if let Some(kw) = kwargs {
            if let Some(v) = kw.get_item("box")? {
                t.framed = !v.is_none()
            }
            if let Some(v) = kw.get_item("padding")? {
                t.padding = if let Ok((_, h)) = v.extract::<(usize, usize)>() {
                    h
                } else {
                    v.extract()?
                }
            }
        }
        t.expand = option(kwargs, "expand", t.framed)?;
        Ok(Self(t))
    }
    #[staticmethod]
    #[pyo3(signature=(**kwargs))]
    fn grid(kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let mut table = Self::new(None, kwargs)?;
        table.0.framed = false;
        table.0.expand = option(kwargs, "expand", false)?;
        table.0.show_header = false;
        Ok(table)
    }
    #[getter]
    fn title(&self) -> &str {
        &self.0.title
    }
    #[setter]
    fn set_title(&mut self, v: String) {
        self.0.title = v
    }
    #[getter]
    fn show_header(&self) -> bool {
        self.0.show_header
    }
    #[setter]
    fn set_show_header(&mut self, v: bool) {
        self.0.show_header = v
    }
    #[getter]
    fn header_style(&self) -> &str {
        &self.0.header_style
    }
    #[setter]
    fn set_header_style(&mut self, v: String) {
        self.0.header_style = v
    }
    #[getter]
    fn expand(&self) -> bool {
        self.0.expand
    }
    #[setter]
    fn set_expand(&mut self, v: bool) {
        self.0.expand = v
    }
    #[pyo3(signature=(header="",style=None,width=None,justify=""))]
    fn add_column(
        &mut self,
        header: &str,
        style: Option<&str>,
        width: Option<usize>,
        justify: &str,
    ) {
        self.0.columns.push(Column {
            name: header.into(),
            width,
            style: style.unwrap_or_default().into(),
            justify: justify.into(),
        });
    }
    #[pyo3(signature=(*values,style=None))]
    fn add_row(&mut self, values: &Bound<'_, PyTuple>, style: Option<&str>) -> PyResult<()> {
        while self.0.columns.len() < values.len() {
            self.0.columns.push(Column::default())
        }
        let row = values
            .iter()
            .map(|v| Ok(styled().paint(&render(&v, styled(), true)?, style.unwrap_or_default())))
            .collect::<PyResult<_>>()?;
        self.0.rows.push(row);
        Ok(())
    }
}
#[pyclass(module = "silantui._native")]
#[derive(Default)]
pub struct Console {
    file: Option<Py<PyAny>>,
    width: Option<usize>,
    height: Option<usize>,
    force_terminal: Option<bool>,
    pub(crate) region: Mutex<LiveRegion>,
    experiment: AtomicBool,
}
impl Console {
    pub fn check_experiment(&self) -> PyResult<()> {
        if self.experiment.load(Ordering::Acquire) {
            return Err(pyo3::exceptions::PyRuntimeError::new_err(
                "Finish the active experiment first",
            ));
        }
        Ok(())
    }
    pub fn claim_experiment(&self) -> PyResult<()> {
        if self.has_live_output() || self.experiment.swap(true, Ordering::AcqRel) {
            return Err(pyo3::exceptions::PyRuntimeError::new_err(
                "Finish the active view first",
            ));
        }
        Ok(())
    }
    pub fn release_experiment(&self) {
        self.experiment.store(false, Ordering::Release)
    }
    pub fn draw_experiment(
        &self,
        py: Python<'_>,
        frame: &ExperimentFrame,
        finished: bool,
    ) -> PyResult<()> {
        if !finished && !self.is_terminal(py)? {
            return Ok(());
        }
        let surface = self.surface(py)?;
        let height = self.height();
        let text = frame.draw(&mut self.region.lock().unwrap(), surface, height, finished)?;
        self.write(py, &text)
    }
    pub fn has_live_output(&self) -> bool {
        self.region.lock().unwrap().is_active()
    }
    pub fn format(
        &self,
        py: Python<'_>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
        logger: bool,
    ) -> PyResult<String> {
        let surface = self.surface(py)?;
        let layout = if logger {
            LogLayout::new(surface)
        } else {
            LogLayout::content(surface)
        };
        let s = layout.inner;
        let sep = option(kwargs, "sep", " ".to_string())?;
        let end = option(kwargs, "end", "\n".to_string())?;
        let style = option(kwargs, "style", String::new())?;
        let markup = option(kwargs, "markup", true)?;
        let parts = args
            .iter()
            .map(|v| {
                if !logger && let Ok(t) = v.extract::<PyRef<Table>>() {
                    return Ok(t.0.render(s));
                }
                render(&v, s, markup)
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok(layout.block(&s.paint(&parts.join(&sep), &style)) + &end)
    }

    pub fn surface(&self, py: Python<'_>) -> PyResult<Surface> {
        Ok(Surface {
            width: self.width(),
            color: self.is_terminal(py)?
                && (self.force_terminal == Some(true) || std::env::var_os("NO_COLOR").is_none()),
        })
    }
    pub fn write(&self, py: Python<'_>, text: &str) -> PyResult<()> {
        if text.is_empty() {
            return Ok(());
        }
        let file = self.file(py)?;
        file.call_method1("write", (text,))?;
        file.call_method0("flush")?;
        Ok(())
    }
    pub fn emit(&self, py: Python<'_>, text: &str) -> PyResult<()> {
        let out = self.region.lock().unwrap().insert(text);
        self.write(py, &out)
    }
    pub fn progress(&self, py: Python<'_>, state: &ProgressState) -> PyResult<()> {
        let (width, height) = match (self.width, self.height) {
            (Some(w), Some(h)) => (w, h),
            (w, h) => {
                let (cols, rows) = crossterm::terminal::size().unwrap_or((80, 24));
                (w.unwrap_or(cols.into()), h.unwrap_or(rows.into()))
            }
        };
        let height = height.clamp(1, 65535);
        let s = Surface {
            width: width.clamp(1, 65535),
            color: self.force_terminal == Some(true) || std::env::var_os("NO_COLOR").is_none(),
        };
        let out = self.region.lock().unwrap().progress(state, s, height);
        self.write(py, &out)
    }
    pub fn live(&self, py: Python<'_>, text: String) -> PyResult<()> {
        let out = self.region.lock().unwrap().replace(text);
        self.write(py, &out)
    }
}
#[pymethods]
impl Console {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.file)
    }
    fn __clear__(&mut self) {
        self.file = None;
    }
    #[new]
    #[pyo3(signature=(file=None,width=None,height=None,force_terminal=None))]
    fn new(
        file: Option<Py<PyAny>>,
        width: Option<usize>,
        height: Option<usize>,
        force_terminal: Option<bool>,
    ) -> Self {
        Self {
            file,
            width,
            height,
            force_terminal,
            ..Self::default()
        }
    }
    #[getter]
    fn file<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        match &self.file {
            Some(f) => Ok(f.bind(py).clone()),
            None => py.import("sys")?.getattr("stdout"),
        }
    }
    #[getter]
    pub fn is_terminal(&self, py: Python<'_>) -> PyResult<bool> {
        if let Some(b) = self.force_terminal {
            return Ok(b);
        }
        let f = self.file(py)?;
        Ok(f.hasattr("isatty")? && f.call_method0("isatty")?.is_truthy()? && ansi_terminal())
    }
    #[setter]
    fn set_width(&mut self, width: usize) {
        self.width = Some(width)
    }
    #[setter]
    fn set_height(&mut self, height: usize) {
        self.height = Some(height)
    }
    #[getter]
    fn width(&self) -> usize {
        self.width
            .unwrap_or_else(|| crossterm::terminal::size().map_or(80, |s| s.0.into()))
            .clamp(1, 65535)
    }
    #[getter]
    pub fn height(&self) -> usize {
        self.height
            .unwrap_or_else(|| crossterm::terminal::size().map_or(24, |s| s.1.into()))
            .clamp(1, 65535)
    }
    #[getter]
    fn color(&self, py: Python<'_>) -> PyResult<bool> {
        Ok(self.surface(py)?.color)
    }
    #[pyo3(signature=(*args,**kwargs))]
    pub fn print(
        &self,
        py: Python<'_>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.emit(py, &self.format(py, args, kwargs, false)?)
    }
    #[pyo3(signature=(title="",style=EDGE,align="center"))]
    fn rule(&self, py: Python<'_>, title: &str, style: &str, align: &str) -> PyResult<()> {
        let s = self.surface(py)?;
        self.emit(
            py,
            &(s.rule(&s.markup(title), style, align == "center") + "\n"),
        )
    }
    fn clear(&self, py: Python<'_>) -> PyResult<()> {
        if self.is_terminal(py)? {
            self.write(py, "\x1b[2J\x1b[H")?
        }
        Ok(())
    }
    #[pyo3(signature=(prompt=""))]
    fn input(&self, py: Python<'_>, prompt: &str) -> PyResult<String> {
        self.emit(py, &self.surface(py)?.markup(prompt))?;
        py.import("builtins")?.call_method0("input")?.extract()
    }
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(columns, m)?)?;
    m.add_class::<Console>()?;
    m.add_class::<Live>()?;
    m.add_class::<Table>()?;
    m.add_class::<Text>()?;
    m.add_function(wrap_pyfunction!(panel, m)?)?;
    m.add_function(wrap_pyfunction!(rule, m)?)?;
    m.add_function(wrap_pyfunction!(render_item, m)?)
}

#[pyfunction]
fn columns(parts: Vec<String>, widths: Vec<usize>) -> String {
    let columns: Vec<Vec<_>> = parts.iter().map(|p| p.lines().collect()).collect();
    let height = columns.iter().map(Vec::len).max().unwrap_or_default();
    (0..height)
        .map(|i| {
            columns
                .iter()
                .zip(&widths)
                .map(|(lines, w)| {
                    let line = clip(lines.get(i).unwrap_or(&""), *w);
                    let pad = w.saturating_sub(cells(&line));
                    line + &" ".repeat(pad)
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[pyclass(module = "silantui._native")]
struct Live {
    content: Option<Py<PyAny>>,
    console: Py<Console>,
    screen: bool,
    active: bool,
}
#[pymethods]
impl Live {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.console)?;
        visit.call(&self.content)
    }
    fn __clear__(&mut self) {
        self.content = None;
    }
    #[new]
    #[pyo3(signature=(content=None,*,console=None,screen=false))]
    fn new(
        py: Python<'_>,
        content: Option<Py<PyAny>>,
        console: Option<Py<Console>>,
        screen: bool,
    ) -> PyResult<Self> {
        let console = match console {
            Some(c) => c,
            None => Py::new(py, Console::default())?,
        };
        Ok(Self {
            content,
            console,
            screen,
            active: false,
        })
    }
    #[pyo3(signature=(refresh=true))]
    fn start(&mut self, py: Python<'_>, refresh: bool) -> PyResult<()> {
        if self.active {
            return Ok(());
        }
        let c = self.console.borrow(py);
        c.check_experiment()?;
        if self.screen && c.is_terminal(py)? {
            c.write(py, "\x1b[?1049h\x1b[?25l")?
        }
        self.active = true;
        drop(c);
        if refresh && let Err(e) = self.refresh(py) {
            let _ = self.stop(py);
            return Err(e);
        }
        Ok(())
    }
    #[pyo3(signature=(content,refresh=true))]
    fn update(&mut self, py: Python<'_>, content: Py<PyAny>, refresh: bool) -> PyResult<()> {
        self.content = Some(content);
        if refresh {
            self.refresh(py)?
        }
        Ok(())
    }
    fn refresh(&self, py: Python<'_>) -> PyResult<()> {
        let c = self.console.borrow(py);
        if self.active
            && c.is_terminal(py)?
            && let Some(v) = &self.content
        {
            let frame = render(v.bind(py), c.surface(py)?, true)?;
            let frame = frame
                .lines()
                .take(c.height())
                .collect::<Vec<_>>()
                .join("\n");
            if self.screen {
                c.write(py, &format!("\x1b[H{frame}\x1b[J"))?
            } else {
                c.live(py, frame)?
            }
        }
        Ok(())
    }
    fn stop(&mut self, py: Python<'_>) -> PyResult<()> {
        if !self.active {
            return Ok(());
        }
        self.active = false;
        let c = self.console.borrow(py);
        if c.is_terminal(py)? {
            if self.screen {
                return c.write(py, "\x1b[?25h\x1b[?1049l");
            }
            c.live(py, String::new())?;
        }
        if let Some(v) = &self.content {
            c.emit(py, &(render(v.bind(py), c.surface(py)?, true)? + "\n"))?
        }
        Ok(())
    }
    fn __enter__(mut slf: PyRefMut<'_, Self>) -> PyResult<PyRefMut<'_, Self>> {
        let py = slf.py();
        slf.start(py, true)?;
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
}
