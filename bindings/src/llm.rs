use super::{Chunks, err, runtime};
use clap::ValueEnum;
use pyo3::prelude::*;
use silantui::{Llm, ModelOptions, Provider};

#[pyclass(frozen)]
pub struct Model(Llm);

#[pymethods]
impl Model {
    #[new]
    #[pyo3(signature=(profile=None, *, model=None, system=None, user=None, base_url=None, token=None, provider=None))]
    fn new(
        profile: Option<&str>,
        model: Option<String>,
        system: Option<String>,
        user: Option<String>,
        base_url: Option<String>,
        token: Option<String>,
        provider: Option<&str>,
    ) -> PyResult<Self> {
        let provider = provider
            .map(|name| Provider::from_str(name, true).map_err(err))
            .transpose()?;
        let options = ModelOptions {
            model,
            system,
            user,
            base_url,
            token,
            provider,
        };
        Llm::load(profile, options).map(Self).map_err(err)
    }
    #[staticmethod]
    #[pyo3(signature=(model, *, user=None, base_url=None, provider="openai", token_env=None))]
    fn configure(
        model: String,
        user: Option<String>,
        base_url: Option<String>,
        provider: &str,
        token_env: Option<String>,
    ) -> PyResult<()> {
        ModelOptions {
            model: Some(model),
            user,
            base_url,
            provider: Some(Provider::from_str(provider, true).map_err(err)?),
            ..Default::default()
        }
        .save(token_env)
        .map_err(err)
    }
    #[getter]
    fn model(&self) -> &str {
        self.0.model()
    }
    #[getter]
    fn base_url(&self) -> &str {
        self.0.base_url()
    }
    #[getter]
    fn user(&self) -> Option<&str> {
        self.0.user()
    }
    fn with_model(&self, model: &str) -> PyResult<Self> {
        self.0.with_model(model).map(Self).map_err(err)
    }
    fn submit(&self, py: Python<'_>, prompt: &str) -> PyResult<String> {
        py.detach(|| self.0.submit(prompt)).map_err(runtime)
    }
    fn stream(&self, py: Python<'_>, prompt: &str) -> PyResult<Chunks> {
        py.detach(|| self.0.stream(prompt))
            .map(|s| Chunks(std::sync::Mutex::new(s)))
            .map_err(runtime)
    }
}
