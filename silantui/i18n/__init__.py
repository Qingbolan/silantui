"""The native translation catalog with Python format-string support."""

from .. import _native


class Translator:
    DEFAULT_TRANSLATIONS = _native.Catalog().translations

    def __init__(self, language="en", custom_translations=None):
        self._catalog = _native.Catalog()
        for lang, values in (custom_translations or {}).items():
            self.add_translations(lang, values)
        self.set_language(language)

    def set_language(self, language):
        self._catalog.language = language

    def get_language(self):
        return self._catalog.language

    current_language = property(get_language, set_language)
    translations = property(lambda self: self._catalog.translations)

    def get(self, key, *args, **kwargs):
        text = self._catalog.get(key)
        if args or kwargs:
            try:
                return text.format(*args, **kwargs)
            except (KeyError, IndexError):
                pass
        return text

    __call__ = get

    def add_translation(self, language, key, value):
        self._catalog.add(language, key, value)

    def add_translations(self, language, translations):
        for key, value in translations.items():
            self.add_translation(language, key, value)

    def load_from_file(self, file_path):
        self._catalog.load(file_path)

    def save_to_file(self, file_path):
        self._catalog.save(file_path)

    def get_available_languages(self):
        return list(self.translations)


_global_translator = Translator()
set_language = _global_translator.set_language
get_language = _global_translator.get_language
t = _global_translator.get


def get_translator():
    return _global_translator


__all__ = ["Translator", "get_translator", "set_language", "get_language", "t"]
