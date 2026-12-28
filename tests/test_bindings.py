from concurrent.futures import ThreadPoolExecutor
import inspect
import io
import json
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import subprocess
import sys
from threading import Thread

import pytest
from silantui.terminal import Console, Progress, Table

from silantui import (
    AIClient,
    ChatSession,
    CommandBuilder,
    CommandManager,
    CommandRegistry,
    LiveChatDisplay,
    ModernLogger,
    SessionManager,
    UIBuilder,
    quick_command,
    register_builtin_commands,
)
from silantui.core import ConfigManager
from silantui.i18n import Translator
from silantui.ui.input_field import InputField


def test_gembench_public_contract(capsys):
    class Processor(ModernLogger):
        pass

    logger = Processor("ParallelProcessor", "info", None, False, False)
    methods = {
        name: "message"
        for name in "stage highlight success error_box section gradient_text".split()
    }
    methods.update(
        {
            name: "message args kwargs"
            for name in "debug info warning error critical exception".split()
        }
    )
    methods.update(
        print="args kwargs",
        progress="total description",
        tmp_progress="total description",
        table="title",
        file_saved="file_path file_name",
        info_panel="title message",
        banner="project_name title description font",
    )
    for name, args in methods.items():
        assert list(inspect.signature(getattr(logger, name)).parameters) == args.split()
    assert len(methods) == 19
    for fn, transient in [(logger.progress, False), (logger.tmp_progress, True)]:
        progress, task = fn(10, "Scoring")
        assert isinstance(progress, Progress)
        assert isinstance(task, int)
        assert progress.transient is transient
        assert progress.tasks[0].description == "Scoring"
        with progress:
            progress.advance(task, 4)
            progress.update(task, advance=6)
        assert progress.tasks[0].finished
    gradient = logger._create_gradient_text("GemBench")
    colors = Console(file=io.StringIO(), force_terminal=True)
    colors.print(gradient)
    assert gradient.plain == "GemBench"
    assert "38;2;65;184;131mG" in colors.file.getvalue()
    assert "38;2;101;116;205mh" in colors.file.getvalue()
    logger.banner("GemBench", "Evaluation", "Offline")
    logger.stage("Process")
    logger.section("Retrieval")
    table = logger.table("Metrics")
    assert isinstance(table, Table)
    table.add_column("Name")
    table.add_row("Recall")
    logger.print(table)
    logger.file_saved("report.xlsx", "xlsx")
    result = capsys.readouterr().out
    assert result.count("Scoring") == 1
    assert "100%" in result and "\033" not in result
    for text in ["Evaluation", "Process", "Retrieval", "Recall", "report.xlsx"]:
        assert text in result


def test_python_session_roundtrip(tmp_path):
    session = ChatSession()
    session.metadata["lang"] = "zh"
    session.add_message("user", "你好", tokens=2)
    store = SessionManager(tmp_path)
    assert isinstance(store.save(session), Path)
    assert store.load(session.session_id).to_dict() == session.to_dict()
    assert store.list_sessions()[0]["messages"] == 1
    assert (
        store.export_markdown(session.session_id).read_text()
        == session.export_markdown()
    )
    with pytest.raises(ValueError):
        store.load("../secret")
    assert store.delete(session.session_id)
    assert store.load(session.session_id) is None


def test_python_config_and_translations(tmp_path):
    cfg = ConfigManager(tmp_path)
    cfg.set_api_config("local", api_key="demo", base_url="http://localhost:8080")
    cfg.set_selected_model("dev", "local")
    cfg.add_model("dev")
    cfg.add_model("dev")
    assert cfg.get("models.available").count("dev") == 1
    assert ConfigManager(tmp_path).get_current_model_config()["api_key"] == "demo"
    cfg.auto_save = False
    cfg.set("ui.theme", "ember")
    assert ConfigManager(tmp_path).get("ui.theme") != "ember"
    cfg.save()
    assert ConfigManager(tmp_path).get("ui.theme") == "ember"
    t = Translator("zh")
    assert "欢迎" in t("welcome")
    t.add_translation("zh", "greet", "你好 {name}")
    assert t("greet", name="Silan") == "你好 Silan"
    assert Translator("zh")("greet") == "greet"


