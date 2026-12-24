"""Terminal presentation and callbacks for the native grapheme editor."""

from dataclasses import dataclass
import sys
from silantui.terminal import Console, Group, Rule, Text
from .. import _native


@dataclass
class InputState:
    buffer: str = ""
    cursor_pos: int = 0
    prompt: str = "> "
    placeholder: str = "Type your message..."
    max_length: int = 1000


class InputField:
    def __init__(
        self,
        console=None,
        prompt="> ",
        placeholder="Type your message...",
        on_submit=None,
        on_change=None,
    ):
        self.console = console or Console()
        self.state = InputState(prompt=prompt, placeholder=placeholder)
        self.on_submit = on_submit
        self.on_change = on_change
        self.editor = _native.Editor()

    def render(self, status="ready"):
        text = Text(self.state.prompt, style="bold #75d2b6")
        text.append(
            self.state.buffer or self.state.placeholder,
            style="default" if self.state.buffer else "dim",
        )
        if status != "ready":
            text.append(f"  {status}", style="dim")
        return Group(Rule(style="#75d2b6"), text, Rule(style="#75d2b6"))

    def _sync(self):
        changed = self.state.buffer != self.editor.text
        self.state.buffer = self.editor.text
        self.state.cursor_pos = self.editor.cursor
        if changed and self.on_change:
            self.on_change(self.state.buffer)

    def clear(self):
        self.editor.clear()
        self._sync()

    def insert(self, char):
        self.editor.insert(
            char[: max(0, self.state.max_length - len(self.state.buffer))]
        )
        self._sync()

    def _move(self, action):
        self.editor.edit(action)
        self._sync()

    def backspace(self):
        self._move("backspace")

    def delete(self):
        self._move("delete")

    def move_cursor_left(self):
        self._move("left")

    def move_cursor_right(self):
        self._move("right")

    def move_cursor_home(self):
        self._move("home")

    def move_cursor_end(self):
        self._move("end")

    def get_value(self):
        return self.state.buffer

    def read_char(self):
        if not sys.stdin.isatty():
            return None
        kind, text = _native.read_key()
        return text if kind == "text" else kind

    def process_key(self, key):
        key = {
            "\r": "enter",
            "\n": "enter",
            "\x7f": "backspace",
            "\b": "backspace",
            "\x01": "home",
            "\x05": "end",
            "\x03": "interrupt",
            "\x04": "eof",
        }.get(key, key)
        if key == "enter":
            if self.on_submit:
                self.on_submit(self.get_value())
            return True
        if key == "interrupt":
            raise KeyboardInterrupt
        if key == "eof":
            raise EOFError
        if key == "esc":
            self.clear()
        elif key in (
            "left",
            "right",
            "up",
            "down",
            "home",
            "end",
            "backspace",
            "delete",
        ):
            self._move(key)
        elif key:
            self.insert(key)
        return False
