//! Python owns Python callbacks. Rust owns transport, files and the terminal.
use pyo3::{
    exceptions::{PyRuntimeError, PyValueError},
    prelude::*,
};
use pythonize::{depythonize, pythonize};
use serde_json::Value;
use silantui::*;
use std::{path::PathBuf, time::Duration};
mod display;
mod logger;
mod terminal;

fn err(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
fn runtime(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(e.to_string())
}

#[pyfunction]
fn run(py: Python<'_>, args: Vec<String>) -> PyResult<u8> {
    py.detach(move || cli::run(args)).map_err(runtime)
}

#[pyfunction]
fn session(py: Python<'_>, id: Option<String>) -> PyResult<Bound<'_, PyAny>> {
    Ok(pythonize(
        py,
        &id.map(ChatSession::new).unwrap_or_default(),
    )?)
}
#[pyfunction]
fn markdown(data: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(depythonize::<ChatSession>(data)?.export_markdown())
}

#[pyclass]
struct Sessions(SessionManager);
#[pymethods]
impl Sessions {
    #[new]
    fn new(path: PathBuf) -> Self {
        Self(SessionManager::new(path))
    }
    fn save(&self, data: &Bound<'_, PyAny>) -> PyResult<PathBuf> {
        self.0.save(&depythonize(data)?).map_err(err)
    }
    fn load<'py>(&self, py: Python<'py>, id: &str) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.load(id).map_err(err)?)?)
    }
    fn list<'py>(&self, py: Python<'py>, limit: Option<usize>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.list_sessions(limit).map_err(err)?)?)
    }
    fn delete(&self, id: &str) -> PyResult<bool> {
        self.0.delete(id).map_err(err)
    }
    fn export(&self, id: &str) -> PyResult<Option<PathBuf>> {
        self.0.export_markdown(id).map_err(err)
    }
}

#[pyclass]
struct Config(ConfigManager);
#[pymethods]
impl Config {
    #[new]
    fn new(path: PathBuf, auto_save: bool) -> PyResult<Self> {
        Ok(Self(ConfigManager::open(path, auto_save).map_err(err)?))
    }
    #[getter]
    fn data<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.data)?)
    }
    #[setter]
    fn set_data(&mut self, data: &Bound<'_, PyAny>) -> PyResult<()> {
        self.0.data = depythonize(data)?;
        Ok(())
    }
    #[getter]
    fn auto_save(&self) -> bool {
        self.0.auto_save
    }
    #[setter]
    fn set_auto_save(&mut self, b: bool) {
        self.0.auto_save = b
    }
    fn get<'py>(
        &self,
        py: Python<'py>,
        key: &str,
        default: Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if let Some(value) = self.0.get(key) {
            Ok(pythonize(py, value)?)
        } else {
            Ok(default)
        }
    }
    fn update(&mut self, updates: &Bound<'_, PyAny>) -> PyResult<()> {
        let updates: serde_json::Map<String, Value> = depythonize(updates)?;
        self.0
            .update(updates.iter().map(|(k, v)| (k.as_str(), v.clone())))
            .map_err(err)
    }
    fn select(&mut self, model: &str, provider: Option<&str>) -> PyResult<()> {
        self.0.set_selected_model(model, provider).map_err(err)
    }
    fn current<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.get_current_model_config())?)
    }
    fn reset(&mut self) -> PyResult<()> {
        self.0.reset_to_defaults().map_err(err)
    }
    fn save(&mut self) -> PyResult<()> {
        self.0.save().map_err(err)
    }
    fn export(&self, path: PathBuf) -> PyResult<()> {
        self.0.export_config(&path).map_err(err)
    }
    fn load(&mut self, path: PathBuf) -> PyResult<()> {
        self.0.import_config(&path).map_err(err)
    }
}

#[pyclass]
struct Catalog(Translator);
#[pymethods]
impl Catalog {
    #[new]
    fn new() -> Self {
        Self(Translator::default())
    }
    #[getter]
    fn language(&self) -> &str {
        self.0.language()
    }
    #[setter]
    fn set_language(&mut self, value: &str) -> PyResult<()> {
        self.0.set_language(value).map_err(err)
    }
    fn get(&self, key: &str) -> String {
        self.0.get(key).to_owned()
    }
    fn add(&mut self, lang: &str, key: &str, value: &str) {
        self.0.add_translation(lang, key, value)
    }
    #[getter]
    fn translations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.translations)?)
    }
    fn save(&self, path: PathBuf) -> PyResult<()> {
        self.0.save_to_file(&path).map_err(err)
    }
    fn load(&mut self, path: PathBuf) -> PyResult<()> {
        self.0.load_from_file(&path).map_err(err)
    }
}

