"""
Enhanced Command System - Convenient command registration and management system
"""

from typing import Callable, Dict, List, Optional, Any
from dataclasses import dataclass
from .. import _native
from silantui.terminal import Console, Panel, Table


@dataclass
class CommandInfo:
    """Command information"""

    name: str
    handler: Callable
    description: str
    usage: str = ""
    aliases: List[str] = None
    category: str = "General"
    requires_args: bool = False

    def __post_init__(self):
        if self.aliases is None:
            self.aliases = []


class CommandRegistry:
    """
    Command Registry - Convenient command management system

    Example:
        >>> registry = CommandRegistry()
        >>>
        >>> @registry.command("greet", description="Say hello")
        >>> def greet_command(app, args: str):
        >>>     app.logger.info(f"Hello {args}!")
        >>>
        >>> registry.execute("greet", app, "World")
    """

    def __init__(self):
        self._registry = _native.Registry()
        self._handlers: Dict[str, CommandInfo] = {}

    @property
    def commands(self):
        return {
            name: c for c in self._handlers.values() for name in [c.name, *c.aliases]
        }

    @property
    def categories(self):
        groups = {}
        for cmd in self._handlers.values():
            groups.setdefault(cmd.category, []).append(cmd.name)
        return groups

    def command(
        self,
        name: str,
        description: str = "",
        usage: str = "",
        aliases: List[str] = None,
        category: str = "General",
        requires_args: bool = False,
    ):
        """
        Decorator: register command

        Example:
            >>> @registry.command("hello", description="Say hello")
            >>> def hello_cmd(app, args):
            >>>     print("Hello!")
        """

        def decorator(func: Callable):
            cmd_info = CommandInfo(
                name=name,
                handler=func,
                description=description,
                usage=usage or f"/{name} [args]",
                aliases=aliases or [],
                category=category,
                requires_args=requires_args,
            )
            self.register(cmd_info)
            return func

        return decorator

    def register(self, cmd_info: CommandInfo) -> None:
        values = vars(cmd_info).copy()
        values.pop("handler")
        self._registry.register(values)
        self._handlers[cmd_info.name] = cmd_info

    def unregister(self, name: str) -> bool:
        canonical = self._registry.lookup(name)
        if not self._registry.unregister(name):
            return False
        del self._handlers[canonical]
        return True

    def get(self, name: str) -> Optional[CommandInfo]:
        return self._handlers.get(self._registry.lookup(name))

    def exists(self, name: str) -> bool:
        return self.get(name) is not None

    def execute(self, name: str, app: Any, args: str = "") -> Any:
        return self._handlers[self._registry.resolve(name, args)].handler(app, args)

    def list_commands(self, category: Optional[str] = None) -> List[CommandInfo]:
        return [
            c for c in self._handlers.values() if not category or c.category == category
        ]

    def list_categories(self) -> List[str]:
        return list(self.categories)

    def show_help(
        self,
        console: Console,
        command_name: Optional[str] = None,
        table_factory: Optional[Callable[[str], Table]] = None,
    ):
        """Display help information"""
        if command_name:
            # Show help for single command
            cmd_info = self.get(command_name)
            if not cmd_info:
                console.print(f"[red]Unknown command: {command_name}[/red]")
                return

            panel = Panel(
                f"[bold]{cmd_info.description}[/bold]\n\n"
                f"Usage: [cyan]{cmd_info.usage}[/cyan]\n"
                f"Aliases: [yellow]{', '.join(cmd_info.aliases) if cmd_info.aliases else 'None'}[/yellow]\n"
                f"Category: [green]{cmd_info.category}[/green]",
                title=f"Command: /{cmd_info.name}",
                border_style="cyan",
            )
            console.print(panel)
        else:
            # Show all commands
            for category in sorted(self.list_categories()):
                title = f"{category} Commands"
                if table_factory:
                    table = table_factory(title)
                else:
                    table = Table(
                        title=title, show_header=True, header_style="bold cyan"
                    )
                table.add_column("Command", style="bold yellow", width=20)
                table.add_column("Description", style="white")
                table.add_column("Aliases", style="dim", width=15)

                for cmd_info in self.list_commands(category):
                    aliases = ", ".join(cmd_info.aliases) if cmd_info.aliases else "-"
                    table.add_row(f"/{cmd_info.name}", cmd_info.description, aliases)

                console.print()
                console.print(table)

    def show_command_list(self, console: Console):
        """Show a compact command list (autocomplete style when typing /)"""
        all_commands = self.list_commands()

        # Sort commands by name
        all_commands.sort(key=lambda x: x.name)

        # Calculate max command length for alignment
        max_cmd_len = max((len(cmd.name) for cmd in all_commands), default=0)

        console.print()
        for cmd in all_commands:
            # Format: /command (aliases)  Description
            cmd_name = f"/{cmd.name}"

            # Add aliases if any
            aliases_str = ""
            if cmd.aliases:
                aliases_str = f" ({', '.join(cmd.aliases)})"

            # Pad for alignment
            padding = " " * (max_cmd_len - len(cmd.name) + 2)

            # Print command line
            console.print(
                f"[cyan]{cmd_name}[/cyan][dim]{aliases_str}[/dim]{padding}{cmd.description}"
            )


