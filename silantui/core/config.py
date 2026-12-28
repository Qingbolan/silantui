"""Python configuration properties backed by the Rust configuration store."""

import json
import os
from pathlib import Path
from .. import _native


class ConfigManager:
    DEFAULT_CONFIG = json.loads(_native.DEFAULT_CONFIG)

    def __init__(self, config_dir=None, config_name="config.json", auto_save=True):
        self.config_dir = Path(config_dir or os.getenv("SILANTUI_HOME") or Path.home() / ".silantui")
        self.config_name = config_name
        self.config_path = self.config_dir / self.config_name
        self._store = _native.Config(self.config_path, auto_save)

    auto_save = property(
        lambda self: self._store.auto_save,
        lambda self, value: setattr(self._store, "auto_save", value),
    )
    config = property(
        lambda self: self._store.data,
        lambda self, value: setattr(self._store, "data", value),
    )

    def save(self):
        self._store.save()

    def get(self, key_path, default=None):
        return self._store.get(key_path, default)

    def set(self, key_path, value):
        self.update({key_path: value})

    def update(self, updates):
        self._store.update(updates)

    def get_api_config(self, provider="openai"):
        return self.get(f"api.{provider}", {})

    def set_api_config(self, provider, api_key=None, base_url=None, default_model=None):
        fields = dict(api_key=api_key, base_url=base_url, default_model=default_model)
        self.update(
            {f"api.{provider}.{k}": v for k, v in fields.items() if v is not None}
        )

    def add_model(self, model):
        models = self.get("models.available", [])
        if model not in models:
            self.set("models.available", [*models, model])

    def set_selected_model(self, model, provider=None):
        self._store.select(model, provider)

    def get_current_model_config(self):
        return self._store.current()

    def reset_to_defaults(self):
        self._store.reset()

    def export_config(self, path):
        self._store.export(path)

    def import_config(self, path):
        self._store.load(path)

    def __repr__(self):
        return f"ConfigManager(config_path={self.config_path})"


_global_config = None


def get_config():
    global _global_config
    if _global_config is None:
        _global_config = ConfigManager()
    return _global_config


def set_config(config):
    global _global_config
    _global_config = config
