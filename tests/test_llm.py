"""CLI, profiles and callable models use the same connection without a live API."""

from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
import subprocess
import sys
from threading import Thread

import pytest

from silantui import CommandManager, LLM


@pytest.fixture(autouse=True)
def isolated(tmp_path, monkeypatch):
    for key in (
        "SILANTUI_MODEL",
        "SILANTUI_USER",
        "SILANTUI_PROVIDER",
        "SILANTUI_BASE_URL",
        "SILANTUI_TOKEN",
        "LLM_API_KEY",
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
    ):
        monkeypatch.delenv(key, raising=False)
    monkeypatch.setenv("SILANTUI_HOME", str(tmp_path))
    monkeypatch.setenv("LAB_TOKEN", "test-secret")
    monkeypatch.setenv("PYTHONIOENCODING", "utf-8")


@pytest.fixture
def api():
    requests = []

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            requests.append((self.path, self.headers, data))
            if data["model"] == "denied":
                self.send_error(401, "test-secret")
                return
            answer = data["model"] + "/" + data["messages"][-1]["content"]
            self.send_response(200)
            self.end_headers()
            if data["stream"]:
                for part in [data["model"], "/done"]:
                    chunk = {"choices": [{"delta": {"content": part}}]}
                    self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
                if data["model"] == "broken":
                    return
                self.wfile.write(b"data: [DONE]\n\n")
            else:
                obj = {
                    "choices": [{"message": {"content": answer}}],
                    "content": [{"text": answer}],
                }
                self.wfile.write(json.dumps(obj).encode())

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}/v1", requests
        finally:
            server.shutdown()
            thread.join()


def cli(*args, stdin="", ok=True):
    result = subprocess.run(
        [sys.executable, "-m", "silantui.cli", *args],
        input=stdin,
        capture_output=True,
        encoding="utf-8",
        timeout=15,
    )
    assert (result.returncode == 0) == ok, result.stderr
    assert "test-secret" not in result.stdout + result.stderr
    return result.stdout if ok else result.stderr


def configure(url):
    cli(
        "configure",
        "--model",
        "normal",
        "--user",
        "researcher",
        "--base-url",
        url,
        "--token-env",
        "LAB_TOKEN",
    )


def test_saved_defaults_named_command_and_stream(api, tmp_path):
    url, requests = api
    configure(url)
    cli("command", "review", "--model", "careful", "--system", "Find issues")
    assert cli("ask", "原始") == "normal/原始\n"
    assert cli("submit", "--profile", "review", stdin="a\nb") == "careful/a\nb\n"
    assert (
        cli("--profile", "review", "ask", "--model", "fast", "--stream", "one")
        == "fast/done\n"
    )
    assert cli("run", "review", "diff") == "careful/diff\n"
    review = LLM.load("review")
    assert (review.user, review.base_url, review.model) == (
        "researcher",
        url,
        "careful",
    )
    assert review("one") == "careful/one"
    assert review.submit("two", model="fast") == "fast/two"
    assert list(review.stream("three")) == ["careful", "/done"]
    assert LLM()("four") == "normal/four"
    for path, headers, body in requests:
        assert path == "/v1/chat/completions"
        assert headers["Authorization"] == "Bearer test-secret"
        assert body["user"] == "researcher"
        if body["model"] == "normal":
            assert len(body["messages"]) == 1
        else:
            assert len(body["messages"]) == 2
            assert body["messages"][0] == {"role": "system", "content": "Find issues"}
    assert {p.name for p in tmp_path.iterdir()} == {"config.json", "commands.json"}
    for path in tmp_path.iterdir():
        assert b"test-secret" not in path.read_bytes()


def test_concurrent_overrides_and_command_manager(api, monkeypatch):
    url, requests = api
    monkeypatch.setenv("SILANTUI_BASE_URL", url)
    monkeypatch.setenv("SILANTUI_MODEL", "default")
    monkeypatch.setenv("SILANTUI_TOKEN", "test-secret")
    CommandManager().add_command("check", system="Check rows")
    check = LLM.load("check")
    with ThreadPoolExecutor(4) as pool:
        jobs = [pool.submit(check, str(i), model=f"m{i}") for i in range(8)]
        assert [job.result() for job in jobs] == [f"m{i}/{i}" for i in range(8)]
    assert check.submit("last") == "default/last"
    assert len(requests) == 9
    assert all(
        request[2]["messages"][0]["content"] == "Check rows" for request in requests
    )


