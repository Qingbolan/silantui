"""Exercise installed SDKs and the installed Python wheel from a consumer build."""

import difflib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from threading import Thread
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

from silantui import ModernLogger, __version__
from silantui.logging import ProgressGroups


def reference(path):
    log = ModernLogger("evaluation", log_file=path)
    log.banner("GemBench", "Evaluation", "Offline")
    log.metadata([("Workers", "2"), ("Model", "MiniLM")])
    log.chapter("Evaluation")
    log.section("Evaluation pipeline")
    log.subsection("Embeddings")
    with log.action("Encode", next_step="Score"):
        log.info("Ready")
    log.label("Miss", "A [red]")
    fields = [("Stage", "Learning", "info"), ("Charts", "10")]
    log.metrics(fields)
    with log.experiment("Evaluation") as view:
        view.metrics(fields)
        view.style("Review", "bold blue")
        view.round("R0", 0, 3)
        view.round("R1", 1, 3, [("Missing", "2")])
        view.details(
            "Issues", ["Status", "Entity"], [("Miss", "A"), ("Review", "B")], 1
        )
        view.record("raw [red] formula")
        view.expand(True)
        view.page(1)
        view.toggle()
        view.refresh()
    groups = ProgressGroups("Encode", [("A", 2), ("B", 1)], metric="Tokens")
    progress, task = log.progress(3, groups)
    with progress:
        groups.advance("A", 4)
        progress.advance(task)
        log.warning("One retry")
        groups.advance("B", 5)
        progress.advance(task)
        groups.advance("A", 6)
        progress.advance(task)
    table = log.table("Results")
    table.add_column("Name")
    table.add_column("Score")
    table.add_row("MiniLM", "99")
    log.print(table)
    with log.stream() as stream:
        stream.update_text("<product>OK</product>", 1.5)
    log.success("Done")
    with log.progress_bar(1, "Temporary", transient=True) as (progress, task):
        progress.advance(task)
    with log.progress_bar(8, "Score") as (progress, task):
        progress.update(task, completed=3)
        progress.checkpoint()


def normalized(raw):
    text = raw.decode("utf-8").replace("\r\n", "\n")
    assert "\x1b" not in text and "Temporary" not in text
    text = re.sub(r"\d\d:\d\d(?::\d\d)?", "TIME", text)
    return re.sub(r" +[0-9.]+/s +", " RATE ", text)


def compare(expected, actual):
    assert expected == actual, "".join(
        difflib.unified_diff(expected.splitlines(True), actual.splitlines(True))
    )


def terminal(program, path, mode):
    import pty
    import select
    import termios
    import time

    master, slave = pty.openpty()
    env = dict(os.environ, TERM="xterm-256color")
    env.pop("NO_COLOR", None)

    def until(needle):
        data = b""
        deadline = time.monotonic() + 8
        while needle not in data:
            if not select.select([master], [], [], max(0, deadline - time.monotonic()))[
                0
            ]:
                raise AssertionError((needle, data[-500:]))
            data += os.read(master, 65536)
        return data

    try:
        termios.tcsetwinsize(slave, (25, 100))
        with subprocess.Popen(
            [program, path, mode],
            stdin=slave if mode == "questions" else subprocess.PIPE,
            stdout=slave,
            env=env,
            start_new_session=True,
        ) as proc:
            try:
                if mode == "questions":
                    for label, keys in (
                        (b"Proceed?", b"y"),
                        (b"Trial", b"test\r"),
                        (b"Partition", b"\x1b[B\r"),
                        (b"Outputs", b" \r"),
                    ):
                        until(label)
                        os.write(master, keys)
                    until(b"1 selected")
                    assert proc.wait(timeout=4) == 0
                    return
                data = until(b"400 / 400")
                assert b"Activity" in data and b"Halfway" in data and b"\x1b[" in data
                termios.tcsetwinsize(slave, (6, 31))
                until(b"400/400")
                termios.tcsetwinsize(slave, (25, 100))
                until(b"Activity")
                proc.stdin.close()
                # Drain the PTY while the final frame is committed on exit.
                deadline = time.monotonic() + 5
                while proc.poll() is None:
                    if time.monotonic() > deadline:
                        raise AssertionError("Progress shutdown timed out")
                    if select.select([master], [], [], 0.05)[0]:
                        os.read(master, 65536)
                assert proc.returncode == 0
            finally:
                if proc.poll() is None:
                    proc.kill()
    finally:
        os.close(master)
        os.close(slave)


def model_commands(root, programs):
    requests = []

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            requests.append((self.path, self.headers.get("Authorization"), body))
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b'{"choices":[{"message":{"content":"ok"}}]}')

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        env = dict(os.environ, SILANTUI_HOME=str(root), SILANTUI_PROVIDER="openai",
                   SILANTUI_BASE_URL=f"http://127.0.0.1:{server.server_port}/v1",
                   SILANTUI_TOKEN="local", SILANTUI_USER="worker")
        (root / "commands.json").write_text(json.dumps({"review": {"system": "Check"}}))
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            for app in programs:
                subprocess.run([app, "unused", "llm"], check=True, env=env)
        finally:
            server.shutdown()
            thread.join()
    assert len(requests) == 2 and requests[0] == requests[1]
    path, auth, body = requests[0]
    assert path == "/v1/chat/completions" and auth == "Bearer local"
    assert body["user"] == "worker" and body["model"] == "fast"
    assert body["messages"] == [{"role": "system", "content": "Check"},
                                {"role": "user", "content": "rows"}]


def test(root, c, cpp):
    model_commands(root, (c, cpp))
    pylog = root / "python.log"
    expected = normalized(subprocess.check_output([sys.executable, __file__, pylog]))
    assert expected.count("3 / 3 items") == 1 and "3/8" in expected
    assert "1/2" in expected and "+1" in expected and "Review" not in expected
    assert "Review  B" in pylog.read_text() and "raw [red] formula" not in expected
    for program in (c, cpp):
        path = root / (Path(program).stem + ".log")
        compare(
            expected, normalized(subprocess.check_output([program, path, __version__]))
        )
        compare(normalized(pylog.read_bytes()), normalized(path.read_bytes()))
        log = ModernLogger.resume(path)
        assert log.name == "evaluation" and log.step_number == 1
        assert log.heading_number == "1.1.1" and log.current_subsection == "Embeddings"
        progress, task = log.resume_progress()
        with progress:
            assert progress.tasks[task].completed == 3
            progress.advance(task, 5)
        assert ModernLogger.resume(path).resume_progress() is None
    subprocess.run([cpp, pylog, "resume"], check=True)
    assert ModernLogger.resume(pylog).resume_progress() is None
    live = root / "workers.log"
    if os.name == "posix":
        terminal(cpp, live, "live")
        for program in (c, cpp):
            terminal(
                program, root / (Path(program).stem + "-questions.log"), "questions"
            )
    else:
        output = subprocess.check_output([cpp, live, "live"], input=b"\n")
        assert b"400 / 400" in output and output.count(b"Halfway") == 2


if __name__ == "__main__":
    if len(sys.argv) == 2:
        reference(sys.argv[1])
    else:
        with TemporaryDirectory() as work:
            test(Path(work), *sys.argv[1:])