def test_command_handlers_and_profiles(tmp_path):
    reg = CommandRegistry()

    @reg.command("echo", aliases=["say"], requires_args=True)
    def echo(app, args):
        return args

    assert reg.execute("say", None, "test") == "test"
    with pytest.raises(ValueError):
        reg.execute("echo", None)
    assert reg.unregister("say")
    assert not reg.exists("echo")
    quick_command(reg, "test", echo)
    reg.register(CommandBuilder("run").handler(echo).build())
    register_builtin_commands(reg, None)
    assert reg.exists("ls") and reg.exists("q")
    assert reg.execute("run", None, "ok") == "ok"
    manager = CommandManager(tmp_path)
    manager.add_command("dev", model="test")
    manager.add_alias("sun", "theme ember")
    assert CommandManager(tmp_path).get_command("dev")["model"] == "test"
    assert manager.list_aliases()["sun"] == "theme ember"
    assert manager.remove_alias("sun")


def test_worker_can_resolve_command_registered_by_main_thread():
    registry = CommandRegistry()

    @registry.command("echo", aliases=["say"], requires_args=True)
    def echo(app, args):
        return args

    with ThreadPoolExecutor(max_workers=1) as pool:
        assert pool.submit(registry.execute, "say", None, "ok").result() == "ok"


def test_native_embedding_and_grapheme_input():
    console = Console(file=io.StringIO(), width=80, height=24, force_terminal=False)
    display = LiveChatDisplay(console=console)
    display.add_user_message("你好")
    display.start_assistant_message()
    display.append_streaming("**hello**")
    assert display.current_streaming == "**hello**"
    display.finish_assistant_message()
    assert display.messages[-1].role == "assistant"
    assert "hello" in display.layout.plain
    display.clear_messages()
    assert display.messages == []
    field = InputField()
    field.insert("你👩‍💻")
    field.backspace()
    assert field.get_value() == "你"
    UIBuilder(console=console).table("Title").add_column("Name").add_row("Alice").show()
    assert "Alice" in console.file.getvalue()


@pytest.mark.parametrize("provider", ["openai", "anthropic"])
def test_loopback_transport(provider):
    received = []

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            received.append((self.path, self.headers, data))
            if provider == "anthropic":
                item = {"delta": {"text": "好"}}
                end = '{"type":"message_stop"}'
                reply = {"content": [{"text": "好"}]}
            else:
                item = {"choices": [{"delta": {"content": "好"}}]}
                end = "[DONE]"
                reply = {"choices": [{"message": {"content": "好"}}]}
            self.send_response(200)
            self.end_headers()
            if data["stream"]:
                self.wfile.write(
                    f"data: {json.dumps(item)}\n\ndata: {end}\n\n".encode()
                )
            else:
                self.wfile.write(json.dumps(reply).encode())

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            client = AIClient(
                "fake", f"http://127.0.0.1:{server.server_port}/v1", provider=provider
            )
            assert client.chat("你好", system="sys") == "好"
            assert list(client.chat_stream("你好", system="sys")) == ["好"]
        finally:
            server.shutdown()
            thread.join()
    for path, headers, request in received:
        assert request["messages"][-1]["content"] == "你好"
        if provider == "openai":
            assert path == "/v1/chat/completions"
            assert headers["Authorization"] == "Bearer fake"
            assert request["messages"][0]["role"] == "system"
        else:
            assert path == "/v1/messages"
            assert headers["x-api-key"] == "fake"
            assert request["system"] == "sys"


