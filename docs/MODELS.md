# Model commands

Install `python -m pip install silantui==1.6.0` for the Python API and the `silantui` command. The [standalone CLI](https://github.com/Qingbolan/silantui/releases/tag/v1.6.0) also includes the MCP server.

## Set up one endpoint

Set `LAB_TOKEN` in your shell or CI secret store. Replace the example URL and model identifiers with values from your service. Use a pseudonymous ID for `--user`. It identifies the caller to the service and grants no access.

```sh
silantui configure --provider openai --base-url https://models.example.org/v1 \
  --token-env LAB_TOKEN --user evaluation --model fast
silantui ask "Summarize this result in one sentence. 92 of 100 tests passed."
silantui ask --model careful --stream "List the checks needed before a release."
```

An OpenAI-compatible service receives a POST to `<base-url>/chat/completions` with a Bearer token and optional `user`. For Anthropic, use `--provider anthropic`. The client posts to `/v1/messages`, sends `x-api-key` and places the user in `metadata.user_id`. You can omit the base URL for the built-in endpoints. Use HTTPS for remote services.

You can also set the same defaults from Python.

```python
from silantui import LLM

LLM.configure("fast", user="evaluation", base_url="https://models.example.org/v1",
              token_env="LAB_TOKEN")
```

`configure` replaces the connection defaults in the `llm` section of `$SILANTUI_HOME/config.json`. The directory defaults to `~/.silantui`. Only the name of the token variable is saved. A missing named variable fails before any network request. A new handle reads the current configuration and token. Existing handles keep their settings.

## Use a project's existing environment file

Choose a **trusted** file explicitly. If it contains `LAB_BASE_URL` and `LAB_API_KEY`, use the prefix `LAB`. Supply the model ID separately. To keep the connection separate from other projects, choose a dedicated settings directory before configuration.

```sh
export SILANTUI_HOME="$HOME/.silantui-lab"
silantui configure --env-file /path/to/project/.env --env-prefix LAB --model fast
silantui ask "Return three colors."
silantui ask --no-stream "Return three colors."
```

SilanTUI records the absolute file path, endpoint, model and variable name. It reads the token from that file when a handle is loaded. Other entries stay out of the process environment. Restart long-lived clients after rotating the key. If the API root changes, run `configure` again. No parent directory is searched for credentials.

## Choose how to receive the reply

| Caller | Default | Override |
| --- | --- | --- |
| `silantui ask` and `silantui run` with terminal stdout | Stream as text arrives | `--no-stream` |
| CLI with redirected stdout | One complete answer | `--stream` |
| Python | `model(prompt)` and `model.submit(prompt)` return a string | Iterate over `model.stream(prompt)` |
| MCP tool | Stream when the client supplies a progress token, otherwise wait | Set `stream` to true or false |

Streaming gives the caller a chance to display early text. It does not guarantee lower latency. If a stream fails, discard any partial text.

## Turn an instruction into a reusable command

```sh
silantui command review --model careful --system "Identify regressions. Cite the affected test."
silantui run review "The parser failed on empty input."
silantui run review --model fast --stream < failures.txt
```

Run `command` once per name. It adds an entry to `commands.json`. Use `CommandManager().add_command("review", model="careful", system="...")` in Python to create or update the same entry. Instructions are stored as plain text. Keep secrets out of them.

`ask` (alias `submit`) and `run` send one request. A missing prompt reads stdin until EOF in a pipe. A blank prompt fails. Only the answer is printed to stdout. Errors go to stderr with a nonzero exit status. These commands do not create chat sessions or transcripts. With `--stream`, a failed request can leave a partial response on stdout. To keep conversation history, start the interactive workspace with `silantui --profile review` and use `/model NAME` to switch models.

## Load once and call from workers

```python
from concurrent.futures import ThreadPoolExecutor
from silantui import LLM

review = LLM.load("review")
answer = review("Case 1 timed out.")
other = review.submit("Case 2 returned no rows.", model="fast")

with ThreadPoolExecutor(max_workers=2) as pool:
    jobs = [pool.submit(review, text) for text in ("Missing ID", "Duplicate ID")]
    answers = [job.result() for job in jobs]

for chunk in review.stream("Compare these failures. " + str(answers)):
    print(chunk, end="", flush=True)
```

`LLM.load()` uses the default connection without a command. `LLM(model="fast", system="Answer briefly", token=secret, base_url=url)` supplies in-memory overrides. Calls and `.submit()` synchronously return a string. Use `pool.submit` to obtain a Future. Requests release the Python GIL during network I/O and share the Rust connection pool. A model override only affects that request. Each prompt starts with an empty history. Use `AIClient.chat` if your application maintains a conversation.

The model resolution order is per-call override, explicit load option, command, `SILANTUI_MODEL`, saved model, then provider default. An explicit user, base URL or protocol overrides `SILANTUI_USER`, `SILANTUI_BASE_URL` or `SILANTUI_PROVIDER`, respectively. These variables override saved settings. Changing the saved endpoint or protocol drops its saved model, identity and token reference. Supply a token explicitly for a new authenticated endpoint.

Without a named token variable, the client checks `SILANTUI_TOKEN`, then `LLM_API_KEY`. Built-in endpoints also accept `OPENAI_API_KEY` or `ANTHROPIC_API_KEY`. A custom server can accept anonymous requests. Only send data you intend to share with the configured service.

## Add a model tool to Claude Code or Codex

After configuring the connection, run the installer for the host you use. Run the Claude command from the project where you want the local integration. The Codex command registers the server in that CLI's configuration. Both require the corresponding host CLI on PATH.

```sh
silantui mcp install claude
silantui mcp install codex
```

To expose a named instruction, register it under its own server name.

```sh
silantui mcp install codex --name reviewer --profile review
```

The installer invokes the host's `mcp add` command with the SilanTUI launcher, settings directory and optional profile. The host keeps its primary model. Registration is opt-in. Use a unique name and ensure the launcher and credential source remain available to the host. Shell-only environment variables may be missing in GUI clients. The explicit file setup above works across separate shells.

Check the registration with `claude mcp get silantui` or `codex mcp get silantui`. Restart the host if necessary. Ask it to use the `ask` tool on the `silantui` server with a short sample prompt. Only approve prompts whose contents you intend to send to the external model. A tool call can incur provider charges. Remove the registration with `claude mcp remove silantui -s local` or `codex mcp remove silantui`.

### Try the Python MCP client

Use a dedicated Python environment and the trusted file setup above. The [example](../examples/mcp_client.py) sends one short, built-in dataset summary to the configured provider. It starts a real server over stdio and displays progress in a terminal panel. The optional SDK is needed only for this example. The server ships with SilanTUI.

```sh
python -m pip install silantui==1.6.0 "mcp>=2,<3"
python examples/mcp_client.py
```

![The Python client displays a streaming reply from a local example endpoint](../assets/readme/mcp.gif)

### Other stdio clients

Start `silantui mcp` or `silantui mcp --profile review` as a subprocess. Optionally pass `--config-dir /absolute/path`. The Rust server accepts newline-delimited JSON-RPC on stdin, one request at a time, up to 1 MiB per line. Stdout is reserved for the protocol. After initialization, clients can discover `ask` with `tools/list` and send a `tools/call` request.

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ask","arguments":{"prompt":"List three colors.","stream":true},"_meta":{"progressToken":"colors"}}}
```

With a progress token, each [progress notification](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/progress) carries a text fragment in `params.message`. The final [tool result](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) contains the complete response. Replace the preview with that result to avoid duplicate text. Clients decide how to display progress. Without a progress token the client receives only the final result, even when the provider streams. Failed model calls return `isError: true`. The caller can choose the prompt and streaming mode. Connection settings, model ID and system instruction belong to the server.

## Rust, C and C++

These examples load the same saved command and use the same Rust transport.

```rust
use silantui::{Llm, ModelOptions};

fn main() -> anyhow::Result<()> {
    let review = Llm::load(Some("review"), ModelOptions::default())?;
    println!("{}", review.with_model("fast")?.submit("Case 2 returned no rows.")?);
    Ok(())
}
```

```cpp
#include <silantui/silantui.hpp>
#include <iostream>

int main() {
    silantui::LLM review("review");
    std::cout << review("Case 2 returned no rows.", "fast") << '\n';
}
```

```c
#include <silantui/silantui.h>
#include <stdio.h>

int main(void) {
    silantui_llm *review = silantui_llm_load("review", NULL);
    const char *reply = review ? silantui_llm_submit(review, "Case 2 returned no rows.", "fast") : NULL;
    if (reply) puts(reply);
    else fprintf(stderr, "%s\n", silantui_last_error());
    silantui_llm_free(review);
    return reply ? 0 : 1;
}
```

C returns a borrowed UTF-8 result valid until the next string getter on that thread. Copy it before sharing it. Pass NULL for the default profile or model. C++ returns an owned string and throws on errors. Both native wrappers expose complete replies. Streaming is available through Rust, Python and the CLI.
