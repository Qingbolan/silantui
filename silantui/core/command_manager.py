"""Python access to native command profiles and aliases."""

import json
import os
from pathlib import Path
import re
import shlex
from .. import _native


class CommandManager:
    def __init__(self, config_dir=None):
        self.config_dir = Path(config_dir or os.getenv("SILANTUI_HOME") or Path.home() / ".silantui")
        self.commands_file = self.config_dir / "commands.json"
        self.load_commands()

    def load_commands(self):
        self._store = _native.Profiles(self.config_dir)
        self.commands = self._store.commands

    def save_commands(self):
        self._store.save(self.commands)

    def add_command(
        self, name, model=None, system=None, log_level=None, description=None
    ):
        data = dict(
            model=model, system=system, log_level=log_level, description=description
        )
        self._store.add(name, {key: value for key, value in data.items() if value})
        self.commands = self._store.commands

    def remove_command(self, name):
        removed = self._store.remove(name)
        self.commands = self._store.commands
        return removed

    def add_alias(self, name, command):
        self._store.alias(name, command)
        self.commands = self._store.commands

    def list_aliases(self):
        return self._store.aliases()

    def remove_alias(self, name):
        return name in self.list_aliases() and self.remove_command(name)

    def get_command(self, name):
        return self.commands.get(name)

    def list_commands(self):
        return self.commands.copy()

    def _launchers(self):
        for name, config in self.commands.items():
            if name == "silantui" or "command" in config:
                continue
            if not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]*", name):
                raise ValueError(f"Invalid executable name {name}")
            path = Path.home() / ".local" / "bin" / name
            directory = shlex.quote(str(self.config_dir.resolve()))
            yield (
                path,
                f'#!/bin/sh\nSILANTUI_HOME={directory} exec silantui --profile {name} "$@"\n',
            )

    def create_executables(self):
        created = []
        for path, script in self._launchers():
            path.parent.mkdir(parents=True, exist_ok=True)
            if path.exists() and not path.is_symlink() and path.read_bytes() == script.encode():
                continue
            with path.open("x") as out:
                out.write(script)
            path.chmod(0o755)
            created.append(path)
        return created

    def remove_executables(self):
        removed = []
        for path, script in self._launchers():
            if (
                not path.is_symlink()
                and path.is_file()
                and path.read_bytes() == script.encode()
            ):
                path.unlink()
                removed.append(path)
        return removed


