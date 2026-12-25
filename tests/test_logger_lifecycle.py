"""Python inheritance and reference ownership around the Rust logger."""

from abc import ABC, abstractmethod
import gc
import sys
import weakref

import pytest

from silantui import ModernLogger, _native
from silantui.terminal import Console, Live


def test_native_console_is_owned_by_each_instance():
    first, second = _native.ModernLogger(), _native.ModernLogger()
    assert first.console is first.console
    assert first.console is not second.console
    with pytest.raises(TypeError):
        first.console = object()


def test_abstract_logger_fails_before_subclass_initialization(tmp_path):
    path = tmp_path / "evaluation.log"

    class Evaluator(ModernLogger, ABC):
        def __init__(self):
            super().__init__(log_file=path)

        @abstractmethod
        def score(self): ...

        @abstractmethod
        def evaluate(self): ...

    class Partial(Evaluator):
        def evaluate(self):
            return self.score()

    class Concrete(Partial):
        def score(self):
            return 42

    with pytest.raises(TypeError, match="abstract class Evaluator.*evaluate.*score"):
        Evaluator()
    with pytest.raises(TypeError, match="abstract class Partial.*score"):
        Partial()
    assert not path.exists()
    assert Concrete().evaluate() == 42
    assert path.exists()


def test_abc_before_logger_in_diamond():
    class Processor(ModernLogger):
        pass

    class Base(ABC, Processor, ModernLogger):
        @abstractmethod
        def evaluate(self): ...

    with pytest.raises(TypeError, match="abstract class Base.*evaluate"):
        Base(persist=False)


@pytest.mark.parametrize("owner", ["logger", "progress", "scope", "stream", "live"])
def test_custom_sink_cycle_is_collectible(owner):
    class Sink:
        pass

    def cycle():
        sink = Sink()
        log = ModernLogger(persist=False)
        log.console = Console(file=sink)
        sink.owner = {
            "logger": lambda: log,
            "progress": lambda: log.progress(1)[0],
            "scope": lambda: log.progress_bar(1),
            "stream": log.stream,
            "live": lambda: Live(console=log.console),
        }[owner]()
        return weakref.ref(sink)

    ref = cycle()
    gc.collect()
    assert ref() is None


def test_live_content_cycle_is_collectible():
    class Content:
        pass

    content = Content()
    content.view = Live(content)
    ref = weakref.ref(content)
    del content
    gc.collect()
    assert ref() is None


def test_logger_respects_application_exception_hook(monkeypatch, capsys):
    def hook(*args):
        pytest.fail("Logger invoked the application's exception hook")

    monkeypatch.setattr(sys, "excepthook", hook)
    log = ModernLogger(persist=False, rich_tracebacks=True)
    try:
        private_value = "must-not-appear"
        raise ValueError("Invalid input")
    except ValueError:
        log.exception("Failed")
    assert sys.excepthook is hook
    output = capsys.readouterr().out
    assert "ValueError: Invalid input" in output
    assert private_value not in output


@pytest.mark.parametrize("singleton", [False, True])
def test_logger_subclass_itself_is_collectible(singleton):
    # A leaked class retains its methods, their module globals and imported
    # extension modules, even when every temporary instance has gone away.
    def register():
        class LocalWorkflow(ModernLogger):
            pass

        for _ in range(16):
            LocalWorkflow(persist=False)
        if singleton:
            LocalWorkflow.instance = LocalWorkflow(persist=False)
            assert isinstance(LocalWorkflow.instance.console, Console)
        return weakref.ref(LocalWorkflow)

    cls = register()
    gc.collect()
    assert cls() is None