def test_cli_offline_flow(tmp_path, monkeypatch):
    monkeypatch.setenv("SILANTUI_HOME", str(tmp_path))
    cmd = [sys.executable, "-B", "-m", "silantui.cli"]
    subprocess.run(cmd + ["--add-alias", "dark", "/theme ember"], check=True)
    p = subprocess.run(
        cmd + ["--demo", "--traditional"],
        input="/dark\n你好\n/bye\n",
        capture_output=True,
        text=True,
        check=True,
    )
    assert "Ember" in p.stdout and "你好" in p.stdout
    assert not (tmp_path / "sessions").exists()


def test_subclass_rotation_traceback_and_filter(tmp_path, capsys):
    output = tmp_path / "nested" / "worker.log"

    class Worker(ModernLogger):
        def __init__(self, *, workers):
            ModernLogger.__init__(
                self,
                "worker",
                "warning",
                output,
                show_path=True,
                max_bytes=1,
                backup_count=2,
            )
            self.workers = workers

    worker = Worker(workers=4)
    worker.info("filtered")
    worker.warning("[yellow]Worker %d[/yellow]", worker.workers)
    worker.error("Failed %(entry)s", {"entry": "item"})
    try:
        raise ValueError("bad row")
    except ValueError:
        worker.exception("Parsing failed")
    assert "worker - WARNING - Worker 4" in Path(str(output) + ".2").read_text()
    assert "worker - ERROR - Failed item" in Path(str(output) + ".1").read_text()
    assert "ValueError: bad row" in output.read_text()
    assert not Path(str(output) + ".3").exists()
    final = capsys.readouterr().out
    assert "test_bindings.py" in final and "filtered" not in final
    assert "\033" not in final and "[yellow]" not in final


def test_live_output_preserves_records_and_final_stream():
    logger = ModernLogger()
    out = io.StringIO()
    logger.console = Console(file=out, force_terminal=True, width=72)
    with logger.progress_bar(3, "Rank") as (progress, task):
        progress.update(task, completed=2)
        logger.warning("Retrying")
        assert out.getvalue().split("Retrying")[-1].count("Rank") == 1
        progress.advance(task)
    assert out.getvalue().count("Retrying") == 1
    assert "100%" in out.getvalue()
    with logger.stream(
        annotated_tags=("answer",), vue_styles={"inside": "#abcdef"}
    ) as stream:
        stream.update_text('<answer id="1">done</answer>', 0.04)
    assert "38;2;171;205;239mdone" in out.getvalue()
    logger.console = Console(file=io.StringIO(), force_terminal=False, width=40)
    with logger.stream() as stream:
        stream.update_text("<product>pen", 0.1)
        stream.update_text("<product>pen</product>", 0.25)
    final = logger.console.file.getvalue()
    assert final.count("pen") == 1 and "Elapsed: 0.25s" in final
    assert "\033" not in final


def test_no_runtime_python_dependencies():
    subprocess.run(
        [
            sys.executable,
            "-B",
            "-c",
            """
import sys
from silantui import ModernLogger
assert not {"silantui.ui", "silantui.integrations", "silantui.core"}.intersection(sys.modules)
from silantui.terminal import Table, Console, Progress
assert not {'rich', 'pyfiglet'}.intersection(sys.modules)
assert all(t.__module__ == 'silantui._native' for t in (Table, Console, Progress))
assert type(ModernLogger().console) is Console
""",
        ],
        check=True,
    )


def test_live_screen_restoration_and_numeric_headers():
    from silantui.terminal import Live

    output = io.StringIO()
    console = Console(file=output, force_terminal=True)
    with pytest.raises(RuntimeError):
        with Live("Initial", console=console, screen=True) as live:
            live.update("Updated")
            raise RuntimeError("cancel")
    assert "Updated" in output.getvalue()
    assert output.getvalue().endswith("\033[?25h\033[?1049l")
    output = io.StringIO()
    console = Console(file=output, force_terminal=False)
    table = Table(title="Evaluation results")
    table.add_column("ID")
    table.add_column("Score")
    table.add_row("A", "0.94")
    with Live("Initial", console=console) as live:
        live.update(table)
    assert "Initial" not in output.getvalue()
    lines = output.getvalue().splitlines()
    assert lines[1].index("Score") + 5 == lines[3].index("0.94") + 4


