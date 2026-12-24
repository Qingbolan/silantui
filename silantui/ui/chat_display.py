"""Expose Ratatui frames as native terminal text for embedding in Python layouts."""

from contextlib import contextmanager
from dataclasses import dataclass
import time
from typing import Optional

from silantui.terminal import Console, Group, Live, Markdown, Panel, Text
from .. import _native
from ..i18n import get_translator
from .input_box import InputBox
from .input_field import InputField


@dataclass
class ChatMsg:
    role: str
    content: str
    duration: Optional[float] = None


class ChatDisplay:
    def __init__(
        self,
        console=None,
        role=None,
        mode="chat",
        *,
        left_label=None,
        tips=None,
        footer_offset=1,
        input_reserved_lines=1,
    ):
        self.console = console or Console()
        self.role, self.mode = role, mode
        self.input_box = InputBox(
            left_label=left_label or mode,
            tips=tips or "Type / for commands",
            footer_offset=footer_offset,
        )
        self.input_reserved_lines = input_reserved_lines
        self.input_field = InputField(console=self.console)
        self._display = _native.Display()
        self._editing = False
        self._durations = {}
        self.current_streaming_start_time = None
        self.live = None
        self.status = "ready"
        self._notice = None

    @property
    def messages(self):
        return [dict(role=r, content=c) for r, c in self._display.messages]

    @property
    def current_streaming(self):
        return self._display.partial

    @property
    def layout(self):
        box = self.input_box
        frame = self._display.render(
            self.console.width,
            self.console.height,
            get_translator()._catalog,
            self.role or "SilanTUI",
            box.left_label,
            box.tips,
            self.input_field.editor,
            self.input_reserved_lines,
            box.footer_offset,
            self._notice,
            self._editing,
        )
        return frame

    def add_user_message(self, content):
        self._display.user(content)
        self._notice = None
        self.refresh()

    def start_assistant_message(self):
        self._display.start()
        self.current_streaming_start_time = time.monotonic()
        self.status = "typing"
        self.refresh()

    def append_streaming(self, chunk):
        self._display.append(chunk)
        self.refresh()

    def finish_assistant_message(self):
        if self.current_streaming_start_time and self.current_streaming:
            self._durations[len(self._display.messages)] = (
                time.monotonic() - self.current_streaming_start_time
            )
        self._display.end()
        self.current_streaming_start_time = None
        self.status = "ready"
        self.refresh()

    def clear_messages(self):
        self._display.clear()
        self._durations.clear()
        self.status = "ready"
        self._notice = self.current_streaming_start_time = None
        self.refresh()

    def render_message(self, role, content, streaming=False):
        return Panel(
            Text(content) if streaming or role == "user" else Markdown(content),
            title=role,
            border_style="#86a3da" if role == "user" else "#75d2b6",
        )

    def render_chat_history(self):
        parts = [self.render_message(*m) for m in self._display.messages]
        if self.current_streaming:
            parts.append(self.render_message("assistant", self.current_streaming, True))
        return Group(*parts)

    def refresh(self):
        if self.live:
            self.live.update(self.layout, refresh=True)

    update_display = refresh

    def show(self):
        if self.live:
            self.refresh()
        else:
            self.console.print(self.layout)

    def get_input(self, prompt_text="> You"):
        return self.console.input(f"{prompt_text} ").strip()


class LiveChatDisplay(ChatDisplay):
    @property
    def messages(self):
        return [
            ChatMsg(r, c, self._durations.get(i))
            for i, (r, c) in enumerate(self._display.messages)
        ]

    def start(self, use_alt_screen=True):
        if not self.live:
            self._alt_screen = use_alt_screen
            self.live = Live(
                self.layout,
                console=self.console,
                screen=use_alt_screen,
            )
            self.live.start(refresh=True)

    def stop(self):
        if self.live:
            self.live.stop()
            self.live = None

    @contextmanager
    def pause(self):
        active = self.live is not None
        self.stop()
        try:
            yield
        finally:
            if active:
                self.start(self._alt_screen)

    def notify(self, message, style="cyan"):
        self.status = message
        self._notice = (message, style == "red")
        self.refresh()

    def show_success(self, message):
        self.notify(message, "green")

    def show_error(self, message):
        self.notify(message, "red")

    def read_input(self, prompt="> "):
        self.start()
        self._editing = True
        self.input_field.clear()
        self.refresh()
        try:
            while True:
                key = self.input_field.read_char()
                if key is None:
                    with self.pause():
                        return self.get_input(prompt)
                if self.input_field.process_key(key):
                    return self.input_field.get_value().strip()
                self.refresh()
        finally:
            self._editing = False
            self.input_field.clear()
            self.refresh()
