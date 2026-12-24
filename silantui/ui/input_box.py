from silantui.terminal import Group, Rule, Table, Text


class InputBox:
    """Status, key hints and placement options for the input footer."""

    def __init__(
        self,
        *,
        left_label: str = "",
        tips: str = "Type / for commands",
        footer_offset: int = 1,
    ) -> None:
        self.left_label = left_label
        self.tips = tips
        self.footer_offset = max(1, footer_offset)

    # ---------------- Rendering ----------------
    def render(self, status: str):
        # Status line (left-aligned)
        if status == "ready":
            status_text = Text("Ready", style="dim")
        elif status == "typing":
            status_text = Text("Typing...", style="green")
        else:
            try:
                status_text = Text.from_markup(status)
            except Exception:
                status_text = Text(status, style="dim")

        # Bottom row: mode on left, tips on right
        info_line = Table.grid(padding=0, expand=True)
        info_line.add_column(justify="left")
        info_line.add_column(justify="right")
        info_line.add_row(status_text, Text(self.tips, style="dim"))

        return Group(
            Rule(style="#47566b"),  # Top separator line (full width)
            info_line,
            Rule(style="#47566b"),  # Bottom separator line (full width)
        )