def test_embedding_log_name_is_instance_local(tmp_path):
    path = tmp_path / "embedding.log"
    embedder = ModernLogger("ParallelProcessor", log_file=path)
    other = ModernLogger("ParallelProcessor")
    embedder.logger.name = "Embedding-MiniLM"
    embedder.info("Loaded")
    assert " - Embedding-MiniLM - INFO - Loaded" in path.read_text()
    assert other.logger.name == "ParallelProcessor"


def test_grouped_replay_layout():
    from silantui.logging import ProgressGroups

    log = ModernLogger()
    out = io.StringIO()
    log.console = Console(file=out, width=94, force_terminal=False)
    log.banner("GEM-Bench", "LM-Market", "Offline", font="compact")
    log.metadata([("Model", "MiniLM"), ("Workers", "4")])
    groups = ProgressGroups(
        "Embedding", [("One", 1), ("Two", 1)], "responses", "Sentences"
    )
    with pytest.raises(ValueError):
        log.progress(3, groups)
    p, task = log.progress(2, groups)
    with p:
        groups.advance("One", 11)
        log.warning("Needs two sentences")
        groups.advance("Two", 7)
        p.update(task, completed=2)
    table = log.table("Mean scores")
    table.add_column("Solution")
    table.add_column("Score", justify="right")
    table.add_row("Two", "89")
    log.print(table)
    lines = out.getvalue().splitlines()
    assert all(not x or x.startswith("  ") for x in lines)
    assert sum("Needs two sentences" in x for x in lines) == 1
    assert any("100.0%" in x for x in lines)
    assert any("One" in x and x.endswith("11") for x in lines)
    assert all(len(x) <= 92 for x in lines)


def test_default_banner_keeps_gradient_and_centered_summary():
    import re

    out = io.StringIO()
    log = ModernLogger()
    log.console = Console(file=out, width=94, force_terminal=True)
    log.banner("GemBench", "Offline evaluation", "LM-Market   /   400 saved responses")
    log.metadata([("Model", "all-MiniLM-L6-v2"), ("Dimensions", "384")])
    raw = out.getvalue()
    art, panel = raw.split("╭", 1)
    assert len(art.splitlines()) >= 5
    assert len(set(re.findall(r"38;2;\d+;\d+;\d+m", art))) > 10
    assert re.sub(r"\x1b\[[0-9;]*m", "", art).rstrip(" ").endswith("\n\n")
    top, body, bottom, metadata = re.sub(r"\x1b\[[0-9;]*m", "", panel).splitlines()
    assert metadata.index("Model") == body.index("LM-Market")
    left, right = top.split(" Offline evaluation ")
    assert abs(left.count("─") - right.count("─")) <= 1
    assert body.startswith("  │ LM-Market   /   400 saved responses")
    assert body.endswith(" │") and bottom.startswith("  ╰") and bottom.endswith("╯")


@pytest.mark.parametrize("width", [42, 71, 72, 94])
def test_summary_frame_and_progress_track_share_edges(width):
    from silantui.logging import ProgressGroups

    out = io.StringIO()
    log = ModernLogger()
    log.console = Console(file=out, width=width, force_terminal=False)
    log.banner("GemBench", "Offline evaluation", "LM-Market")
    log.metadata([("Model", "all-MiniLM-L6-v2"), ("CPU workers", "4")])
    groups = ProgressGroups(
        "Sentence embeddings", [("Ad-Chat", 1)], "responses", "Sentences"
    )
    progress, task = log.progress(1, groups)
    with progress:
        groups.advance("Ad-Chat", 1)
        progress.update(task, completed=1)
    lines = out.getvalue().splitlines()
    body = next(line for line in lines if "LM-Market" in line)
    heading = next(line for line in lines if "Sentence embeddings" in line)
    metadata = next(line for line in lines if "Model" in line)
    track = lines[lines.index(heading) + 1]
    assert body.index("LM-Market") == metadata.index("Model")
    assert body.index("│") == heading.index("Sentence") == track.index("╺")
    assert body.rindex("│") == track.index("╸") == width - 1 - body.index("│")


