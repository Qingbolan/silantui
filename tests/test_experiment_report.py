"""Direct experiment events, without a log reader or a second process."""

import io
import os
import re
import sys

import pytest

from silantui import ModernLogger
from silantui.logging import Experiment
from silantui.terminal import Console


def logger(width=96, terminal=True, **options):
    log = ModernLogger(**options)
    log.console = Console(
        file=io.StringIO(), width=width, height=17, force_terminal=terminal
    )
    return log


def test_experiment_events_and_folding(tmp_path):
    path = tmp_path / "run.log"
    log = logger(log_file=path)
    out = log.console.file
    log.label("Miss", "A [red]")
    assert "232;188;118mMiss" in out.getvalue() and "A [red]" in out.getvalue()
    log.metrics([("Cases", 3), ("Change", "+1", "success")])
    with log.experiment("Learning") as view:
        assert isinstance(view, Experiment)
        view.metrics({"Stage": "Loading", "Cases": 3})
        assert "Loading" in out.getvalue()
        view.round("R0", 0, 3)
        view.round("R1", 1, 3, {"Terms": 2})
        assert "+1" in out.getvalue()
        view.style("Review", "#abcdef")
        view.details(
            "Sample",
            ["Status", "Entity"],
            [("Diff", "Sweden"), ("Review", "Hidden")],
            preview=1,
        )
        assert "178;162;234mDiff" in out.getvalue()
        assert "Hidden" not in out.getvalue()
        assert "Hidden" in path.read_text()
        view.toggle()
        assert "171;205;239mReview" in out.getvalue() and "Hidden" in out.getvalue()
        view.record("Original [red] expression")
        log.info("In flight")
        assert "In flight" in out.getvalue()
        view.expand(False)
        view.round("R2", 3, 3)
        view.details("Results", ["Status"], [])
        assert "None remaining" in out.getvalue()
        with pytest.raises(RuntimeError):
            log.experiment()
    assert "Original" not in out.getvalue()
    saved = path.read_text(encoding="utf-8")
    assert "Original [red] expression" in saved and "\x1b" not in saved
    view.stop()
    with pytest.raises(RuntimeError):
        view.refresh()


@pytest.mark.parametrize("width", [20, 36, 64, 96])
def test_pipe_emits_only_final_state(width):
    log = logger(width, False, persist=False)
    with log.experiment("Case [red]", interactive=True) as view:
        view.round("R0", 0, 0)
        view.round("R1", 1, 3)
        view.round("R1", 2, 3)
        view.details(
            "Rows",
            ["Status", "Entity", "ID"],
            [("Miss", "中国", "p12"), ("Extra", "Hidden", "p13")],
            1,
        )
        assert not log.console.file.getvalue()
    output = log.console.file.getvalue()
    assert "Case [red]" in output and "中国" in output
    assert "Hidden" not in output and "\x1b" not in output
    assert output.count("R1") == 1 and "2/3" in output and "1/3" not in output
    assert "inf" not in output.lower() and "NaN" not in output and "+2" not in output
    assert all(len(line) <= width for line in output.splitlines())


def test_paging_resize_and_exception_cleanup():
    log = logger(persist=False)
    out = log.console.file
    with pytest.raises(ArithmeticError):
        with log.experiment() as view:
            view.details(
                "Items",
                ["Status", "Name"],
                [("Miss", f"item-{i}") for i in range(20)],
                0,
            )
            assert "item-0" not in out.getvalue()
            view.expand(True)
            assert "item-0" in out.getvalue() and "item-19" not in out.getvalue()
            view.page(1)
            assert "item-19" in out.getvalue()
            log.console.width = 32
            view.refresh()
            with pytest.raises(ValueError):
                view.details("Bad", ["Only"], [("too", "many")])
            with pytest.raises(ValueError):
                view.round("R1", 4, 3)
            with pytest.raises(ValueError):
                view.style("Miss", "invalid")
            raise ArithmeticError
    with log.experiment("Next"):
        pass
    assert "Next" in re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", out.getvalue())


@pytest.mark.skipif(
    os.name != "posix" or sys.version_info < (3, 11),
    reason="Uses POSIX terminal attributes and tcsetwinsize",
)
def test_interactive_timer_paging_and_interrupt():
    import pty
    import select
    import signal
    import subprocess
    import termios
    import time

    script = """
import time
from silantui import ModernLogger

try:
    with ModernLogger(persist=False).experiment("Training", interactive=True) as view:
        view.metrics({"Stage": "Reading SQLite"})
        view.details("Items", ["Status", "Key"], [("Miss", f"item-{n}") for n in range(30)], 1)
        time.sleep(30)
except KeyboardInterrupt:
    pass
"""
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (12, 90))
        original = termios.tcgetattr(slave)
        proc = subprocess.Popen(
            [sys.executable, "-c", script],
            stdin=slave,
            stdout=slave,
            stderr=slave,
            start_new_session=True,
            env=dict(os.environ, TERM="xterm-256color", SILANTUI_GRAPHICS="off"),
        )

        def expect(marker):
            output = b""
            deadline = time.monotonic() + 6
            while marker not in output:
                remaining = deadline - time.monotonic()
                assert (
                    remaining > 0 and select.select([master], [], [], remaining)[0]
                ), output
                output += os.read(master, 65536)

        try:
            expect(b"d expand")
            expect(b"Training   00:01")
            os.write(master, b"d")
            expect(b"p/n page")
            os.write(master, b"n")
            expect("8–14/30".encode())
            os.write(master, b"p")
            expect(b"7/30")
            termios.tcsetwinsize(slave, (15, 80))
            expect(b"10/30")
            os.write(master, b" ")
            expect(b"d expand")
            proc.send_signal(signal.SIGINT)
            assert proc.wait(timeout=5) == 0
            assert termios.tcgetattr(slave) == original
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    finally:
        os.close(master)
        os.close(slave)


@pytest.mark.parametrize("width", [32, 65, 72, 120, 204])
def test_one_margin_for_reports_panels_and_live_tables(width):
    from silantui.terminal import Panel, Table

    log = logger(width, False, persist=False)
    margin = 1 if width < 72 else 2
    right = width - margin
    log.section("Review")
    log.info_panel("Plan", "Ready")
    table = Table(title="Inputs")
    table.add_column("Split")
    table.add_column("Rows", justify="right")
    table.add_row("Train", "42")
    log.print(table)
    with log.stream() as stream:
        stream.update_text("Ready", 0.2)
    report = log.table("Quality")
    report.add_column("ID")
    report.add_column("Name")
    report.add_row("1", "Train")
    log.print(report)
    with log.experiment("Review") as view:
        view.round("R0", 1, 2)
        view.details("Cells", ["Status", "Source", "ID"], [("Miss", "Train", "12")])
    lines = log.console.file.getvalue().splitlines()
    for line in lines:
        if not line or "Cells" in line:
            continue
        assert len(line) - len(line.lstrip()) == margin, repr(line)
        assert len(line.rstrip()) == right, repr(line)
    log.console.file.seek(0)
    log.console.file.truncate()
    log.print(Panel(report))
    body = next(
        line for line in log.console.file.getvalue().splitlines() if "Train" in line
    )
    assert body.strip().startswith("│ 1") and body.strip().endswith("Train │")