#[pyclass]
struct Profiles(CommandManager);
#[pymethods]
impl Profiles {
    #[new]
    fn new(dir: PathBuf) -> PyResult<Self> {
        Ok(Self(CommandManager::open(dir).map_err(err)?))
    }
    #[getter]
    fn commands<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.commands)?)
    }
    fn save(&mut self, data: &Bound<'_, PyAny>) -> PyResult<()> {
        self.0.commands = depythonize(data)?;
        self.0.save().map_err(err)
    }
    fn add(&mut self, name: &str, data: &Bound<'_, PyAny>) -> PyResult<()> {
        self.0.add_command(name, depythonize(data)?).map_err(err)
    }
    fn remove(&mut self, name: &str) -> PyResult<bool> {
        self.0.remove_command(name).map_err(err)
    }
    fn alias(&mut self, name: &str, target: &str) -> PyResult<()> {
        self.0.add_alias(name, target).map_err(err)
    }
    fn aliases<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0.list_aliases())?)
    }
}

#[pyclass(unsendable)]
struct Registry(CommandRegistry<(), String>);
#[pymethods]
impl Registry {
    #[new]
    fn new() -> Self {
        Self(CommandRegistry::default())
    }
    fn register(&mut self, data: &Bound<'_, PyAny>) -> PyResult<()> {
        let info: CommandInfo = depythonize(data)?;
        let name = info.name.clone();
        let aliases: Vec<_> = info.aliases.iter().map(String::as_str).collect();
        self.0
            .register(
                CommandBuilder::new(&info.name, move |_, _| Ok(name.clone()))
                    .aliases(&aliases)
                    .description(&info.description)
                    .usage(&info.usage)
                    .category(&info.category)
                    .requires_args(info.requires_args),
            )
            .map_err(err)
    }
    fn unregister(&mut self, name: &str) -> bool {
        self.0.unregister(name)
    }
    fn lookup(&self, name: &str) -> Option<String> {
        self.0.get(name).map(|i| i.name.clone())
    }
    fn resolve(&self, name: &str, args: &str) -> PyResult<String> {
        self.0.execute(name, &mut (), args).map_err(err)
    }
}
#[pyclass]
struct Client(AIClient);
#[pymethods]
impl Client {
    #[new]
    fn new(
        key: &str,
        url: Option<String>,
        model: &str,
        max_tokens: u32,
        timeout: f64,
        anthropic: bool,
    ) -> PyResult<Self> {
        let mut client = AIClient::new(
            if anthropic {
                Provider::Anthropic
            } else {
                Provider::Openai
            },
            key,
            model,
        );
        if let Some(url) = url {
            client.base_url = url
        }
        client.max_tokens = max_tokens;
        client.timeout = Duration::try_from_secs_f64(timeout).map_err(err)?;
        Ok(Self(client))
    }
    #[getter]
    fn model(&self) -> &str {
        &self.0.model
    }
    #[setter]
    fn set_model(&mut self, model: String) {
        self.0.model = model
    }
    #[getter]
    fn base_url(&self) -> &str {
        &self.0.base_url
    }
    #[getter]
    fn max_tokens(&self) -> u32 {
        self.0.max_tokens
    }
    #[setter]
    fn set_max_tokens(&mut self, n: u32) {
        self.0.max_tokens = n
    }
    fn chat(
        &self,
        py: Python<'_>,
        messages: &Bound<'_, PyAny>,
        system: Option<String>,
        temperature: f64,
    ) -> PyResult<String> {
        let history: Vec<Message> = depythonize(messages)?;
        py.detach(|| self.0.chat(&history, system.as_deref(), temperature))
            .map_err(runtime)
    }
    fn stream(
        &self,
        py: Python<'_>,
        messages: &Bound<'_, PyAny>,
        system: Option<String>,
        temperature: f64,
    ) -> PyResult<Chunks> {
        let history: Vec<Message> = depythonize(messages)?;
        py.detach(|| self.0.chat_stream(&history, system.as_deref(), temperature))
            .map(|s| Chunks(std::sync::Mutex::new(s)))
            .map_err(runtime)
    }
}
#[pyclass]
struct Chunks(std::sync::Mutex<client::ResponseStream>);
#[pymethods]
impl Chunks {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }
    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<String>> {
        let stream = self.0.get_mut().map_err(runtime)?;
        py.detach(|| stream.next().transpose()).map_err(runtime)
    }
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(run, m)?)?;
    m.add_function(wrap_pyfunction!(crate::session, m)?)?;
    m.add_function(wrap_pyfunction!(markdown, m)?)?;
    m.add_class::<Sessions>()?;
    m.add_class::<Config>()?;
    m.add_class::<Catalog>()?;
    m.add_class::<Profiles>()?;
    m.add_class::<Registry>()?;
    m.add_class::<Client>()?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("DEFAULT_CONFIG", config::DEFAULT_CONFIG)?;
    m.add("PRESETS", config::PRESETS)?;
    m.add(
        "BUILTINS",
        pythonize(m.py(), &app::builtins().list_commands().collect::<Vec<_>>())?,
    )?;
    terminal::register(m)?;
    logger::register(m)?;
    display::register(m)
}