def test_section_restarts_steps_per_logger():
    out = io.StringIO()
    log, other = ModernLogger(), ModernLogger()
    log.console = other.console = Console(file=out, width=48, force_terminal=False)
    log.section("Evaluation")
    log.step("Encode")
    other.step("Initialize")
    log.info("Ready")
    log.step("Score")
    log.section("Results")
    log.step("Publish")
    lines = out.getvalue().splitlines()
    assert lines[0].startswith(" Evaluation  ─")
    assert [line.strip() for line in lines if "Step" in line] == [
        "Step 01   Encode",
        "Step 01   Initialize",
        "Step 02   Score",
        "Step 01   Publish",
    ]


def test_default_log_and_resume_after_interruption(monkeypatch, tmp_path):
    from silantui.logging import ProgressGroups

    monkeypatch.setenv("SILANTUI_HOME", str(tmp_path))
    log = ModernLogger("offline")
    path = Path(log.log_path)
    assert path.parent == tmp_path / "logs"
    log.console = Console(file=io.StringIO(), width=94, force_terminal=True)
    log.section("Processing")
    log.step("Encode")
    log.info("Starting")
    log.print("[bold]Saved responses[/bold]")
    groups = ProgressGroups("Embedding", [("A", 2), ("B", 1)])
    progress, task = log.progress(3, groups)
    with pytest.raises(KeyboardInterrupt), progress:
        groups.advance("B", 12)
        progress.advance(task)
        raise KeyboardInterrupt
    saved = path.read_text(encoding="utf-8")
    assert "Starting" in saved and "Saved responses" in saved and "\x1b" not in saved
    restored = ModernLogger.resume(path)
    assert (restored.name, restored.current_section, restored.step_number) == (
        "offline",
        "Processing",
        1,
    )
    progress, task = restored.resume_progress()
    assert progress.tasks[task].completed == 1
    assert progress.groups.counts == [("A", 0, 0), ("B", 1, 12)]
    with progress:
        for _ in range(2):
            progress.groups.advance("A", 4)
            progress.advance(task)
    restored.step("Score")
    assert restored.step_number == 2
    assert ModernLogger.resume(path).resume_progress() is None
    assert path.read_text(encoding="utf-8").startswith(saved)
    assert ModernLogger(persist=False).log_path is None


def test_resume_after_hard_exit(tmp_path):
    path = tmp_path / "job.log"
    subprocess.run(
        [
            sys.executable,
            "-B",
            "-c",
            """
import os,sys
from silantui import ModernLogger
log = ModernLogger(log_file=sys.argv[1])
p, task = log.progress(10, "Encode")
p.start()
p.advance(task, 7)
p.checkpoint()
os._exit(0)
""",
            str(path),
        ],
        check=True,
    )
    restored = ModernLogger.resume(path)
    progress, task = restored.resume_progress()
    assert progress.tasks[task].completed == 7
    with progress:
        progress.advance(task, 3)
    assert "100%" in path.read_text(encoding="utf-8")
    assert restored.resume_progress() is None
    Path(str(path) + ".state.json").write_text("{}", encoding="utf-8")
    with pytest.raises(OSError):
        ModernLogger.resume(path)


