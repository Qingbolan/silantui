"""Run the prompt driver with and without a real terminal."""

import io
import os
import sys

import pytest

from silantui import ModernLogger
from silantui.terminal import Console


def test_prompts_never_read_pipes(monkeypatch, tmp_path):
    path = tmp_path / "run.log"
    log = ModernLogger(log_file=path)
    stream = io.StringIO("untouched\n")
    monkeypatch.setattr(sys, "stdin", stream)
    out = io.StringIO()
    log.console = Console(file=out, force_terminal=False)
    with log.action("Review"):
        assert log.confirm("Save?", default=False) is False
        assert log.ask("Name?", default="private") == "private"
        assert log.select("Split", ["A", "B"], default="B") == "B"
        assert log.multiselect("Checks", ["X", "Y"], default=["Y", "X"]) == ["X", "Y"]
        assert log.multiselect("Checks", ["X"], default=[], min_selected=0) == []
        with pytest.raises(EOFError):
            log.confirm("Save?")
    assert stream.tell() == 0
    assert "private" not in path.read_text() + out.getvalue()
    assert "\x1b" not in out.getvalue()
    assert log.step_number == 1


@pytest.mark.parametrize(
    "question",
    [
        lambda log: log.ask("  "),
        lambda log: log.select("Split", []),
        lambda log: log.select("Split", ["A", "A"]),
        lambda log: log.select("Split", ["A"], default="B"),
        lambda log: log.multiselect("Checks", ["A", "B"], default=["A", "A"]),
        lambda log: log.multiselect("Checks", ["A"], min_selected=2),
        lambda log: log.multiselect(
            "Checks", ["A", "B"], max_selected=1, default=["A", "B"]
        ),
    ],
)
def test_invalid_prompt(question):
    with pytest.raises(ValueError):
        question(ModernLogger(persist=False))


@pytest.mark.skipif(
    os.name != "posix" or sys.version_info < (3, 11), reason="POSIX terminal resize"
)
def test_live_questions(tmp_path):
    import pty
    import select
    import subprocess
    import termios
    import time

    program = """
import sys,time
from silantui import ModernLogger
log=ModernLogger(log_file=sys.argv[1])
with log.action("Approve plan", next_step="Run"):
    with log.experiment("Training",interactive=True) as view:
        view.details("Cases", ["Status"], [("Miss",), ("Diff",)], preview=1)
        assert log.ask("Trial name?", hint="Keep it short") == "d 中a"
        assert log.select("Choose split", ["Train","Validation"])=="Validation"
        assert log.multiselect("Pick checks",["A","B","C"],max_selected=2)==["A","C"]
        assert log.confirm("Run now?",default=False)
        view.metrics({"Control":"Restored"})
        time.sleep(0.6)
    with log.progress_bar(2,"Encode") as (p,t):
        p.advance(t)
        assert not log.confirm("Retry?")
        p.advance(t)
for question in ("Cancel this","Interrupt this"):
    try:
        log.ask(question)
    except KeyboardInterrupt:
        continue
    raise AssertionError("Did not cancel")
assert log.ask("Last prompt",default="ok")=="ok"
print("Finished")
"""
    master, slave = pty.openpty()
    log = tmp_path / "live.log"
    try:
        termios.tcsetwinsize(slave, (21, 80))
        original = termios.tcgetattr(slave)
        env = dict(os.environ, TERM="xterm-256color", PYTHONUTF8="1")
        env.pop("NO_COLOR", None)
        env.pop("SILANTUI_MOTION", None)
        proc = subprocess.Popen(
            [sys.executable, "-c", program, str(log)],
            stdin=slave,
            stdout=slave,
            stderr=slave,
            start_new_session=True,
            env=env,
        )
        output = bytearray()
        start = 0

        def expect(text, keys=b""):
            nonlocal start
            end = time.monotonic() + 6
            while text.encode() not in output[start:]:
                remaining = end - time.monotonic()
                assert (
                    remaining > 0 and select.select([master], [], [], remaining)[0]
                ), bytes(output[-1100:])
                output.extend(os.read(master, 65536))
            start = output.index(text.encode(), start) + len(text.encode())
            if keys:
                os.write(master, keys)

        try:
            expect("Keep it short")
            # Two idle frames must advance the highlight without repainting
            # the input field or consuming keys from the experiment.
            expect("?  Input")
            first = start
            expect("?  Input")
            assert "━".encode() in output[first:start]
            assert b"Keep it short" not in output[first:start]
            assert b"Trial name?" not in output[first:start]
            termios.tcsetwinsize(slave, (13, 38))
            expect("Trial name?", b"d a\x1b[D" + "中".encode() + b"\r")
            expect("Choose split", b"\x1b[B\r")
            expect("Pick checks", b"\r")
            expect("Select at least 1", b" \x1b[B\x1b[B \x1b[A ")
            expect("Select at most 2", b"\r")
            expect("Run now?", b"\x1b[A\r")
            termios.tcsetwinsize(slave, (21, 80))
            expect("Restored", b"d")
            expect("d collapse")
            expect("Retry?", b"n")
            expect("Cancel this", b"\x1b")
            expect("Interrupt this", b"\x03")
            expect("Last prompt", b"\r")
            expect("Finished")
            assert proc.wait(timeout=4) == 0
            assert output.count(b"\x1b[?25l") == output.count(b"\x1b[?25h") == 8
            select.select([slave], [], [], 0)
            assert termios.tcgetattr(slave) == original
            assert "d 中a" not in log.read_text() and "\x1b" not in log.read_text()
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    finally:
        os.close(master)
        os.close(slave)
