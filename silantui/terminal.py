"""Composition and input adapters for the native terminal renderer."""

from getpass import getpass

from . import _native
from ._native import Live as Live
from ._native import Console, Progress as Progress, Table as Table, Text

Markdown = Text.markdown
Box = str
ROUNDED = "rounded"


class Panel:
    def __init__(
        self,
        content,
        *,
        title=None,
        subtitle=None,
        border_style="#47566b",
        padding=(0, 1),
        expand=True,
        box=ROUNDED,
        style=None,
    ):
        self.content = content
        self.title, self.subtitle = title or "", subtitle or ""
        self.edge, self.padding = style or border_style, padding
        self.expand, self.square = expand, box != ROUNDED

    def __terminal__(self, width, color):
        return _native.panel(
            self.content,
            width,
            color,
            self.title,
            self.subtitle,
            self.edge,
            self.padding,
            self.expand,
            self.square,
        )


class Rule:
    def __init__(self, title="", style="#47566b"):
        self.title, self.style = title, style

    def __terminal__(self, width, color):
        return _native.rule(width, color, self.title, self.style)


class Group:
    def __init__(self, *parts):
        self.parts = parts

    def __terminal__(self, width, color):
        return "\n".join(_native.render_item(p, width, color) for p in self.parts)


class Layout:
    def __init__(self, name="", size=None, ratio=1):
        self.name, self.size, self.ratio = name, size, ratio
        self.children = ()
        self.content = ""
        self.horizontal = False

    def split_column(self, *children):
        self.children, self.horizontal = children, False

    split = split_column

    def split_row(self, *children):
        self.children, self.horizontal = children, True

    def __getitem__(self, name):
        return next(c for c in self.children if c.name == name)

    def update(self, content):
        self.content = content

    def __terminal__(self, width, color):
        if not self.children:
            return _native.render_item(self.content, width, color)
        if not self.horizontal:
            return Group(*self.children).__terminal__(width, color)
        free = max(0, width - sum(c.size or 0 for c in self.children))
        weight = sum(c.ratio for c in self.children if c.size is None)
        widths = []
        for child in self.children:
            size = child.size
            if size is None:
                size = free * child.ratio // max(1, weight)
                free -= size
                weight -= child.ratio
            widths.append(min(width - sum(widths), size))
        parts = [c.__terminal__(w, color) for c, w in zip(self.children, widths)]
        return _native.columns(parts, widths)


class Prompt:
    convert = str

    @classmethod
    def ask(
        cls,
        prompt,
        *,
        default=None,
        choices=None,
        password=False,
        console=None,
        show_choices=True,
    ):
        console = console or Console()
        hint = f" [{'/'.join(choices)}]" if choices and show_choices else ""
        if default not in (None, "") and not password:
            hint += f" ({default})"
        while True:
            console.print(prompt + hint, end=" ")
            answer = getpass("") if password else input()
            if not answer and default is not None:
                return default
            if not choices or answer in choices:
                try:
                    return cls.convert(answer)
                except ValueError:
                    pass
            console.print("Invalid input. Please try again.", style="red")


class IntPrompt(Prompt):
    convert = int


class Confirm(Prompt):
    @classmethod
    def ask(cls, prompt, *, default=False, console=None):
        answer = super().ask(
            prompt + (" [Y/n]" if default else " [y/N]"),
            default="",
            choices=["", "y", "Y", "n", "N", "yes", "no"],
            console=console,
            show_choices=False,
        )
        return answer.lower() in ("y", "yes") if answer else default