def test_terminal_resize_while_workers_are_idle():
    from time import monotonic, sleep
    from silantui.logging import ProgressGroups

    stream = io.StringIO()
    log = ModernLogger(persist=False)
    log.console = Console(file=stream, width=94, height=30, force_terminal=True)
    groups = ProgressGroups("Encoding", [("A", 2), ("B", 1)])
    p, task = log.progress(3, groups)

    def wait_for(text, marker):
        deadline = monotonic() + 2
        while text not in stream.getvalue()[marker:]:
            assert monotonic() < deadline, stream.getvalue()[marker:]
            sleep(0.02)

    with p:
        groups.advance("B", 3)
        p.advance(task)
        wait_for("33.3%", 0)
        marker = stream.tell()
        log.console.height = 6
        log.console.width = 34
        wait_for("33%", marker)
        assert "Group" not in stream.getvalue()[marker:]
        marker = stream.tell()
        log.console.height = 28
        log.console.width = 88
        wait_for("Group", marker)
        assert "33.3%" in stream.getvalue()[marker:]
        assert p.tasks[task].completed == 1


def test_burst_updates_do_not_render_each_item():
    log = ModernLogger(persist=False)
    stream = io.StringIO()
    log.console = Console(file=stream, width=80, force_terminal=True)
    with log.progress_bar(10000, "Batch") as (progress, task):
        for _ in range(10000):
            progress.advance(task)
    text = stream.getvalue()
    assert "10000/10000" in text and text.count("Batch") < 100