def setup_commands_interactive():
    """Interactive setup for custom commands."""
    from silantui.terminal import Console
    from silantui.terminal import Prompt
    from silantui.terminal import Table
    from silantui.terminal import Panel

    console = Console()
    cm = CommandManager()

    console.print("\n[bold cyan]SilanTui Custom Command Setup[/bold cyan]\n")

    # Display current commands
    if cm.commands:
        table = Table(title="Current Custom Commands", show_header=True)
        table.add_column("Command", style="yellow", width=15)
        table.add_column("Model", style="green", width=25)
        table.add_column("System Prompt", style="cyan")
        table.add_column("Description", style="white")

        for name, config in cm.commands.items():
            model = config.get("model", "Default")
            system = config.get("system", "-")
            if len(system) > 30:
                system = system[:27] + "..."
            desc = config.get("description", "-")
            table.add_row(name, model, system, desc)

        console.print(table)
        console.print()

    # Main menu
    while True:
        console.print("[bold]Choose an operation:[/bold]")
        console.print("1. Add/Modify command")
        console.print("2. Delete command")
        console.print("3. Create executables")
        console.print("4. Remove executables")
        console.print("5. View examples")
        console.print("6. Exit")

        choice = Prompt.ask(
            "\nChoice", choices=["1", "2", "3", "4", "5", "6"], default="6"
        )

        if choice == "1":
            # Add command
            console.print("\n[bold cyan]Add Custom Command[/bold cyan]")
            name = Prompt.ask("[yellow]Command name[/yellow]", default="mychat")

            model = Prompt.ask(
                "[green]Model (leave empty for default)[/green]", default=""
            )

            system = Prompt.ask(
                "[cyan]System prompt (leave empty for none)[/cyan]", default=""
            )

            log_level = Prompt.ask(
                "[magenta]Log level (leave empty for default)[/magenta]", default=""
            )

            description = Prompt.ask(
                "[white]Description (optional)[/white]", default=""
            )

            cm.add_command(
                name=name,
                model=model or None,
                system=system or None,
                log_level=log_level or None,
                description=description or None,
            )
            console.print(f"\n[green]✓ Command added: {name}[/green]\n")

        elif choice == "2":
            # Delete command
            if not cm.commands:
                console.print("\n[yellow]No commands to delete[/yellow]\n")
                continue

            name = Prompt.ask("\n[yellow]Command name to delete[/yellow]")
            if cm.remove_command(name):
                console.print(f"\n[green]✓ Command deleted: {name}[/green]\n")
            else:
                console.print(f"\n[red]Command not found: {name}[/red]\n")

        elif choice == "3":
            # Create executables
            try:
                created = cm.create_executables()
                console.print(
                    f"\n[green]✓ Created {len(created)} executable commands[/green]"
                )
                console.print("[dim]Location: ~/.local/bin/[/dim]\n")

                for path in created:
                    console.print(f"  • {path.name}")

                console.print("\n[bold cyan]Usage:[/bold cyan]")
                console.print("[dim]1. Ensure ~/.local/bin is in PATH:[/dim]")
                console.print(
                    '[yellow]   export PATH="$HOME/.local/bin:$PATH"[/yellow]'
                )
                console.print("[dim]2. Then use the command directly:[/dim]")
                for path in created:
                    console.print(f"[green]   {path.name}[/green]")
                console.print()
            except Exception as e:
                console.print(f"\n[red]Creation failed: {e}[/red]\n")

        elif choice == "4":
            # Remove executables
            try:
                removed = cm.remove_executables()
                if removed:
                    console.print(
                        f"\n[green]✓ Removed {len(removed)} executable files[/green]\n"
                    )
                    for path in removed:
                        console.print(f"  • {path}")
                    console.print()
                else:
                    console.print("\n[yellow]No executable files found[/yellow]\n")
            except Exception as e:
                console.print(f"\n[red]Removal failed: {e}[/red]\n")

        elif choice == "5":
            # Display examples
            console.print(
                "\n[bold cyan]Command Configuration Examples[/bold cyan]\n"
            )

            examples = [
                {
                    "name": "chat",
                    "desc": "Quick chat",
                    "config": {"description": "Quick chat"},
                },
                {
                    "name": "sonnet",
                    "desc": "Use Sonnet model",
                    "config": {
                        "model": "claude-sonnet-4-20250514",
                        "description": "LLM Sonnet model",
                    },
                },
                {
                    "name": "opus",
                    "desc": "Use Opus model",
                    "config": {
                        "model": "claude-opus-4-20250514",
                        "description": "LLM Opus model",
                    },
                },
                {
                    "name": "code",
                    "desc": "Coding assistant",
                    "config": {
                        "system": "You are an expert coding assistant",
                        "description": "Coding assistant",
                    },
                },
                {
                    "name": "writer",
                    "desc": "Writing assistant",
                    "config": {
                        "system": "You are a creative writing assistant",
                        "description": "Writing assistant",
                    },
                },
            ]

            for ex in examples:
                panel = Panel(
                    f"[yellow]Command:[/yellow] {ex['name']}\n"
                    f"[cyan]Description:[/cyan] {ex['desc']}\n"
                    f"[green]Config:[/green] {json.dumps(ex['config'], indent=2, ensure_ascii=False)}",
                    title=f"[bold]{ex['name']}[/bold]",
                    border_style="blue",
                )
                console.print(panel)
            console.print()

        elif choice == "6":
            console.print("\n[green]Goodbye![/green]\n")
            break


if __name__ == "__main__":
    setup_commands_interactive()