def test_endpoint_isolation_and_anthropic(api, monkeypatch):
    url, requests = api
    configure(url)
    other = LLM(base_url=url + "/other", model="other")
    assert other("input") == "other/input"
    assert "Authorization" not in requests[-1][1] and "user" not in requests[-1][2]
    model = LLM(
        provider="anthropic",
        base_url=url,
        model="claude",
        token="explicit",
        system="Check",
        user="anon",
    )
    assert model("a") == "claude/a"
    path, headers, data = requests[-1]
    assert path == "/v1/messages" and headers["x-api-key"] == "explicit"
    assert data["system"] == "Check" and data["metadata"]["user_id"] == "anon"
    monkeypatch.delenv("LAB_TOKEN")
    with pytest.raises(ValueError, match="unset"):
        LLM()
    assert LLM(token="explicit")("ok") == "normal/ok"


def test_invalid_configuration_and_errors(api, tmp_path):
    url, requests = api
    cli("configure", "--model", "m", "--api-key", "test-secret", ok=False)
    cli(
        "configure", "--model", "m", "--base-url", url + "?secret=test-secret", ok=False
    )
    assert not (tmp_path / "config.json").exists()
    assert "Missing API token" in cli("ask", "hello", ok=False)
    configure(url)
    assert "Unknown model profile" in cli("ask", "--profile", "typo", "hi", ok=False)
    assert "nonempty" in cli("ask", stdin=" ", ok=False)
    with pytest.raises(ValueError):
        LLM(provider="typo")
    assert not requests
    assert "HTTP 401" in cli("ask", "--model", "denied", "hi", ok=False)
    assert len(requests) == 1


def test_python_defaults_are_shared_with_cli(api, tmp_path):
    url, requests = api
    (tmp_path / "config.json").write_text('{"ui":{"theme":"custom"}}')
    LLM.configure("small", user="batch", base_url=url, token_env="LAB_TOKEN")
    assert cli("ask", "abc") == "small/abc\n"
    assert requests[-1][2]["user"] == "batch"
    assert requests[-1][1]["Authorization"] == "Bearer test-secret"
    assert json.loads((tmp_path / "config.json").read_text())["ui"]["theme"] == "custom"
    assert "small/done" in cli("--traditional", stdin="hello\n")
    assert requests[-1][2]["stream"] is True


def test_override_keeps_ambient_token_at_original_endpoint(api, monkeypatch):
    url, requests = api
    monkeypatch.setenv("SILANTUI_BASE_URL", url)
    monkeypatch.setenv("SILANTUI_TOKEN", "test-secret")
    monkeypatch.setenv("SILANTUI_USER", "original")
    LLM(base_url=url + "/elsewhere", model="other")("hello")
    _, headers, body = requests[-1]
    assert "Authorization" not in headers and "user" not in body
    LLM(base_url=url + "/", model="normal")("hello")
    assert requests[-1][1]["Authorization"] == "Bearer test-secret"


def test_file_reference_and_rotation(api, tmp_path, monkeypatch):
    url, requests = api
    file = tmp_path / "project.env"

    def save(root, key):
        file.write_text(
            f'export LAB_BASE_URL="{root}"\nLAB_API_KEY={key}\nIGNORED_ENV=private\n'
        )

    save(url, "test-secret")
    cli("configure", "--model", "fast", "--env-file", str(file), "--env-prefix", "LAB")
    assert b"test-secret" not in (tmp_path / "config.json").read_bytes()
    monkeypatch.setenv("LAB_API_KEY", "unrelated")
    assert LLM.load()("text") == "fast/text"
    assert requests[-1][1]["Authorization"] == "Bearer test-secret"
    assert os.environ["LAB_API_KEY"] == "unrelated"
    save(url, "rotated")
    assert cli("ask", "--no-stream", "next") == "fast/next\n"
    assert requests[-1][1]["Authorization"] == "Bearer rotated"
    save(url + "/other", "test-secret")
    assert "API root changed" in cli("ask", "blocked", ok=False)
    file.write_text('LAB_API_KEY="test-secret')
    cli("ask", "broken", ok=False)
    file.unlink()
    cli("ask", "missing", ok=False)
    assert len(requests) == 2


