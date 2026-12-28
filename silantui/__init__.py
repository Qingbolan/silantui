"""SilanTUI · Rust terminal toolkit and Python bindings."""

from importlib import import_module

from ._native import __version__ as __version__
from .logging.modern import ModernLogger as ModernLogger

__author__ = "Silan Hu"
__author_email__ = "contact@silan.tech"
__url__ = "https://silan.tech"
__license__ = "MIT"

# Batch jobs can use the native logger without importing the interactive UI.
_EXPORTS = {
    "ChatSession": ".core.session",
    "SessionManager": ".core.session",
    "ChatUI": ".ui.chat_ui",
    "CommandManager": ".core.command_manager",
    "CommandRegistry": ".core.command_system",
    "CommandInfo": ".core.command_system",
    "CommandBuilder": ".core.command_system",
    "quick_command": ".core.command_system",
    "register_builtin_commands": ".core.command_system",
    "UIBuilder": ".ui.builder",
    "UITheme": ".ui.builder",
    "QuickUI": ".ui.builder",
    "PanelBuilder": ".ui.builder",
    "TableBuilder": ".ui.builder",
    "LayoutBuilder": ".ui.builder",
    "MenuBuilder": ".ui.builder",
    "FormBuilder": ".ui.builder",
    "ChatDisplay": ".ui.chat_display",
    "LiveChatDisplay": ".ui.chat_display",
    "LLM": ".integrations.llm",
    "AIClient": ".integrations.AIClient",
    "PRESET_CONFIGS": ".integrations.AIClient",
    "get_preset_config": ".integrations.AIClient",
}
__all__ = ["ModernLogger", *_EXPORTS]


def __getattr__(name):
    if name not in _EXPORTS:
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
    value = getattr(import_module(_EXPORTS[name], __name__), name)
    globals()[name] = value
    return value


def __dir__():
    return sorted(set(globals()) | set(__all__))