def test_section_fill_and_step_alignment(tmp_path, monkeypatch):
    import base64
    import re
    import zlib

    monkeypatch.setenv("SILANTUI_GRAPHICS", "kitty")
    log = ModernLogger(log_file=tmp_path / "evaluation.log")
    output = io.StringIO()
    log.console = Console(file=output, width=94, force_terminal=True)
    log.section("Evaluation pipeline")
    log.step("Encode")
    row, gap, step = output.getvalue().splitlines()
    assert gap == ""
    title, base = row.split("\x1b[20D")
    assert base.endswith("\x1b[20C")
    assert "48;2;" not in title and "c=90,r=1,z=-1,C=1,q=2" in base
    title, step = (re.sub(r"\x1b\[[0-9;]*m", "", line) for line in (title, step))
    assert title.strip() == "Evaluation pipeline"
    # Step aligns to the tab's edge. Only the text inside the tab is padded.
    assert step.index("❯ 01") == 2
    assert title.index("Evaluation") == step.index("❯ 01") + 1
    chunks = re.findall(r"\x1b_G[^;]+;([^\x1b]+)\x1b\\", base)
    assert chunks and all(len(chunk) <= 4096 for chunk in chunks)
    pixels = zlib.decompress(base64.b64decode("".join(chunks)))
    w, h = map(int, re.search(r"s=(\d+),v=(\d+),", base).groups())
    assert len(pixels) == 4 * w * h

    # Only the baseline continues past the tab. It spans the sloped join
    # without a gap, a darker overlap or a second stroke at mid-height.
    # The tab stroke and rule end at the same cell centers as panel borders.
    half_cell = w // 90 // 2
    edges = []
    for y in range(h):
        alpha = pixels[4 * w * y + 3 : 4 * w * (y + 1) : 4]
        assert not any(alpha[-half_cell:])
        if y == h // 2:
            assert next(i for i, a in enumerate(alpha) if a) == half_cell - 1
        if y >= h - 3:
            assert min(alpha[w // 10 : -half_cell]) == alpha[-half_cell - 1] > 0
            if y == h - 2:
                assert alpha[-half_cell - 1] == 255
            continue
        assert alpha[-1] == 0
        if 255 not in alpha:
            continue
        left = alpha.index(255)
        right = w - 1 - alpha[::-1].index(255)
        assert all(a == 255 for a in alpha[left : right + 1])
        assert 0 < left < right < w - 1
        if h // 4 <= y < 3 * h // 4:
            edges.append(right)
            outline = 4 * (w * y + right + 1)
            assert pixels[outline + 2] > 100
    assert len(edges) == h // 2
    assert all(0 <= b - a <= 1 for a, b in zip(edges, edges[1:]))
    assert edges[-1] - edges[0] > len(edges) // 2

    saved = (tmp_path / "evaluation.log").read_text(encoding="utf-8")
    assert saved.splitlines()[0] == "Evaluation pipeline"
    assert "\x1b" not in saved


@pytest.mark.parametrize(
    "tty,width,graphics", [(False, 94, "kitty"), (True, 12, "kitty"), (True, 94, "off")]
)
def test_section_plain_terminals_do_not_receive_graphics(
    monkeypatch, tty, width, graphics
):
    monkeypatch.setenv("SILANTUI_GRAPHICS", graphics)
    log = ModernLogger(persist=False)
    out = io.StringIO()
    log.console = Console(file=out, width=width, force_terminal=tty)
    log.section("Evaluation")
    text = out.getvalue()
    assert "Evaluation" in text and "SECTION" not in text and "\x1b_G" not in text
    assert len(text.splitlines()) == 1


def test_domain_logger_resumes_with_constructor_options(tmp_path, capsys):
    class JobLogger(ModernLogger):
        def __init__(self, *, dataset, **options):
            super().__init__("job", **options)
            self.dataset = dataset

        def encode(self):
            self.step(f"Encode {self.dataset}")

    path = tmp_path / "job.log"
    first = JobLogger(dataset="dev", log_file=path)
    first.section("Evaluation")
    first.encode()
    first.stage("Checkpoint")
    assert first.step_number == 1
    second = JobLogger.resume(path, dataset="test")
    assert second.current_section == "Evaluation"
    second.encode()
    assert "Step 02   Encode test" in capsys.readouterr().out
    assert "Encode test" in path.read_text(encoding="utf-8")


def test_public_exports_and_version():
    import silantui

    assert set(silantui.__all__).issubset(dir(silantui))
    assert all(getattr(silantui, key) is not None for key in silantui.__all__)
    assert ConfigManager.DEFAULT_CONFIG["metadata"]["version"] == silantui.__version__
    assert silantui.ModernLogger is ModernLogger


@pytest.mark.parametrize("width,margin", [(30, 0), (42, 1), (112, 2)])
def test_action_owns_its_view_and_preserves_failures(width, margin, tmp_path):
    import re

    stream = io.StringIO()
    path = tmp_path / "run.log"
    log = ModernLogger(log_file=path)
    log.console = Console(file=stream, width=width, height=14, force_terminal=True)
    log.section("Evidence")
    with log.action("Read", next_step="Compare"):
        assert log.step_number == 1
        with pytest.raises(OSError):
            with log.action("Nested"):
                pytest.fail("nested action started")
        with log.experiment("Source") as view:
            view.metrics({"Charts": 10})
            live = re.sub(r"\x1b\[[0-9;]*m", "", stream.getvalue())
            assert "\n\n" + " " * margin + "❯ 01  Read" in live
            assert "\n\n" + " " * margin + "○ 02  Compare" in live
            assert "✓ 01" not in live
    assert "✓ 01" in stream.getvalue()
    with pytest.raises(KeyboardInterrupt):
        with log.action("Compare"):
            with log.progress_bar(2, "Charts") as (progress, task):
                progress.advance(task)
                raise KeyboardInterrupt
    with log.action("Recover"):
        pass
    output = stream.getvalue()
    assert "× 02" in output and "✓ 02" not in output and "✓ 03" in output
    assert log.step_number == 3
    saved = path.read_text()
    assert "Step 01 completed" in saved and "Step 02 failed" in saved
    assert all(mark not in saved for mark in "❯○✓×\x1b")
    assert saved.count("Compare") == 1


def test_step_preview_never_advances_counter_or_appears_in_pipes():
    stream = io.StringIO()
    log = ModernLogger(persist=False)
    log.console = Console(file=stream, force_terminal=False)
    with pytest.raises(ValueError, match="invalid"):
        with log.action("Read", next_step="Skip"):
            raise ValueError("invalid")
    with log.action("Retry"):
        pass
    assert "Skip" not in stream.getvalue()
    assert "\x1b" not in stream.getvalue()
    assert "Step 01 failed" in stream.getvalue()
    assert "Step 02   Retry" in stream.getvalue()


def test_numbered_outline_survives_actions_and_resume(tmp_path):
    path = tmp_path / "outline.log"
    log = ModernLogger(log_file=path)
    log.console = Console(file=io.StringIO(), width=80, force_terminal=True)
    assert log.heading_number == ""
    log.chapter("Learn")
    assert log.heading_number == "1"
    with pytest.raises(ValueError, match="chapter and section"):
        log.subsection("Missing parent")
    log.section("Published charts")
    assert log.heading_number == "1.1"
    log.subsection("Source")
    with log.action("Read", next_step="Compare"):
        for change in (log.chapter, log.section, log.subsection):
            with pytest.raises(OSError, match="running step"):
                change("Blocked")
        log.stage("Ready")
    assert (log.heading_number, log.step_number) == ("1.1.1", 1)

    log = ModernLogger.resume(path)
    assert log.current_chapter == "Learn"
    assert log.current_section == "Published charts"
    assert log.current_subsection == "Source"
    assert (log.heading_number, log.step_number) == ("1.1.1", 1)
    log.step("Compare")
    assert log.step_number == 2
    log.subsection("Entities")
    assert (log.heading_number, log.step_number) == ("1.1.2", 0)
    log.section("Replay")
    assert (log.heading_number, log.current_subsection) == ("1.2", "")
    log.subsection("Rules")
    assert log.heading_number == "1.2.1"
    log.chapter("Verify")
    assert (log.heading_number, log.current_section, log.current_subsection) == ("2", "", "")
    log.section("Checks")
    assert log.heading_number == "2.1"
    saved = path.read_text(encoding="utf-8")
    assert "1  Learn\n1.1  Published charts\n1.1.1  Source\n" in saved
    assert "Step 02   Compare" in saved and "1.1.2  Entities" in saved
    assert "\x1b" not in saved and "Blocked" not in saved and "Missing parent" not in saved


@pytest.mark.parametrize("width,margin", [(31, 0), (60, 1), (112, 2)])
def test_only_chapters_use_graphics_in_a_numbered_outline(monkeypatch, tmp_path, width, margin):
    import re

    monkeypatch.setenv("SILANTUI_GRAPHICS", "kitty")
    path = tmp_path / "chapters.log"
    stream = io.StringIO()
    log = ModernLogger(log_file=path)
    log.console = Console(file=stream, width=width, force_terminal=True)
    log.chapter("学习")
    log.section("Evidence")
    log.subsection("Charts")
    log.step("Read")
    log.subsection("Rules")
    log.section("Results")
    log.chapter("Verify")
    rows = stream.getvalue().splitlines()
    assert [i for i, row in enumerate(rows) if "\x1b_G" in row] == [0, 11]
    assert rows[0].count("a=T,") == 1
    assert f"c={width - 2 * margin},r=1,z=-1,C=1,q=2" in rows[0]
    assert "\x1b[8D" in rows[0] and rows[0].endswith("\x1b[8C")
    assert "48;2;" not in stream.getvalue()
    assert [i for i, row in enumerate(rows) if not row] == [1, 4, 6, 8, 10]
    plain = [re.sub(r"\x1b\[[0-9;]*m", "", row) for row in rows]
    assert plain[0].startswith(" " * (margin + 1) + "1  学习")
    assert plain[2].startswith(" " * margin + "1.1  Evidence  ─")
    assert plain[2].endswith("╴")
    assert plain[3] == " " * margin + "1.1.1  Charts"
    assert "\x1b[1m" in rows[2] and "\x1b[1m" not in rows[3]
    assert plain[5].startswith(" " * margin + "❯ 01  Read")
    assert plain[7].strip() == "1.1.2  Rules"
    assert path.read_text(encoding="utf-8").splitlines() == [
        "1  学习", "1.1  Evidence", "1.1.1  Charts", " " * margin + "Step 01   Read",
        "1.1.2  Rules", "1.2  Results", "2  Verify",
    ]
