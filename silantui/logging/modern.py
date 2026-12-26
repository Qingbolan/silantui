"""Python constructor for the Rust logger, including explicit subclass initializers."""

from .._native import ModernLogger as _ModernLogger


class ModernLogger(_ModernLogger):
    """Rust-backed base class for application loggers.

    Add domain methods in a subclass and pass logger options through super().
    Start with chapter() to number sections and subsections automatically.
    Each heading resets the step counter. Each step() increments it.
    Use persist=False for jobs that only need a console transcript.
    """

    def __init__(
        self,
        name="app",
        level="info",
        log_file=None,
        show_path=False,
        rich_tracebacks=True,
        max_bytes=5 * 1024 * 1024,
        backup_count=3,
        *,
        persist=True,
    ):
        self._configure(
            name,
            level,
            log_file,
            show_path,
            rich_tracebacks,
            max_bytes,
            backup_count,
            persist,
        )

    @classmethod
    def resume(
        cls, path, *, level="info", max_bytes=5 * 1024 * 1024, backup_count=3, **options
    ):
        """Restore the checkpoint and pass extra options to the subclass constructor."""
        logger = cls(level=level, persist=False, **options)
        logger._restore(path, max_bytes, backup_count)
        return logger