@pytest.mark.skipif(os.name != "posix", reason="Requires a pseudo-terminal")
def test_automatic_streaming_in_terminal(api):
    import pty

    url, requests = api
    configure(url)
    master, slave = pty.openpty()
    try:
        for flags, expected in [([], True), (["--no-stream"], False)]:
            subprocess.run(
                [sys.executable, "-m", "silantui.cli", "ask", "test", *flags],
                stdout=slave,
                check=True,
                timeout=12,
            )
            assert requests[-1][2]["stream"] is expected
    finally:
        os.close(master)
        os.close(slave)
    assert cli("ask", "test") == "normal/test\n"
    assert requests[-1][2]["stream"] is False
    cli("ask", "test", "--stream", "--no-stream", ok=False)
    assert len(requests) == 3


def rpc(method, id=None, **params):
    obj = dict(jsonrpc="2.0", method=method, params=params)
    if id is not None:
        obj["id"] = id
    return json.dumps(obj) + "\n"


def start():
    return rpc(
        "initialize",
        1,
        protocolVersion="2025-11-25",
        capabilities={},
        clientInfo={"name": "tests", "version": "1"},
    ) + rpc("notifications/initialized")


def test_mcp_stream_and_complete_replies(api, tmp_path, monkeypatch):
    url, requests = api
    configure(url)
    cli("command", "review", "--system", "Check input", "--model", "careful")
    monkeypatch.setenv("SILANTUI_HOME", str(tmp_path / "other"))
    stdin = start() + rpc("tools/list", 2)
    stdin += rpc(
        "tools/call",
        "a",
        name="ask",
        arguments={"prompt": "a"},
        _meta={"progressToken": 0},
    )
    stdin += rpc(
        "tools/call",
        "b",
        name="ask",
        arguments={"prompt": "b", "stream": False},
        _meta={"progressToken": "static"},
    )
    stdin += rpc(
        "tools/call", "c", name="ask", arguments={"prompt": "c", "stream": True}
    )
    stdin += rpc("ping", 9)
    text = cli("mcp", "--config-dir", str(tmp_path), "--profile", "review", stdin=stdin)
    rows = [json.loads(line) for line in text.splitlines()]
    assert all(row["jsonrpc"] == "2.0" for row in rows)
    assert rows[0]["result"]["protocolVersion"] == "2025-11-25"
    assert [item["name"] for item in rows[1]["result"]["tools"]] == ["ask"]
    assert [r.get("id") for r in rows] == [1, 2, None, None, "a", "b", "c", 9]
    progress = rows[2:4]
    assert all(
        r["method"] == "notifications/progress" and r["params"]["progressToken"] == 0
        for r in progress
    )
    assert [r["params"]["progress"] for r in progress] == [1, 2]
    fragments = "".join(r["params"]["message"] for r in progress)
    assert [r["result"]["content"][0]["text"] for r in rows[4:7]] == [
        fragments,
        "careful/b",
        "careful/done",
    ]
    assert [body["stream"] for _, _, body in requests] == [True, False, True]
    assert all(
        body["messages"][0]["content"] == "Check input" for _, _, body in requests
    )


def test_mcp_no_untrusted_overrides_or_partial_success(api):
    url, requests = api
    configure(url)
    stdin = "invalid json\n" + rpc("tools/list", 0) + start()
    stdin += rpc(
        "tools/call",
        2,
        name="ask",
        arguments={"prompt": "a", "base_url": url + "/outside"},
    )
    stdin += rpc("tools/call", name="ask", arguments={"prompt": "a"})
    stdin += rpc("not/implemented", 3)
    stdin += rpc("tools/call", 4, name="ask", arguments={"prompt": "b", "stream": True})
    stdin += rpc("ping", 5)
    out = cli("mcp", "--model", "broken", stdin=stdin)
    rows = [json.loads(line) for line in out.splitlines()]
    assert [r["error"]["code"] for r in rows if "error" in r] == [
        -32700,
        -32002,
        -32602,
        -32601,
    ]
    assert len(requests) == 1
    assert rows[-2]["result"]["isError"] and rows[-2]["id"] == 4
    assert "broken" not in out and rows[-1]["result"] == {}
