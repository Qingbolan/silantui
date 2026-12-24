"""Keyboard-navigable terminal selection menus using native input events."""

from .. import _native
from typing import List, Dict, Any, Optional, Callable
from silantui.terminal import Console, Live, Panel, ROUNDED, Table, Text


class InteractiveSelect:
    """Interactive selection menu with keyboard navigation.

    Features:
    - Arrow key navigation (↑/↓)
    - Enter to select
    - Visual highlight of current selection
    - Modern gradient styling
    """

    # Gradient colors matching ModernLogger
    GRADIENT_START = "#41B883"

    def __init__(
        self,
        choices: List[Dict[str, Any]],
        title: str = "Select an option",
        columns: List[str] = None,
        value_key: str = "value",
        console: Optional[Console] = None,
        on_select: Optional[Callable] = None,
    ):
        """Initialize interactive select.

        Args:
            choices: List of choice dictionaries
            title: Menu title
            columns: Columns to display (None = all keys)
            value_key: Key to return as selected value
            console: Terminal console instance
            on_select: Optional callback on selection
        """
        self.choices = choices
        self.title = title
        self.columns = columns or (list(choices[0].keys()) if choices else [])
        self.value_key = value_key
        self.console = console or Console()
        self.on_select = on_select

        self.current_index = 0
        self.selected_value = None

    def _render_menu(self) -> Panel:
        """Render the selection menu."""
        table = Table(
            show_header=True,
            header_style="bold cyan",
            box=None,
            padding=(0, 1),
            expand=False,
        )

        # Add columns
        table.add_column("", style="dim", width=2)  # Indicator column
        for col in self.columns:
            table.add_column(col.title(), style="white")

        # Add rows
        for idx, choice in enumerate(self.choices):
            indicator = "▶" if idx == self.current_index else " "
            indicator_style = "bold green" if idx == self.current_index else "dim"

            row_values = [Text(indicator, style=indicator_style)]

            for col in self.columns:
                value = str(choice.get(col, ""))
                if idx == self.current_index:
                    row_values.append(Text(value, style="bold cyan"))
                else:
                    row_values.append(Text(value, style="white"))

            table.add_row(*row_values)

        # Create panel with gradient title
        gradient_title = Text.gradient(self.title)

        panel = Panel(
            table,
            title=gradient_title,
            subtitle="[dim]↑/↓: Navigate | Enter: Select | q: Quit[/dim]",
            border_style=self.GRADIENT_START,
            box=ROUNDED,
            padding=(0, 1),
        )

        return panel

    def prompt(self):
        if not self.choices:
            return None
        with Live(self._render_menu(), console=self.console, screen=True) as live:
            while True:
                live.update(self._render_menu(), refresh=True)
                key, value = _native.read_key()
                if key == "up":
                    self.current_index = max(0, self.current_index - 1)
                elif key == "down":
                    self.current_index = min(
                        len(self.choices) - 1, self.current_index + 1
                    )
                elif key == "enter":
                    break
                elif key in ("esc", "interrupt", "eof") or value.lower() == "q":
                    return None
        choice = self.choices[self.current_index]
        self.selected_value = choice.get(self.value_key)
        if self.on_select:
            self.on_select(self.selected_value, choice)
        return self.selected_value


class QuickSelect:
    """Quick selection helper for simple use cases."""

    @staticmethod
    def from_list(
        items: List[str],
        title: str = "Select an option",
        console: Optional[Console] = None,
    ) -> Optional[str]:
        """Quick select from a list of strings.

        Args:
            items: List of string options
            title: Menu title
            console: Console instance

        Returns:
            Selected string or None
        """
        choices = [{"option": item, "value": item} for item in items]
        selector = InteractiveSelect(
            choices=choices,
            title=title,
            columns=["option"],
            value_key="value",
            console=console,
        )
        return selector.prompt()

    @staticmethod
    def from_dict(
        items: Dict[str, str],
        title: str = "Select an option",
        console: Optional[Console] = None,
    ) -> Optional[str]:
        """Quick select from a dictionary.

        Args:
            items: Dict of {label: value}
            title: Menu title
            console: Console instance

        Returns:
            Selected value or None
        """
        choices = [{"label": label, "value": value} for label, value in items.items()]
        selector = InteractiveSelect(
            choices=choices,
            title=title,
            columns=["label"],
            value_key="value",
            console=console,
        )
        return selector.prompt()
