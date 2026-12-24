use crate::session::{atomic_write, timestamp};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_CONFIG: &str = include_str!("../resources/config.json");
pub const TRANSLATIONS: &str = include_str!("../resources/translations.json");
pub const PRESETS: &str = include_str!("../resources/presets.json");

fn merge(base: &mut Value, overlay: Value) {
    if let (Value::Object(left), Value::Object(right)) = (&mut *base, &overlay) {
        for (key, value) in right {
            merge(left.entry(key).or_insert(Value::Null), value.clone())
        }
    } else {
        *base = overlay
    }
}

pub struct ConfigManager {
    pub path: PathBuf,
    pub auto_save: bool,
    pub data: Value,
}
impl ConfigManager {
    pub fn defaults() -> Value {
        let mut data: Value = serde_json::from_str(DEFAULT_CONFIG).unwrap();
        data["metadata"]["created_at"] = json!(timestamp());
        data
    }
    pub fn open(path: impl Into<PathBuf>, auto_save: bool) -> Result<Self> {
        let path = path.into();
        let mut config = Self {
            path,
            auto_save,
            data: Self::defaults(),
        };
        if config.path.try_exists()? {
            config.data = Self::read(&config.path)?
        } else if auto_save {
            config.save()?
        }
        Ok(config)
    }
    fn read(path: &Path) -> Result<Value> {
        let mut data = Self::defaults();
        let incoming: Value = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(incoming.is_object(), "Expected a JSON object");
        merge(&mut data, incoming);
        Ok(data)
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        key.split('.').try_fold(&self.data, |obj, k| obj.get(k))
    }
    pub fn set(&mut self, key: &str, value: impl Into<Value>) -> Result<()> {
        self.update([(key, value.into())])
    }
    pub fn update<'a>(&mut self, pairs: impl IntoIterator<Item = (&'a str, Value)>) -> Result<()> {
        let mut data = self.data.clone();
        for (key, v) in pairs {
            let mut node = &mut data;
            for part in key.split('.') {
                ensure!(
                    !part.is_empty() && (node.is_null() || node.is_object()),
                    "Invalid key {key}"
                );
                node = &mut node[part];
            }
            *node = v;
        }
        self.replace(data, self.auto_save)
    }
    fn replace(&mut self, mut data: Value, save: bool) -> Result<()> {
        ensure!(data["metadata"].is_object(), "Expected metadata object");
        if save {
            data["metadata"]["updated_at"] = json!(timestamp());
            atomic_write(&self.path, &serde_json::to_vec_pretty(&data)?)?;
        }
        self.data = data;
        Ok(())
    }
    pub fn save(&mut self) -> Result<()> {
        self.replace(self.data.clone(), true)
    }
    pub fn reset_to_defaults(&mut self) -> Result<()> {
        self.replace(Self::defaults(), true)
    }
    pub fn import_config(&mut self, path: &Path) -> Result<()> {
        self.replace(Self::read(path)?, self.auto_save)
    }
    pub fn export_config(&self, path: &Path) -> Result<()> {
        atomic_write(path, &serde_json::to_vec_pretty(&self.data)?)
    }
    pub fn set_selected_model(&mut self, model: &str, provider: Option<&str>) -> Result<()> {
        let lower = model.to_lowercase();
        let provider = provider.unwrap_or(if lower.contains("claude") {
            "anthropic"
        } else if lower.contains("gpt") || lower.contains("openai") {
            "openai"
        } else {
            "custom"
        });
        self.update([
            ("models.selected", json!(model)),
            ("models.provider", json!(provider)),
        ])
    }
    pub fn get_current_model_config(&self) -> Value {
        let provider = &self.data["models"]["provider"];
        let api = &self.data["api"][provider.as_str().unwrap_or("custom")];
        json!({"provider":provider,"model":self.data["models"]["selected"],"base_url":api["base_url"].as_str().unwrap_or(""),"api_key":api["api_key"].as_str().unwrap_or("")})
    }
}

type Catalog = BTreeMap<String, BTreeMap<String, String>>;
#[derive(Clone)]
pub struct Translator {
    language: String,
    pub translations: Catalog,
}
impl Default for Translator {
    fn default() -> Self {
        Self {
            language: "en".into(),
            translations: serde_json::from_str(TRANSLATIONS).unwrap(),
        }
    }
}
impl Translator {
    pub fn language(&self) -> &str {
        &self.language
    }
    pub fn set_language(&mut self, lang: &str) -> Result<()> {
        ensure!(
            self.translations.contains_key(lang),
            "Unsupported language {lang}"
        );
        self.language = lang.into();
        Ok(())
    }
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        [&*self.language, "en"]
            .iter()
            .find_map(|lang| self.translations.get(*lang)?.get(key))
            .map_or(key, String::as_str)
    }
    pub fn format(&self, key: &str, args: &[&str]) -> String {
        args.iter()
            .enumerate()
            .fold(self.get(key).to_owned(), |s, (i, arg)| {
                s.replace(&format!("{{{i}}}"), arg)
            })
    }
    pub fn add_translation(&mut self, lang: &str, key: &str, text: &str) {
        self.translations
            .entry(lang.into())
            .or_default()
            .insert(key.into(), text.into());
    }
    pub fn load_from_file(&mut self, path: &Path) -> Result<()> {
        for (lang, entries) in serde_json::from_slice::<Catalog>(&fs::read(path)?)? {
            self.translations.entry(lang).or_default().extend(entries);
        }
        Ok(())
    }
    pub fn save_to_file(&self, path: &Path) -> Result<()> {
        atomic_write(path, &serde_json::to_vec_pretty(&self.translations)?)
    }
}