# Create global registry
default_registry = CommandRegistry()


def register_builtin_commands(registry: CommandRegistry, app: Any):
    """Register built-in commands"""

    from .session import ChatSession

    def handle(name, app, args):
        if name == "help":
            registry.show_help(
                app.logger.console,
                args or None,
                table_factory=lambda title: app.logger.table(title=title),
            )
        elif name == "bye" or (name == "exit" and app.ui.confirm("Exit SilanTUI?")):
            app.running = False
        elif name == "new" or (
            name == "clear" and app.ui.confirm("Clear current session?")
        ):
            app.current_session = ChatSession()
            app.logger.console.clear()
            app.ui.show_success(f"New session: {app.current_session.session_id}")
        elif name == "save":
            app.ui.show_success(
                f"Saved: {app.session_manager.save(app.current_session)}"
            )
        elif name == "list":
            app.ui.show_sessions(app.session_manager.list_sessions(limit=20))
        elif name == "load":
            session = app.session_manager.load(args)
            if session:
                app.current_session = session
                app.ui.show_success(f"Loaded: {args}")
            else:
                app.ui.show_error(f"Session not found: {args}")
        elif name == "export":
            app.session_manager.save(app.current_session)
            path = app.session_manager.export_markdown(app.current_session.session_id)
            app.logger.file_saved(str(path), "Markdown export")
        elif name == "model":
            if args:
                app.client.model = args
            app.ui.show_info("Current model", app.client.model)
        elif name == "system":
            if args:
                app.system_prompt = args
            app.ui.show_info("System prompt", app.system_prompt or "Not set")
        elif name == "alias":
            app.show_alias_menu()
        elif name == "theme":
            app.ui.show_info("Theme", "Use silantui --theme aurora, ember or paper")

    from functools import partial

    for spec in _native.BUILTINS:
        registry.register(CommandInfo(handler=partial(handle, spec["name"]), **spec))


class CommandBuilder:
    """
    Command Builder - Convenient command creation tool

    Example:
        >>> builder = CommandBuilder("greet")
        >>> builder.description("Say hello")
        >>> builder.usage("/greet <name>")
        >>> builder.aliases(["hi", "hello"])
        >>> builder.category("Social")
        >>> builder.handler(lambda app, args: print(f"Hello {args}!"))
        >>> cmd = builder.build()
    """

    def __init__(self, name: str):
        self._name = name
        self._description = ""
        self._usage = ""
        self._aliases = []
        self._category = "General"
        self._requires_args = False
        self._handler = None

    def description(self, desc: str) -> "CommandBuilder":
        """Set description"""
        self._description = desc
        return self

    def usage(self, usage: str) -> "CommandBuilder":
        """Set usage instructions"""
        self._usage = usage
        return self

    def aliases(self, aliases: List[str]) -> "CommandBuilder":
        """Set aliases"""
        self._aliases = aliases
        return self

    def category(self, category: str) -> "CommandBuilder":
        """Set category"""
        self._category = category
        return self

    def requires_args(self, required: bool = True) -> "CommandBuilder":
        """Set whether arguments are required"""
        self._requires_args = required
        return self

    def handler(self, func: Callable) -> "CommandBuilder":
        """Set handler function"""
        self._handler = func
        return self

    def build(self) -> CommandInfo:
        """Build command"""
        if not self._handler:
            raise ValueError("Command handler is required")

        return CommandInfo(
            name=self._name,
            handler=self._handler,
            description=self._description,
            usage=self._usage or f"/{self._name}",
            aliases=self._aliases,
            category=self._category,
            requires_args=self._requires_args,
        )


# Convenient command registration function
def quick_command(
    registry: CommandRegistry,
    name: str,
    handler: Callable,
    description: str = "",
    **kwargs,
):
    """
    Quick command registration

    Example:
        >>> quick_command(
        >>>     registry,
        >>>     "greet",
        >>>     lambda app, args: print(f"Hello {args}!"),
        >>>     description="Say hello",
        >>>     aliases=["hi"]
        >>> )
    """
    cmd_info = CommandInfo(
        name=name,
        handler=handler,
        description=description,
        usage=kwargs.get("usage", f"/{name}"),
        aliases=kwargs.get("aliases", []),
        category=kwargs.get("category", "Custom"),
        requires_args=kwargs.get("requires_args", False),
    )
    registry.register(cmd_info)
    return cmd_info
